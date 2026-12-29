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
    let slot = state.account.clone();
    let shared = state.shared.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let session = account::sign_in(&server, &email, &password)?;
        let profile = session.profile.clone();
        shared.lock().unwrap().clear();
        *slot.lock().unwrap() = Some(session);
        Ok(profile)
    })
    .await
    .map_err(|_| "Account worker failed")?
}
// Asks the server whether the session is still accepted. A network failure keeps it.
#[tauri::command]
async fn account_status(state: State<'_, App>) -> Result<Option<account::Profile>, String> {
    let slot = state.account.clone();
    let shared = state.shared.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(session) = slot.lock().unwrap().clone() else {
            return Ok(None);
        };
        let latest = session.refresh()?;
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
// Forgets the token on this device only; the API's logout would end every session of the account.
#[tauri::command]
fn sign_out(state: State<App>) {
    *state.account.lock().unwrap() = None;
    state.shared.lock().unwrap().clear();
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
            account_status,
            sign_out,
            sync_team,
            share_targets,
            share_host,
            stop_sharing
        ])
        .run(tauri::generate_context!())
        .expect("Cannot launch Harbor SSH");
}
