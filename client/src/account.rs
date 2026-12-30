use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use ureq::{
    tls::{RootCerts, TlsConfig, TlsProvider},
    Agent,
};
use zeroize::Zeroizing;

#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub email: String,
    pub name: String,
    pub role: String,
    pub organization: String,
}
// The tokens stay in this process and the encrypted vault; the UI only receives the profile.
#[derive(Clone)]
pub struct Session {
    base: String,
    // Shared by every clone, so a renewed token reaches them all.
    token: Arc<Mutex<Zeroizing<String>>>,
    // The device session that renews the short-lived token. Absent on a server from before device sessions.
    refresh: Option<Zeroizing<String>>,
    pub profile: Profile,
}
#[derive(Serialize)]
struct Login<'a> {
    email: &'a str,
    password: &'a str,
}
#[derive(Deserialize)]
struct Token {
    token: String,
    refresh: Option<String>,
}

const UNREACHABLE: &str = "Cannot reach the account server";
const UNEXPECTED: &str = "Unexpected reply from the account server";

// Plain HTTP is accepted only for a development server on this machine.
fn base(server: &str) -> Result<String, String> {
    let server = server.trim().trim_end_matches('/');
    let invalid = || "Use an https:// server address without a path".to_string();
    let (secure, rest) = if let Some(rest) = server.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = server.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(invalid());
    };
    if !rest
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
    {
        return Err(invalid());
    }
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    if host.is_empty()
        || port.is_some_and(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
        || !secure && !matches!(host, "127.0.0.1" | "localhost")
    {
        return Err(invalid());
    }
    Ok(server.to_owned())
}

fn send(
    base: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&[u8]>,
) -> Result<(u16, Zeroizing<String>), String> {
    // ring is already linked through russh; rustls deprecates it only for lacking post-quantum key exchange.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .max_redirects(0)
        .http_status_as_error(false)
        .https_only(base.starts_with("https://"))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::Rustls)
                .root_certs(RootCerts::WebPki)
                .build(),
        )
        .build()
        .into();
    let url = format!("{base}/api/{path}");
    let bearer = token.map(|t| Zeroizing::new(format!("Bearer {t}")));
    let result = match body {
        Some(bytes) => {
            let mut request = agent.post(&url).content_type("application/json");
            if let Some(value) = &bearer {
                request = request.header("Authorization", value.as_str());
            }
            request.send(bytes)
        }
        None => {
            let mut request = agent.get(&url);
            if let Some(value) = &bearer {
                request = request.header("Authorization", value.as_str());
            }
            request.call()
        }
    };
    let mut response = result.map_err(|_| UNREACHABLE)?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .with_config()
        .limit(4 << 20)
        .read_to_string()
        .map_err(|_| UNREACHABLE)?;
    Ok((status, Zeroizing::new(text)))
}

// None means the server no longer accepts this token.
fn me(base: &str, token: &str) -> Result<Option<Profile>, String> {
    let (status, text) = send(base, "me", Some(token), None)?;
    match status {
        200 => serde_json::from_str(&text)
            .map(Some)
            .map_err(|_| UNEXPECTED.into()),
        401 => Ok(None),
        _ => Err(format!("Account server error ({status})")),
    }
}
// Trades a device session for a fresh token. None means the server has ended that session.
fn renew(base: &str, refresh: &str) -> Result<Option<Zeroizing<String>>, String> {
    let body = Zeroizing::new(serde_json::json!({"refresh":refresh}).to_string());
    let (status, text) = send(base, "session/renew", None, Some(body.as_bytes()))?;
    match status {
        200 => Ok(Some(Zeroizing::new(
            serde_json::from_str::<Token>(&text)
                .map_err(|_| UNEXPECTED)?
                .token,
        ))),
        400 | 401 | 404 | 405 => Ok(None),
        _ => Err(format!("Account server error ({status})")),
    }
}

