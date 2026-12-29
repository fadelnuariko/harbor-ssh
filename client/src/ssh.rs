fn check(pin: Option<&str>, trust: &str, actual: &str) -> Result<(), String> {
    match pin {
        Some(old) if old != actual => {
            Err("Host key changed. Connection blocked; verify with your administrator.".into())
        }
        None if trust != actual => Err(format!("TRUST:{actual}")),
        _ => Ok(()),
    }
}
#[test]
fn reject_unknown_and_changed() {
    assert_eq!(check(None, "", "a"), Err("TRUST:a".into()));
    assert!(check(Some("b"), "a", "a").is_err());
    assert!(check(None, "a", "a").is_ok());
}
use crate::{vault::Host, Store};
use russh::{client, keys::*, Channel, ChannelMsg, Disconnect};
use std::sync::{Arc, Mutex};
use tokio::{
    sync::mpsc,
    time::{timeout, Duration},
};
use zeroize::Zeroizing;
pub enum Action {
    Input(String),
    Resize(u32, u32),
}
struct Verifier {
    pin: Option<String>,
    trust: String,
    rejection: Arc<Mutex<Option<String>>>,
}
impl client::Handler for Verifier {
    type Error = russh::Error;
    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let actual = key
            .public_key()
            .fingerprint(ssh_key::HashAlg::Sha256)
            .to_string();
        if let Err(reason) = check(self.pin.as_deref(), &self.trust, &actual) {
            *self.rejection.lock().unwrap() = Some(reason);
            return Ok(false);
        }
        self.pin = Some(actual);
        Ok(true)
    }
}
pub struct Live {
    handle: client::Handle<Verifier>,
    channel: Channel<client::Msg>,
}
fn transport(_: russh::Error) -> String {
    "SSH transport failed or peer disconnected".into()
}
async fn ack(c: &mut Channel<client::Msg>) -> Result<(), String> {
    // OpenSSH may send a window adjustment before it answers the request.
    loop {
        match c.wait().await {
            Some(ChannelMsg::Success) => return Ok(()),
            None | Some(ChannelMsg::Failure | ChannelMsg::Close | ChannelMsg::Eof) => {
                return Err("Server rejected PTY or interactive shell".into())
            }
            _ => {}
        }
    }
}
pub struct Login {
    pub host: Host,
    pub secret: Zeroizing<String>,
    pub phrase: Zeroizing<String>,
}
pub async fn open(
    store: Store,
    id: &str,
    trust: String,
    cols: u32,
    rows: u32,
) -> Result<Live, String> {
    let login = {
        let guard = store.lock().unwrap();
        let (host, secret, phrase) = guard.as_ref().ok_or("Vault locked")?.get(id)?;
        Login {
            host,
            secret: Zeroizing::new(secret),
            phrase: Zeroizing::new(phrase),
        }
    };
    dial(store, login, trust, cols, rows).await
}
// Host key pins always live in the local vault, also for servers shared by a team account.
pub async fn dial(
    store: Store,
    login: Login,
    trust: String,
    cols: u32,
    rows: u32,
) -> Result<Live, String> {
    timeout(Duration::from_secs(20), async move {
        let Login {
            host,
            secret,
            phrase,
        } = login;
        let pin = store
            .lock()
            .unwrap()
            .as_ref()
            .ok_or("Vault locked")?
            .pin(&host.host, host.port)?;
        let rejection = Arc::new(Mutex::new(None));
        let handler = Verifier {
            pin: pin.clone(),
            trust: trust.clone(),
            rejection: rejection.clone(),
        };
        let mut config = client::Config::default();
        config.keepalive_interval = Some(Duration::from_secs(30));
        config.keepalive_max = 3;
        let mut handle =
            client::connect(Arc::new(config), (host.host.as_str(), host.port), handler)
                .await
                .map_err(|_| {
                    rejection
                        .lock()
                        .unwrap()
                        .take()
                        .unwrap_or_else(|| "Cannot reach host or negotiate SSH".into())
                })?;
        if pin.is_none() {
            store
                .lock()
                .unwrap()
                .as_ref()
                .ok_or("Vault locked")?
                .remember(&host.host, host.port, &trust)?;
        }
        let result = if host.kind == "key" {
            let key = tokio::task::spawn_blocking(move || {
                decode_secret_key(&secret, (!phrase.is_empty()).then_some(phrase.as_str()))
            })
            .await
            .map_err(|_| "Key reader failed")?
            .map_err(|_| "Invalid private key or passphrase")?;
            let hash = handle
                .best_supported_rsa_hash()
                .await
                .map_err(transport)?
                .flatten();
            handle
                .authenticate_publickey(
                    host.username,
                    PrivateKeyWithHashAlg::new(Arc::new(key), hash),
                )
                .await
        } else {
            handle
                .authenticate_password(host.username, secret.as_str())
                .await
        }
        .map_err(transport)?;
        if !result.success() {
            return Err("Authentication failed".into());
        }
        let mut channel = handle.channel_open_session().await.map_err(transport)?;
        channel
            .request_pty(true, "xterm-256color", cols, rows, 0, 0, &[])
            .await
            .map_err(transport)?;
        ack(&mut channel).await?;
        channel.request_shell(true).await.map_err(transport)?;
        ack(&mut channel).await?;
        Ok(Live { handle, channel })
    })
    .await
    .map_err(|_| "SSH connection timed out")?
}
impl Live {
    pub async fn run(
        self,
        mut rx: mpsc::Receiver<Action>,
        mut emit: impl FnMut(&[u8]) -> bool,
    ) -> Result<(), String> {
        let (mut reader, writer) = self.channel.split();
        let read = async {
            loop {
                match reader.wait().await {
                    Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                        if !emit(&data) {
                            break;
                        }
                    }
                    None | Some(ChannelMsg::Close | ChannelMsg::Eof) => break,
                    _ => {}
                }
            }
        };
        let write = async {
            while let Some(action) = rx.recv().await {
                timeout(Duration::from_secs(15), async {
                    match action {
                        Action::Input(data) => writer.data_bytes(data.into_bytes()).await,
                        Action::Resize(w, h) => writer.window_change(w, h, 0, 0).await,
                    }
                })
                .await
                .map_err(|_| "SSH write timeout")?
                .map_err(transport)?;
            }
            Ok(())
        };
        let result = tokio::select! {_=read=>Ok(()),r=write=>r};
        let _ = timeout(Duration::from_secs(1), async {
            let _ = writer.close().await;
            let _ = self
                .handle
                .disconnect(Disconnect::ByApplication, "", "en")
                .await;
        })
        .await;
        result
    }
}
