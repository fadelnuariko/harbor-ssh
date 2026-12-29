//! Sharing flows that join the vault, the account server and HPKE sealing.
use crate::{
    account::{Grant, Session},
    share::{fingerprint, Context, Identity, Item},
    vault::Vault,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub fn identity(vault: &Vault) -> Result<Identity, String> {
    Identity::load(&vault.identity(Identity::generate)?)
}
pub struct Received {
    pub item: Item,
    pub sender: String,
    pub fingerprint: String,
}
// Records that fail verification are counted, never shown.
pub fn inbox(identity: &Identity, session: &Session) -> Result<(Vec<Received>, usize), String> {
    let mut out = Vec::new();
    let mut failed = 0;
    for r in session.incoming()? {
        let context = Context {
            share: &r.id,
            version: r.version,
            sender: &r.sender.id,
            recipient: &session.profile.id,
        };
        let opened = identity
            .open(&r.key, &context, &r.encapped, &r.sealed)
            .ok()
            .filter(|item| item.entry.id == r.id && item.entry.valid());
        match (opened, fingerprint(&r.key)) {
            (Some(item), Ok(fingerprint)) => out.push(Received {
                item,
                sender: r.sender.name,
                fingerprint,
            }),
            _ => failed += 1,
        }
    }
    Ok((out, failed))
}
#[derive(Serialize)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub email: String,
    pub role: String,
    pub key: Option<String>,
    pub fingerprint: Option<String>,
    pub selected: bool,
}
#[derive(Serialize)]
pub struct Targets {
    pub base: i64,
    pub accounts: Vec<Target>,
}
// Hosts this account shares, with the number of receiving accounts. Only decorates the list, so a failure is not an error.
pub fn outgoing(session: &Session) -> HashMap<String, usize> {
    session
        .access()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.sender.id == session.profile.id)
        .map(|s| (s.id, s.accounts.len()))
        .collect()
}
pub fn targets(session: &Session, id: &str) -> Result<Targets, String> {
    // Owners and admins are also sent the shares of other accounts; only this account's own count here.
    let current = session
        .access()?
        .into_iter()
        .find(|s| s.id == id && s.sender.id == session.profile.id);
    let accounts = session
        .directory()?
        .into_iter()
        .filter(|m| m.id != session.profile.id)
        .map(|m| Target {
            selected: current
                .as_ref()
                .is_some_and(|s| s.accounts.iter().any(|a| a.id == m.id)),
            fingerprint: m.key.as_deref().and_then(|k| fingerprint(k).ok()),
            id: m.id,
            name: m.name,
            email: m.email,
            role: m.role,
            key: m.key,
        })
        .collect();
    Ok(Targets {
        base: current.map_or(0, |s| s.version),
        accounts,
    })
}
// The keys are the ones the user was shown; the server refuses the write if any has changed since.
#[derive(Deserialize)]
pub struct Pick {
    pub account: String,
    pub key: String,
}
pub fn publish(
    identity: &Identity,
    session: &Session,
    item: &Item,
    base: i64,
    picks: &[Pick],
) -> Result<(), String> {
    let id = &item.entry.id;
    if picks.is_empty() {
        return if base > 0 {
            session.unshare(id)
        } else {
            Ok(())
        };
    }
    let mut grants = Vec::new();
    for pick in picks {
        let context = Context {
            share: id,
            version: base + 1,
            sender: &session.profile.id,
            recipient: &pick.account,
        };
        let sealed = identity.seal(&pick.key, &context, item)?;
        grants.push(Grant {
            account: pick.account.clone(),
            key: pick.key.clone(),
            encapped: sealed.encapped,
            sealed: sealed.sealed,
        });
    }
    session.share(id, base, &item.entry.label, &identity.public(), grants)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{account::sign_in, vault::Host};
    #[test]
    #[ignore = "requires tests/account.py"]
    fn live() {
        let var = |key| std::env::var(key).unwrap();
        let url = var("TEST_ACCOUNT_URL");
        let owner = sign_in(
            &url,
            &var("TEST_ACCOUNT_EMAIL"),
            &var("TEST_ACCOUNT_PASSWORD"),
        )
        .unwrap();
        let member = sign_in(
            &url,
            &var("TEST_MEMBER_EMAIL"),
            &var("TEST_MEMBER_PASSWORD"),
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let vault =
            |name: &str| Vault::open(&dir.path().join(name), "not a real passphrase").unwrap();
        let (mine, theirs) = (vault("owner"), vault("member"));
        let admin = identity(&mine).unwrap();
        assert_eq!(admin.public(), identity(&mine).unwrap().public());
        let device = identity(&theirs).unwrap();
        mine.save(
            Host {
                id: String::new(),
                label: "Web".into(),
                host: "hidden.example".into(),
                username: "deploy".into(),
                kind: "password".into(),
                tags: String::new(),
                port: 2222,
            },
            "shared-secret".into(),
            String::new(),
        )
        .unwrap();
        let id = mine.list().unwrap().remove(0).id;
        let item = || {
            let (entry, secret, passphrase) = mine.get(&id).unwrap();
            Item {
                entry,
                secret,
                passphrase,
            }
        };
        let picks = |t: &Targets| -> Vec<Pick> {
            t.accounts
                .iter()
                .map(|a| Pick {
                    account: a.id.clone(),
                    key: a.key.clone().unwrap(),
                })
                .collect()
        };

        assert!(owner.publish(&admin.public(), false).unwrap());
        // Every account may look up the others to share with them.
        let seen = targets(&member, &id).unwrap();
        assert_eq!((seen.base, seen.accounts.len()), (0, 1));
        assert_eq!(
            seen.accounts[0].key.as_deref(),
            Some(admin.public().as_str())
        );
        let before = targets(&owner, &id).unwrap();
        assert_eq!(before.base, 0);
        assert_eq!(before.accounts.len(), 1);
        assert!(before.accounts[0].key.is_none() && !before.accounts[0].selected);

        assert!(member.publish(&device.public(), false).unwrap());
        assert!(member.publish(&device.public(), false).unwrap());
        assert!(!member.publish(&admin.public(), false).unwrap());
        let ready = targets(&owner, &id).unwrap();
        assert_eq!(
            ready.accounts[0].key.as_deref(),
            Some(device.public().as_str())
        );
        assert!(outgoing(&owner).is_empty());
        publish(&admin, &owner, &item(), 0, &picks(&ready)).unwrap();
        assert!(publish(&admin, &owner, &item(), 0, &picks(&ready)).is_err());
        assert_eq!(outgoing(&owner).get(&id), Some(&1));
        assert!(outgoing(&member).is_empty());

        let (got, failed) = inbox(&device, &member).unwrap();
        assert_eq!((got.len(), failed), (1, 0));
        assert_eq!(got[0].item.secret, "shared-secret");
        assert_eq!(got[0].item.entry.host, "hidden.example");
        assert_eq!(got[0].item.entry.id, id);
        assert_eq!(got[0].sender, owner.profile.name);
        assert_eq!(got[0].fingerprint, fingerprint(&admin.public()).unwrap());
        assert_eq!(inbox(&admin, &owner).unwrap().0.len(), 0);
        // Another device cannot read what was sealed for this one.
        assert_eq!(inbox(&admin, &member).unwrap().1, 1);

        let shared = targets(&owner, &id).unwrap();
        assert_eq!(shared.base, 1);
        assert!(shared.accounts[0].selected);
        mine.save(
            mine.get(&id).unwrap().0,
            "rotated-secret".into(),
            String::new(),
        )
        .unwrap();
        publish(&admin, &owner, &item(), 1, &picks(&shared)).unwrap();
        assert_eq!(
            inbox(&device, &member).unwrap().0[0].item.secret,
            "rotated-secret"
        );

        // A replaced device key drops what was sealed for the old one and blocks stale picks.
        let renewed = identity(&vault("renewed")).unwrap();
        assert!(member.publish(&renewed.public(), true).unwrap());
        let (got, failed) = inbox(&renewed, &member).unwrap();
        assert_eq!((got.len(), failed), (0, 0));
        assert!(publish(&admin, &owner, &item(), 0, &picks(&shared)).is_err());
        let again = targets(&owner, &id).unwrap();
        assert_eq!(again.base, 0);
        publish(&admin, &owner, &item(), 0, &picks(&again)).unwrap();
        assert_eq!(inbox(&renewed, &member).unwrap().0.len(), 1);
        publish(&admin, &owner, &item(), 1, &[]).unwrap();
        assert_eq!(inbox(&renewed, &member).unwrap().0.len(), 0);
        assert_eq!(targets(&owner, &id).unwrap().base, 0);

        // A member shares its own host with the owner; nobody else can replace that share.
        let own = theirs
            .save(
                Host {
                    id: String::new(),
                    label: "Member box".into(),
                    host: "member.example".into(),
                    username: "dev".into(),
                    kind: "password".into(),
                    tags: String::new(),
                    port: 22,
                },
                "member-secret".into(),
                String::new(),
            )
            .unwrap();
        let (entry, secret, passphrase) = theirs.get(&own).unwrap();
        let offer = Item {
            entry,
            secret,
            passphrase,
        };
        let to_owner = targets(&member, &own).unwrap();
        assert_eq!((to_owner.base, to_owner.accounts.len()), (0, 1));
        publish(&renewed, &member, &offer, 0, &picks(&to_owner)).unwrap();
        let (got, failed) = inbox(&admin, &owner).unwrap();
        assert_eq!((got.len(), failed), (1, 0));
        assert_eq!(got[0].item.secret, "member-secret");
        assert_eq!(got[0].sender, member.profile.name);
        assert_eq!(outgoing(&member).get(&own), Some(&1));
        assert!(outgoing(&owner).is_empty());
        let intruder = targets(&owner, &own).unwrap();
        assert_eq!(intruder.base, 0);
        for base in [0, 1] {
            assert!(publish(&admin, &owner, &offer, base, &picks(&intruder)).is_err());
        }
        assert_eq!(
            inbox(&admin, &owner).unwrap().0[0].item.secret,
            "member-secret"
        );
        publish(&renewed, &member, &offer, 1, &[]).unwrap();
        assert_eq!(inbox(&admin, &owner).unwrap().0.len(), 0);
        assert!(outgoing(&member).is_empty());
    }
}