pub fn sign_in(server: &str, email: &str, password: &str) -> Result<Session, String> {
    let base = base(server)?;
    let body = Zeroizing::new(
        serde_json::to_vec(&Login {
            email: email.trim(),
            password,
        })
        .map_err(|_| "Invalid sign-in details")?,
    );
    // A server from before device sessions has no such route; it still signs in, for one hour.
    let mut reply = send(&base, "session/open", None, Some(&body))?;
    if matches!(reply.0, 404 | 405) {
        reply = send(&base, "login", None, Some(&body))?;
    }
    let (status, text) = reply;
    let granted = match status {
        200 => serde_json::from_str::<Token>(&text).map_err(|_| UNEXPECTED)?,
        400 | 401 => return Err("Incorrect email or password".into()),
        429 => return Err("Too many attempts. Try again in a minute.".into()),
        _ => return Err(format!("Account server error ({status})")),
    };
    let token = Zeroizing::new(granted.token);
    let profile = me(&base, &token)?.ok_or(UNEXPECTED)?;
    Ok(Session {
        base,
        token: Arc::new(Mutex::new(token)),
        refresh: granted.refresh.map(Zeroizing::new),
        profile,
    })
}
// Signs in again with a device session kept in the vault. None means the server has ended it.
pub fn resume(server: &str, refresh: Zeroizing<String>) -> Result<Option<Session>, String> {
    let base = base(server)?;
    let Some(token) = renew(&base, &refresh)? else {
        return Ok(None);
    };
    let Some(profile) = me(&base, &token)? else {
        return Ok(None);
    };
    Ok(Some(Session {
        base,
        token: Arc::new(Mutex::new(token)),
        refresh: Some(refresh),
        profile,
    }))
}

#[derive(Deserialize)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub email: String,
    pub role: String,
    pub key: Option<String>,
}
#[derive(Deserialize)]
pub struct Sender {
    pub id: String,
    pub name: String,
}
#[derive(Deserialize)]
pub struct Incoming {
    pub id: String,
    pub version: i64,
    pub sender: Sender,
    pub key: String,
    pub encapped: String,
    pub sealed: String,
}
#[derive(Deserialize)]
pub struct Granted {
    pub id: String,
}
#[derive(Deserialize)]
pub struct Access {
    pub id: String,
    pub version: i64,
    pub sender: Sender,
    pub accounts: Vec<Granted>,
}
#[derive(Serialize)]
pub struct Grant {
    pub account: String,
    pub key: String,
    pub encapped: String,
    pub sealed: String,
}

