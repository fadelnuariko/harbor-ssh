use aes_gcm::{
    aead::{rand_core::RngCore, Aead, OsRng, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use argon2::Argon2;
use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};
use zeroize::Zeroizing;

pub struct Vault {
    db: Connection,
    key: Zeroizing<[u8; 32]>,
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    hosts: Vec<Record>,
    pins: Vec<Pin>,
    #[serde(default)]
    identity: Secret,
    // The user's own grouping, keyed by host ID. It also covers servers shared by others and is never sent anywhere.
    #[serde(default)]
    categories: BTreeMap<String, String>,
    // The team account this device stays signed in to, so unlocking the vault is enough to use it again.
    #[serde(default)]
    account: Option<Account>,
}
#[derive(Default, Serialize, Deserialize, zeroize::ZeroizeOnDrop)]
#[serde(transparent)]
struct Secret(String);
#[derive(Serialize, Deserialize)]
struct Account {
    server: String,
    refresh: Secret,
}
#[derive(Serialize, Deserialize)]
struct Pin {
    host: String,
    port: u16,
    fingerprint: String,
}
impl State {
    fn fingerprint(&self, host: &str, port: u16) -> Option<&str> {
        self.pins
            .iter()
            .find(|p| p.host == host && p.port == port)
            .map(|p| p.fingerprint.as_str())
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Host {
    pub id: String,
    pub label: String,
    pub host: String,
    pub username: String,
    pub kind: String,
    pub tags: String,
    pub port: u16,
}
impl Host {
    fn target(&self) -> bool {
        self.port != 0
            && !self.host.is_empty()
            && !self
                .host
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
            && !self.label.trim().is_empty()
            && !self.username.trim().is_empty()
            && !self.username.chars().any(char::is_control)
    }
    // Applied to records received from other accounts before they are shown or dialled.
    pub fn valid(&self) -> bool {
        self.target() && matches!(self.kind.as_str(), "password" | "key")
    }
}
#[derive(Serialize, Deserialize, zeroize::ZeroizeOnDrop)]
struct Record {
    #[zeroize(skip)]
    entry: Host,
    secret: String,
    passphrase: String,
}

pub fn category_name(category: &str) -> Result<&str, String> {
    let name = category.trim();
    if name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("Use a category name of at most 40 characters".into());
    }
    Ok(name)
}

const FORMAT: &[u8] = b"harbor-ssh/v1";
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut buf = [0; N];
    OsRng.try_fill_bytes(&mut buf).map_err(err)?;
    Ok(buf)
}

impl Vault {
    pub fn open(path: &Path, password: &str) -> Result<Self, String> {
        if password.is_empty() {
            return Err("Vault password required".into());
        }
        let db = Connection::open(path).map_err(err)?;
        let tx = Transaction::new_unchecked(&db, TransactionBehavior::Immediate).map_err(err)?;
        let fresh: bool = tx
            .query_row("SELECT NOT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| {
                r.get(0)
            })
            .map_err(err)?;
        let salt: [u8; 16] = if fresh {
            random()?
        } else {
            tx.query_row("SELECT salt FROM vault WHERE id=1", [], |r| r.get(0))
                .map_err(err)?
        };
        let mut key = Zeroizing::new([0u8; 32]);
        // v1 uses Argon2id v19, 19456 KiB, 2 iterations, 1 lane.
        Argon2::default()
            .hash_password_into(password.as_bytes(), &salt, &mut *key)
            .map_err(err)?;
        if fresh {
            tx.execute_batch(include_str!("../schema.sql"))
                .map_err(err)?;
            let (nonce, bytes) = Self::seal(&key, &State::default())?;
            tx.execute(
                "INSERT INTO vault(id,salt,nonce,ciphertext) VALUES(1,?,?,?)",
                params![salt, nonce, bytes],
            )
            .map_err(err)?;
        } else {
            Self::load(&tx, &key)?;
        }
        tx.commit().map_err(err)?;
        Ok(Self { db, key })
    }
    fn seal(key: &[u8; 32], state: &State) -> Result<([u8; 12], Vec<u8>), String> {
        let nonce = random()?;
        let data = Zeroizing::new(serde_json::to_vec(state).map_err(err)?);
        let bytes = Aes256Gcm::new(key.into())
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &data,
                    aad: FORMAT,
                },
            )
            .map_err(|_| "Vault encryption failed")?;
        Ok((nonce, bytes))
    }
    fn load(db: &Connection, key: &[u8; 32]) -> Result<State, String> {
        let (nonce, bytes): ([u8; 12], Vec<u8>) = db
            .query_row("SELECT nonce,ciphertext FROM vault WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(err)?;
        let data = Zeroizing::new(
            Aes256Gcm::new(key.into())
                .decrypt(
                    Nonce::from_slice(&nonce),
                    Payload {
                        msg: &bytes,
                        aad: FORMAT,
                    },
                )
                .map_err(|_| "Incorrect password or damaged vault")?,
        );
        serde_json::from_slice(&data).map_err(|_| "Invalid vault contents".into())
    }

    // Acquire the write lock before reading so separate windows cannot lose updates.
    fn update(&self, edit: impl FnOnce(&mut State) -> Result<(), String>) -> Result<(), String> {
        let tx =
            Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate).map_err(err)?;
        let mut state = Self::load(&tx, &self.key)?;
        edit(&mut state)?;
        let (nonce, bytes) = Self::seal(&self.key, &state)?;
        tx.execute(
            "UPDATE vault SET nonce=?, ciphertext=? WHERE id=1",
            params![nonce, bytes],
        )
        .map_err(err)?;
        tx.commit().map_err(err)
    }
    pub fn list(&self) -> Result<Vec<Host>, String> {
        Ok(Self::load(&self.db, &self.key)?
            .hosts
            .iter()
            .map(|r| r.entry.clone())
            .collect())
    }
    pub fn get(&self, id: &str) -> Result<(Host, String, String), String> {
        let state = Self::load(&self.db, &self.key)?;
        let r = state
            .hosts
            .iter()
            .find(|r| r.entry.id == id)
            .ok_or("Host not found")?;
        Ok((r.entry.clone(), r.secret.clone(), r.passphrase.clone()))
    }
    // Returns the ID of the saved host, which is new when `entry.id` was empty.
    pub fn save(&self, entry: Host, secret: String, passphrase: String) -> Result<String, String> {
        if !entry.target() {
            return Err("Invalid host, port, label or username".into());
        }
        let mut record = Record {
            entry,
            secret,
            passphrase,
        };
        if !matches!(record.entry.kind.as_str(), "password" | "key") {
            return Err("Invalid credential kind".into());
        }
        let mut id = record.entry.id.clone();
        let saved = &mut id;
        self.update(move |state| {
            if record.entry.id.is_empty() {
                if record.secret.is_empty() {
                    return Err("Credential required".into());
                }
                record.entry.id = uuid::Uuid::new_v4().to_string();
                saved.clone_from(&record.entry.id);
                state.hosts.push(record);
            } else {
                let old = state
                    .hosts
                    .iter_mut()
                    .find(|r| r.entry.id == record.entry.id)
                    .ok_or("Host not found")?;
                if record.secret.is_empty() {
                    if old.entry.host != record.entry.host
                        || old.entry.port != record.entry.port
                        || old.entry.username != record.entry.username
                    {
                        return Err(
                            "Re-enter the credential when changing server, port or username".into(),
                        );
                    }
                    if old.entry.kind != record.entry.kind {
                        return Err("New credential required when changing kind".into());
                    }
                    std::mem::swap(&mut record.secret, &mut old.secret);
                    std::mem::swap(&mut record.passphrase, &mut old.passphrase);
                }
                *old = record;
            }
            Ok(())
        })?;
        Ok(id)
    }
    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.update(|state| {
            let i = state
                .hosts
                .iter()
                .position(|r| r.entry.id == id)
                .ok_or("Host not found")?;
            state.hosts.remove(i);
            state.categories.remove(id);
            Ok(())
        })
    }

    pub fn categories(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(Self::load(&self.db, &self.key)?.categories)
    }
    // An empty name removes the host from its category.
    pub fn categorize(&self, id: &str, category: &str) -> Result<(), String> {
        let name = category_name(category)?;
        if id.is_empty() || id.len() > 64 {
            return Err("Host not found".into());
        }
        self.update(|state| {
            if name.is_empty() {
                state.categories.remove(id);
            } else {
                state.categories.insert(id.into(), name.into());
            }
            Ok(())
        })
    }

    pub fn pin(&self, host: &str, port: u16) -> Result<Option<String>, String> {
        Ok(Self::load(&self.db, &self.key)?
            .fingerprint(host, port)
            .map(str::to_owned))
    }
    pub fn remember(&self, host: &str, port: u16, fingerprint: &str) -> Result<(), String> {
        if fingerprint.is_empty() {
            return Err("Fingerprint required".into());
        }
        self.update(|state| {
            match state.fingerprint(host, port) {
                Some(old) if old != fingerprint => return Err("SSH host key mismatch".into()),
                Some(_) => (),
                None => state.pins.push(Pin {
                    host: host.into(),
                    port,
                    fingerprint: fingerprint.into(),
                }),
            }
            Ok(())
        })
    }

    pub fn account(&self) -> Result<Option<(String, Zeroizing<String>)>, String> {
        Ok(Self::load(&self.db, &self.key)?
            .account
            .map(|a| (a.server.clone(), Zeroizing::new(a.refresh.0.clone()))))
    }
    // None forgets the saved sign-in.
    pub fn keep_account(&self, account: Option<(&str, &str)>) -> Result<(), String> {
        self.update(|state| {
            state.account = account.map(|(server, refresh)| Account {
                server: server.into(),
                refresh: Secret(refresh.into()),
            });
            Ok(())
        })
    }

    // The device's private sharing key. Created once; it never leaves the encrypted snapshot.
    pub fn identity(
        &self,
        fresh: impl FnOnce() -> Zeroizing<String>,
    ) -> Result<Zeroizing<String>, String> {
        let current = |state: &State| Zeroizing::new(state.identity.0.clone());
        let state = Self::load(&self.db, &self.key)?;
        if !state.identity.0.is_empty() {
            return Ok(current(&state));
        }
        let mut out = Zeroizing::new(String::new());
        self.update(|state| {
            if state.identity.0.is_empty() {
                state.identity = Secret(fresh().to_string());
            }
            out = current(state);
            Ok(())
        })?;
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_is_created_once_and_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let v = Vault::open(&path, "pw").unwrap();
        let other = Vault::open(&path, "pw").unwrap();
        let first = v
            .identity(|| Zeroizing::new("device-private-key".into()))
            .unwrap();
        let second = other.identity(|| unreachable!()).unwrap();
        assert_eq!(*first, "device-private-key");
        assert_eq!(*second, *first);
        v.save(host(), "secret".into(), String::new()).unwrap();
        drop(v);
        drop(other);
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.windows(first.len()).any(|w| w == first.as_bytes()));
        let v = Vault::open(&path, "pw").unwrap();
        assert_eq!(*v.identity(|| unreachable!()).unwrap(), *first);
        assert_eq!(v.list().unwrap().len(), 1);
        let old: State = serde_json::from_str(r#"{"hosts":[],"pins":[]}"#).unwrap();
        assert!(old.identity.0.is_empty());
    }
    #[test]
    fn saved_sign_in_is_encrypted_and_can_be_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let v = Vault::open(&path, "pw").unwrap();
        assert!(v.account().unwrap().is_none());
        v.keep_account(Some((
            "https://accounts.example.org",
            "device-session-token",
        )))
        .unwrap();
        drop(v);
        let bytes = std::fs::read(&path).unwrap();
        for value in ["accounts.example.org", "device-session-token"] {
            assert!(!bytes.windows(value.len()).any(|w| w == value.as_bytes()));
        }
        let v = Vault::open(&path, "pw").unwrap();
        let (server, refresh) = v.account().unwrap().unwrap();
        assert_eq!(server, "https://accounts.example.org");
        assert_eq!(*refresh, "device-session-token");
        v.keep_account(None).unwrap();
        assert!(v.account().unwrap().is_none());
        let old: State = serde_json::from_str(r#"{"hosts":[],"pins":[]}"#).unwrap();
        assert!(old.account.is_none());
    }
    #[test]
    fn vault_password_unlock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let empty = Vault::open(&path, "").is_err();
        let created = Vault::open(&path, "correct").is_ok();
        let rejected = Vault::open(&path, "incorrect").is_err();
        let unlocked = Vault::open(&path, "correct").is_ok();
        assert!(empty && created && rejected && unlocked);
    }

    fn host() -> Host {
        Host {
            id: String::new(),
            label: "private-label".into(),
            host: "hidden.example".into(),
            username: "private-user".into(),
            kind: "key".into(),
            tags: "private-tags".into(),
            port: 2222,
        }
    }
    #[test]
    fn reject_retargeted_credentials() {
        let d = tempfile::tempdir().unwrap();
        let v = Vault::open(&d.path().join("test"), "test").unwrap();
        v.save(host(), "original".into(), String::new()).unwrap();
        let mut entry = v.list().unwrap().remove(0);
        entry.host = "different.example".into();
        assert!(v.save(entry, String::new(), String::new()).is_err());
        let mut invalid = host();
        invalid.port = 0;
        assert!(v.save(invalid, "invalid".into(), String::new()).is_err());
    }
    #[test]
    fn vault_encrypted_host_lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let v = Vault::open(&path, "master-test-password").unwrap();
        v.save(host(), "private-key".into(), "private-phrase".into())
            .unwrap();
        drop(v);
        let bytes = std::fs::read(&path).unwrap();
        for value in [
            "private-label",
            "hidden.example",
            "private-user",
            "private-tags",
            "private-key",
            "private-phrase",
            "master-test-password",
        ] {
            assert!(!bytes.windows(value.len()).any(|w| w == value.as_bytes()));
        }
        let v = Vault::open(&path, "master-test-password").unwrap();
        let mut entry = v.list().unwrap().pop().unwrap();
        let id = entry.id.clone();
        assert!(!id.is_empty());
        entry.label = "edited".into();
        v.save(entry.clone(), String::new(), "ignored".into())
            .unwrap();
        let (saved, s, p) = v.get(&id).unwrap();
        assert_eq!(saved.label, "edited");
        assert_eq!(s, "private-key");
        assert_eq!(p, "private-phrase");
        entry.kind = "password".into();
        assert!(v.save(entry.clone(), String::new(), String::new()).is_err());
        v.save(entry, "new-password".into(), String::new()).unwrap();
        assert_eq!(v.get(&id).unwrap().1, "new-password");
        v.delete(&id).unwrap();
        assert!(v.get(&id).is_err());
        assert!(v.list().unwrap().is_empty());
    }

    #[test]
    fn categories_are_local_encrypted_and_follow_the_host() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let v = Vault::open(&path, "pw").unwrap();
        let id = v.save(host(), "secret".into(), String::new()).unwrap();
        assert_eq!(v.list().unwrap()[0].id, id);
        assert!(v.categories().unwrap().is_empty());
        v.categorize(&id, "  private-category ").unwrap();
        // A server shared by someone else is not in the vault but can still be grouped.
        v.categorize("shared-id", "Team").unwrap();
        assert!(v.categorize(&id, &"x".repeat(41)).is_err());
        assert!(v.categorize(&id, "a\nb").is_err());
        assert!(v.categorize("", "Team").is_err());
        let mut entry = v.list().unwrap().remove(0);
        entry.label = "renamed".into();
        assert_eq!(v.save(entry, String::new(), String::new()).unwrap(), id);
        drop(v);
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.windows(16).any(|w| w == b"private-category"));
        let v = Vault::open(&path, "pw").unwrap();
        let saved = v.categories().unwrap();
        assert_eq!(saved.get(&id).map(String::as_str), Some("private-category"));
        assert_eq!(saved.len(), 2);
        // The category is not part of the record that sharing seals for other accounts.
        assert!(!serde_json::to_string(&v.get(&id).unwrap().0)
            .unwrap()
            .contains("private-category"));
        v.categorize("shared-id", " ").unwrap();
        v.delete(&id).unwrap();
        assert!(v.categories().unwrap().is_empty());
        let old: State = serde_json::from_str(r#"{"hosts":[],"pins":[]}"#).unwrap();
        assert!(old.categories.is_empty());
    }
    #[test]
    fn vault_pins_are_authenticated_and_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let v = Vault::open(&path, "pw").unwrap();
        let other = Vault::open(&path, "pw").unwrap();
        let name = "pin-host.example";
        let fp = "SHA256:known-key";
        assert!(v.pin(name, 22).unwrap().is_none());
        v.remember(name, 22, fp).unwrap();
        other.remember(name, 22, fp).unwrap();
        assert!(other.remember(name, 22, "different").is_err());
        drop(v);
        drop(other);
        let v = Vault::open(&path, "pw").unwrap();
        assert_eq!(v.pin(name, 22).unwrap().as_deref(), Some(fp));
        assert!(v.pin(name, 23).unwrap().is_none());
        let bytes = std::fs::read(&path).unwrap();
        for value in [name, fp] {
            assert!(!bytes.windows(value.len()).any(|w| w == value.as_bytes()));
        }
        v.db.execute(
            "UPDATE vault SET ciphertext=zeroblob(length(ciphertext))",
            [],
        )
        .unwrap();
        assert!(v.pin(name, 22).is_err());
        assert!(v.remember(name, 22, "different").is_err());
        assert!(Vault::open(&path, "pw").is_err());
    }
}
