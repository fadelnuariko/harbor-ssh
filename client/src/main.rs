#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]
mod account;
#[cfg(test)]
mod loopback;
mod share;
mod ssh;
mod team;
mod vault;
use std::sync::{Arc, Mutex};
use vault::{Host, Vault};
type Store = Arc<Mutex<Option<Vault>>>;

use base64::{engine::general_purpose::STANDARD, Engine};
use ssh::Action;
use std::collections::HashMap;
use tauri::{ipc::Channel, Manager, State};
use tokio::sync::mpsc;
use zeroize::Zeroizing;
type Sessions = Arc<Mutex<HashMap<String, mpsc::Sender<Action>>>>;
type Account = Arc<Mutex<Option<account::Session>>>;
// Servers shared with this account, decrypted for the signed-in session only and never written to disk.
type Shared = Arc<Mutex<HashMap<String, share::Item>>>;
#[derive(Default)]
struct App {
    store: Store,
    sessions: Sessions,
    account: Account,
    shared: Shared,
    // Kept for the life of the app: on X11 copied text is served by the process that copied it.
    clipboard: Mutex<Option<arboard::Clipboard>>,
}
impl App {
    fn vault<T>(&self, f: impl FnOnce(&Vault) -> Result<T, String>) -> Result<T, String> {
        f(self.store.lock().unwrap().as_ref().ok_or("Vault locked")?)
    }
    fn send(&self, id: &str, a: Action) -> Result<(), String> {
        self.sessions
            .lock()
            .unwrap()
            .get(id)
            .ok_or("Disconnected")?
            .try_send(a)
            .map_err(|_| "Input queue full or disconnected".into())
    }
}
#[tauri::command]
async fn unlock(
    app: tauri::AppHandle,
    state: State<'_, App>,
    password: String,
) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "App directory unavailable")?;
    let store = state.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&dir).map_err(|_| "Cannot create local vault directory")?;
        let vault = Vault::open(&dir.join("personal.sqlite"), &password)?;
        *store.lock().unwrap() = Some(vault);
        Ok(())
    })
    .await
    .map_err(|_| "Vault worker failed")?
}
#[derive(serde::Serialize)]
struct Listing {
    hosts: Vec<Host>,
    categories: std::collections::BTreeMap<String, String>,
}
#[tauri::command]
fn list_hosts(state: State<App>) -> Result<Listing, String> {
    state.vault(|v| {
        Ok(Listing {
            hosts: v.list()?,
            categories: v.categories()?,
        })
    })
}
#[tauri::command]
fn save_host(
    state: State<App>,
    entry: Host,
    secret: String,
    passphrase: String,
    category: String,
) -> Result<(), String> {
    // Checked first so a rejected name cannot leave a new host saved behind an error.
    vault::category_name(&category)?;
    state.vault(|v| {
        let id = v.save(entry, secret, passphrase)?;
        v.categorize(&id, &category)
    })
}
// Groups any listed host, including one shared by another account, on this device only.
#[tauri::command]
fn set_category(state: State<App>, id: String, category: String) -> Result<(), String> {
    state.vault(|v| v.categorize(&id, &category))
}
#[tauri::command]
fn delete_host(state: State<App>, id: String) -> Result<(), String> {
    state.vault(|v| v.delete(&id))
}
#[derive(serde::Serialize)]
struct Event {
    r#type: &'static str,
    data: String,
}
#[tauri::command]
async fn connect(
    state: State<'_, App>,
    id: String,
    session: String,
    shared: bool,
    cols: u32,
    rows: u32,
    trust: String,
    events: Channel<Event>,
) -> Result<(), String> {
    let sessions = state.sessions.clone();
    let (tx, rx) = mpsc::channel(128);
    {
        let mut map = sessions.lock().unwrap();
        if map.contains_key(&session) {
            return Err("Duplicate tab".into());
        }
        map.insert(session.clone(), tx.clone());
    }
    let weak = tx.downgrade();
    drop(tx);
    let clear = move || {
        let mut map = sessions.lock().unwrap();
        if map
            .get(&session)
            .is_some_and(|s| weak.upgrade().is_some_and(|t| s.same_channel(&t)))
        {
            map.remove(&session);
        }
    };
    // Keep only a weak sender across the lifetime of the reader.
    let opened = if shared {
        let login = state
            .shared
            .lock()
            .unwrap()
            .get(&id)
            .map(|item| ssh::Login {
                host: item.entry.clone(),
                secret: Zeroizing::new(item.secret.clone()),
                phrase: Zeroizing::new(item.passphrase.clone()),
            });
        match login {
            Some(login) => ssh::dial(state.store.clone(), login, trust, cols, rows).await,
            None => Err("Shared server is no longer available".into()),
        }
    } else {
        ssh::open(state.store.clone(), &id, trust, cols, rows).await
    };
    let live = match opened {
        Ok(v) => v,
        Err(e) => {
            clear();
            return Err(e);
        }
    };
    tauri::async_runtime::spawn(async move {
        let result = live
            .run(rx, |data| {
                events
                    .send(Event {
                        r#type: "data",
                        data: STANDARD.encode(data),
                    })
                    .is_ok()
            })
            .await;
        clear();
        let _ = events.send(Event {
            r#type: "closed",
            data: result.err().unwrap_or_else(|| "Disconnected".into()),
        });
    });
    Ok(())
}
#[tauri::command]
fn input(state: State<App>, session: String, data: String) -> Result<(), String> {
    state.send(&session, Action::Input(data))
}
#[tauri::command]
fn resize(state: State<App>, session: String, cols: u32, rows: u32) -> Result<(), String> {
    state.send(&session, Action::Resize(cols, rows))
}
#[tauri::command]
fn disconnect(state: State<App>, session: String) {
    state.sessions.lock().unwrap().remove(&session);
}
#[tauri::command]
async fn sign_in(
    state: State<'_, App>,
    server: String,
    email: String,
    password: String,
) -> Result<account::Profile, String> {
    let password = Zeroizing::new(password);
    let (store, slot, shared) = (
        state.store.clone(),
        state.account.clone(),
        state.shared.clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let session = account::sign_in(&server, &email, &password)?;
        let profile = session.profile.clone();
        // Kept in the vault so the next unlock signs in again. Failing to save it only means signing in by hand.
        if let Some(vault) = store.lock().unwrap().as_ref() {
            let _ = vault.keep_account(session.saved());
        }
        shared.lock().unwrap().clear();
        let previous = slot.lock().unwrap().replace(session);
        if let Some(previous) = previous {
            previous.close();
        }
        Ok(profile)
    })
    .await
    .map_err(|_| "Account worker failed")?
}
const ENDED: &str = "Session ended. Sign in again.";
// Signs in with the device session kept in the vault. None means nothing is saved.
// An unreachable server is an error and keeps the saved session for a later attempt.
#[tauri::command]
async fn resume_account(state: State<'_, App>) -> Result<Option<account::Profile>, String> {
    let (store, slot) = (state.store.clone(), state.account.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let saved = store
            .lock()
            .unwrap()
            .as_ref()
            .ok_or("Vault locked")?
            .account()?;
        let Some((server, refresh)) = saved else {
            return Ok(None);
        };
        let kept = refresh.clone();
        let Some(session) = account::resume(&server, refresh)? else {
            forget(&store, &kept);
            return Err(ENDED.into());
        };
        let mut current = slot.lock().unwrap();
        // A sign-in made by hand in the meantime wins.
        if current.is_none() {
            *current = Some(session);
        }
        Ok(current.as_ref().map(|s| s.profile.clone()))
    })
    .await
    .map_err(|_| "Account worker failed")?
}
// Drops the saved sign-in unless another one has replaced it since.
fn forget(store: &Store, refresh: &str) {
    if let Some(vault) = store.lock().unwrap().as_ref() {
        if matches!(vault.account(), Ok(Some((_, saved))) if *saved == refresh) {
            let _ = vault.keep_account(None);
        }
    }
}
// Asks the server whether the session is still accepted. A network failure keeps it.
#[tauri::command]
async fn account_status(state: State<'_, App>) -> Result<Option<account::Profile>, String> {
    let (store, slot, shared) = (
        state.store.clone(),
        state.account.clone(),
        state.shared.clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let Some(session) = slot.lock().unwrap().clone() else {
            return Ok(None);
        };
        let latest = session.refresh()?;
        if latest.is_none() {
            if let Some((_, refresh)) = session.saved() {
                forget(&store, refresh);
            }
        }
        let mut current = slot.lock().unwrap();
        if current.as_ref().is_some_and(|s| s.same(&session)) {
            match latest {
                Some(profile) => current.as_mut().unwrap().profile = profile,
                None => {
                    *current = None;
                    shared.lock().unwrap().clear();
                }
            }
        }
        Ok(current.as_ref().map(|s| s.profile.clone()))
    })
    .await
    .map_err(|_| "Account worker failed")?
}
// Ends this device's session only; the API's logout would end every session of the account.
#[tauri::command]
fn sign_out(state: State<App>) -> Result<(), String> {
    let session = state.account.lock().unwrap().take();
    state.shared.lock().unwrap().clear();
    // Forgotten here even when the server cannot be told, so the next unlock does not sign in again.
    let forgotten = state.vault(|v| v.keep_account(None));
    if let Some(session) = session {
        tauri::async_runtime::spawn_blocking(move || session.close());
    }
    forgotten
}
const SIGNED_OUT: &str = "Sign in to a team account first";
#[derive(serde::Serialize)]
struct SharedHost {
    #[serde(flatten)]
    entry: Host,
    sender: String,
    fingerprint: String,
}
#[derive(serde::Serialize)]
struct Team {
    fingerprint: String,
    conflict: bool,
    hosts: Vec<SharedHost>,
    failed: usize,
    // Personal hosts this account currently shares, with the number of accounts that receive each.
    outgoing: HashMap<String, usize>,
}
// Registers this device's public key, then fetches and opens what was shared with the account.
// `conflict` means the account already uses the key of another device or vault.
#[tauri::command]
async fn sync_team(state: State<'_, App>, replace: bool) -> Result<Team, String> {
    let (store, slot, shared) = (
        state.store.clone(),
        state.account.clone(),
        state.shared.clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let session = slot.lock().unwrap().clone().ok_or(SIGNED_OUT)?;
        let identity = team::identity(store.lock().unwrap().as_ref().ok_or("Vault locked")?)?;
        let fingerprint = share::fingerprint(&identity.public())?;
        let conflict = !session.publish(&identity.public(), replace)?;
        let (received, failed) = if conflict {
            (Vec::new(), 0)
        } else {
            team::inbox(&identity, &session)?
        };
        let mut hosts = Vec::new();
        let mut items = HashMap::new();
        for r in received {
            hosts.push(SharedHost {
                entry: r.item.entry.clone(),
                sender: r.sender,
                fingerprint: r.fingerprint,
            });
            items.insert(r.item.entry.id.clone(), r.item);
        }
        if slot
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|s| s.same(&session))
        {
            *shared.lock().unwrap() = items;
        } else {
            return Err(SIGNED_OUT.into());
        }
        Ok(Team {
            fingerprint,
            conflict,
            hosts,
            failed,
            outgoing: team::outgoing(&session),
        })
    })
    .await
    .map_err(|_| "Account worker failed")?
}
#[tauri::command]
async fn share_targets(state: State<'_, App>, id: String) -> Result<team::Targets, String> {
    let slot = state.account.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let session = slot.lock().unwrap().clone().ok_or(SIGNED_OUT)?;
        team::targets(&session, &id)
    })
    .await
    .map_err(|_| "Account worker failed")?
}
// Seals a personal host for the chosen accounts. An empty list withdraws it from everyone.
#[tauri::command]
async fn share_host(
    state: State<'_, App>,
    id: String,
    base: i64,
    picks: Vec<team::Pick>,
) -> Result<(), String> {
    let (store, slot) = (state.store.clone(), state.account.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let session = slot.lock().unwrap().clone().ok_or(SIGNED_OUT)?;
        let (identity, item) = {
            let guard = store.lock().unwrap();
            let vault = guard.as_ref().ok_or("Vault locked")?;
            let (entry, secret, passphrase) = vault.get(&id)?;
            let item = share::Item {
                entry,
                secret,
                passphrase,
            };
            (team::identity(vault)?, item)
        };
        team::publish(&identity, &session, &item, base, &picks)
    })
    .await
    .map_err(|_| "Account worker failed")?
}
// Withdraws a host this account shared from every account that received it.
#[tauri::command]
async fn stop_sharing(state: State<'_, App>, id: String) -> Result<(), String> {
    let slot = state.account.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let session = slot.lock().unwrap().clone().ok_or(SIGNED_OUT)?;
        session.unshare(&id)
    })
    .await
    .map_err(|_| "Account worker failed")?
}
// The system clipboard, read and written here because a WebView asks for confirmation on every paste.
fn clipboard<T>(
    state: &App,
    f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, String> {
    let mut slot = state.clipboard.lock().unwrap();
    if slot.is_none() {
        *slot = Some(arboard::Clipboard::new().map_err(|_| "Clipboard unavailable")?);
    }
    f(slot.as_mut().unwrap()).map_err(|_| "Clipboard unavailable".into())
}
#[tauri::command]
fn clipboard_read(state: State<App>) -> Result<String, String> {
    clipboard(&state, |board| match board.get_text() {
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        other => other,
    })
}
#[tauri::command]
fn clipboard_write(state: State<App>, text: String) -> Result<(), String> {
    clipboard(&state, |board| board.set_text(text))
}
fn main() {
    tauri::Builder::default()
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            unlock,
            list_hosts,
            save_host,
            set_category,
            delete_host,
            connect,
            input,
            resize,
            disconnect,
            sign_in,
            resume_account,
            account_status,
            sign_out,
            sync_team,
            share_targets,
            share_host,
            stop_sharing,
            clipboard_read,
            clipboard_write
        ])
        .run(tauri::generate_context!())
        .expect("Cannot launch Harbor SSH");
}
