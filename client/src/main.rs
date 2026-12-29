#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]
mod account;
#[cfg(test)]
mod loopback;
// Wired into commands in the next step.
#[allow(dead_code)]
mod share;
mod ssh;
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
#[derive(Default)]
struct App {
    store: Store,
    sessions: Sessions,
    account: Account,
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
#[tauri::command]
fn list_hosts(state: State<App>) -> Result<Vec<Host>, String> {
    state.vault(Vault::list)
}
#[tauri::command]
fn save_host(
    state: State<App>,
    entry: Host,
    secret: String,
    passphrase: String,
) -> Result<(), String> {
    state.vault(|v| v.save(entry, secret, passphrase))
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
    let live = match ssh::open(state.store.clone(), &id, trust, cols, rows).await {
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
    tauri::async_runtime::spawn_blocking(move || {
        let session = account::sign_in(&server, &email, &password)?;
        let profile = session.profile.clone();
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
    tauri::async_runtime::spawn_blocking(move || {
        let Some(session) = slot.lock().unwrap().clone() else {
            return Ok(None);
        };
        let latest = session.refresh()?;
        let mut current = slot.lock().unwrap();
        if current.as_ref().is_some_and(|s| s.same(&session)) {
            match latest {
                Some(profile) => current.as_mut().unwrap().profile = profile,
                None => *current = None,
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
}
fn main() {
    tauri::Builder::default()
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            unlock,
            list_hosts,
            save_host,
            delete_host,
            connect,
            input,
            resize,
            disconnect,
            sign_in,
            account_status,
            sign_out
        ])
        .run(tauri::generate_context!())
        .expect("Cannot launch Harbor SSH");
}