impl Session {
    fn token(&self) -> Zeroizing<String> {
        self.token.lock().unwrap().clone()
    }
    // false means there is no device session or the server has ended it.
    fn renew(&self) -> Result<bool, String> {
        let Some(refresh) = &self.refresh else {
            return Ok(false);
        };
        let Some(token) = renew(&self.base, refresh)? else {
            return Ok(false);
        };
        *self.token.lock().unwrap() = token;
        Ok(true)
    }
    // None means the server no longer accepts this session, even after trying to renew it.
    pub fn refresh(&self) -> Result<Option<Profile>, String> {
        match me(&self.base, &self.token())? {
            None if self.renew()? => me(&self.base, &self.token()),
            profile => Ok(profile),
        }
    }
    // The server address and device session to keep in the vault.
    pub fn saved(&self) -> Option<(&str, &str)> {
        self.refresh
            .as_ref()
            .map(|refresh| (self.base.as_str(), refresh.as_str()))
    }
    // Ends the device session on the server. Best effort: the device has already forgotten it.
    pub fn close(&self) {
        if let Some(refresh) = &self.refresh {
            let body = Zeroizing::new(serde_json::json!({"refresh":refresh.as_str()}).to_string());
            let _ = send(&self.base, "session/close", None, Some(body.as_bytes()));
        }
    }
    fn call(&self, path: &str, body: Option<serde_json::Value>) -> Result<(u16, String), String> {
        let bytes = body.map(|b| b.to_string().into_bytes());
        let mut reply = send(&self.base, path, Some(&self.token()), bytes.as_deref())?;
        if reply.0 == 401 && self.renew()? {
            reply = send(&self.base, path, Some(&self.token()), bytes.as_deref())?;
        }
        let (status, text) = reply;
        match status {
            200 | 409 => Ok((status, text.to_string())),
            401 => Err("Session expired. Sign in again.".into()),
            403 => Err("Your account is not allowed to do this".into()),
            429 => Err("Sharing limit reached or too many requests. Stop sharing a server you no longer need, or try again later.".into()),
            _ => Err(format!("Account server error ({status})")),
        }
    }
    fn list<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<Vec<T>, String> {
        match self.call(path, None)? {
            (200, text) => serde_json::from_str(&text).map_err(|_| UNEXPECTED.into()),
            _ => Err(UNEXPECTED.into()),
        }
    }
    // false means the server already holds a different key for this account.
    pub fn publish(&self, key: &str, replace: bool) -> Result<bool, String> {
        let body = serde_json::json!({"key":key,"replace":replace});
        Ok(self.call("device", Some(body))?.0 == 200)
    }
    pub fn directory(&self) -> Result<Vec<Member>, String> {
        self.list("devices")
    }
    pub fn incoming(&self) -> Result<Vec<Incoming>, String> {
        self.list("shares")
    }
    pub fn access(&self) -> Result<Vec<Access>, String> {
        self.list("access")
    }
    pub fn share(
        &self,
        id: &str,
        base: i64,
        label: &str,
        key: &str,
        grants: Vec<Grant>,
    ) -> Result<(), String> {
        let body = serde_json::json!({"id":id,"base":base,"label":label,"key":key,"grants":grants});
        match self.call("share", Some(body))?.0 {
            200 => Ok(()),
            _ => Err("Accounts or their device keys changed. Reopen sharing and try again.".into()),
        }
    }
    pub fn unshare(&self, id: &str) -> Result<(), String> {
        self.call("unshare", Some(serde_json::json!({"id":id})))?;
        Ok(())
    }
    pub fn same(&self, other: &Session) -> bool {
        Arc::ptr_eq(&self.token, &other.token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_address_must_be_https_or_local() {
        assert_eq!(
            base(" https://accounts.example.org/ ").unwrap(),
            "https://accounts.example.org"
        );
        assert_eq!(
            base("http://127.0.0.1:8787").unwrap(),
            "http://127.0.0.1:8787"
        );
        for bad in [
            "",
            "accounts.example.org",
            "ftp://accounts.example.org",
            "http://accounts.example.org",
            "http://127.0.0.1.example.org",
            "http://127.0.0.1@example.org",
            "http://localhost.example.org",
            "https://",
            "https://example.org/path",
            "https://user@example.org",
            "https://example.org:",
            "https://example.org:x",
            "https://example.org?x",
        ] {
            assert!(base(bad).is_err(), "{bad}");
        }
    }
    #[test]
    #[ignore = "requires tests/account.py"]
    fn live() {
        let var = |key| std::env::var(key).unwrap();
        let url = var("TEST_ACCOUNT_URL");
        let email = var("TEST_ACCOUNT_EMAIL");
        assert_eq!(
            sign_in(&url, &email, "not the password").err().as_deref(),
            Some("Incorrect email or password")
        );
        assert_eq!(
            sign_in("http://127.0.0.1:1", &email, "unused")
                .err()
                .as_deref(),
            Some(UNREACHABLE)
        );
        let session = sign_in(&url, &email, &var("TEST_ACCOUNT_PASSWORD")).unwrap();
        assert_eq!(session.profile.email, email);
        assert_eq!(session.profile.role, "owner");
        assert_eq!(session.refresh().unwrap().unwrap().id, session.profile.id);
        assert!(session.same(&session.clone()));
        let (server, refresh) = session.saved().unwrap();
        assert_eq!(server, url);
        // An expired or damaged token is replaced through the device session without signing in again.
        *session.token.lock().unwrap() = Zeroizing::new("stale".into());
        assert_eq!(session.directory().unwrap().len(), 2);
        assert_ne!(*session.token(), "stale");
        *session.token.lock().unwrap() = Zeroizing::new("stale".into());
        assert_eq!(session.refresh().unwrap().unwrap().id, session.profile.id);
        let resumed = resume(&url, Zeroizing::new(refresh.to_owned()))
            .unwrap()
            .unwrap();
        assert_eq!(resumed.profile.id, session.profile.id);
        assert!(!resumed.same(&session));
        assert_eq!(
            resume("http://127.0.0.1:1", Zeroizing::new(refresh.to_owned()))
                .err()
                .as_deref(),
            Some(UNREACHABLE)
        );
        // Without a device session, as on an older server, a rejected token ends the session.
        let stale = Session {
            token: Arc::new(Mutex::new(Zeroizing::new("stale".into()))),
            refresh: None,
            ..session.clone()
        };
        assert!(stale.refresh().unwrap().is_none() && stale.saved().is_none());
        assert!(!stale.same(&session));
        // Signing out on one device ends only that device session.
        resumed.close();
        assert!(resume(&url, Zeroizing::new(refresh.to_owned()))
            .unwrap()
            .is_none());
        let other = sign_in(&url, &email, &var("TEST_ACCOUNT_PASSWORD")).unwrap();
        *session.token.lock().unwrap() = Zeroizing::new("stale".into());
        assert!(session.refresh().unwrap().is_none());
        assert_eq!(other.refresh().unwrap().unwrap().id, session.profile.id);
        if let Ok(old) = std::env::var("TEST_OLD_ACCOUNT_URL") {
            let legacy = sign_in(&old, &email, &var("TEST_ACCOUNT_PASSWORD")).unwrap();
            assert!(legacy.saved().is_none());
            assert_eq!(legacy.refresh().unwrap().unwrap().email, email);
        }
    }
    #[test]
    #[ignore = "set TEST_TLS_URL to an https account server"]
    fn tls() {
        let url = std::env::var("TEST_TLS_URL").unwrap();
        assert_eq!(
            sign_in(&url, "nobody@example.test", "not a real password")
                .err()
                .as_deref(),
            Some("Incorrect email or password")
        );
    }
}
