//! Seals host records for chosen accounts with HPKE (RFC 9180). The account server only relays the output.
use crate::vault::Host;
use base64::{engine::general_purpose::STANDARD, Engine};
use hpke::{
    aead::AesGcm256, kdf::HkdfSha256, kem::X25519HkdfSha256, Deserializable, Kem, OpModeR, OpModeS,
    Serializable,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

type Suite = X25519HkdfSha256;
type Private = <Suite as Kem>::PrivateKey;
type Public = <Suite as Kem>::PublicKey;
type Encapped = <Suite as Kem>::EncappedKey;

const INFO: &[u8] = b"harbor-ssh share v1";
// Padding hides the exact length of a password from the server.
const BLOCK: usize = 512;
const LIMIT: usize = 8192;
const UNVERIFIED: &str = "Shared server could not be verified";

#[derive(Serialize, Deserialize, zeroize::ZeroizeOnDrop)]
pub struct Item {
    #[zeroize(skip)]
    pub entry: Host,
    pub secret: String,
    pub passphrase: String,
}
// Bound into every seal, so a record cannot be replayed as another share, version, sender or recipient.
pub struct Context<'a> {
    pub share: &'a str,
    pub version: i64,
    pub sender: &'a str,
    pub recipient: &'a str,
}
impl Context<'_> {
    fn aad(&self) -> Vec<u8> {
        let mut out = self.version.to_be_bytes().to_vec();
        for part in [self.share, self.sender, self.recipient] {
            out.extend((part.len() as u32).to_be_bytes());
            out.extend(part.as_bytes());
        }
        out
    }
}
pub struct Sealed {
    pub encapped: String,
    pub sealed: String,
}
pub struct Identity {
    secret: Private,
    public: Public,
}
fn key(encoded: &str) -> Result<Public, String> {
    let bytes = STANDARD.decode(encoded).map_err(|_| "Invalid device key")?;
    Public::from_bytes(&bytes).map_err(|_| "Invalid device key".into())
}
// Short form of a device key for comparing over a separate channel.
pub fn fingerprint(encoded: &str) -> Result<String, String> {
    let hash = Sha256::digest(key(encoded)?.to_bytes());
    let groups: Vec<String> = hash[..16]
        .chunks(2)
        .map(|c| format!("{:02x}{:02x}", c[0], c[1]))
        .collect();
    Ok(groups.join(" "))
}
impl Identity {
    pub fn generate() -> Zeroizing<String> {
        let (secret, _) = Suite::gen_keypair();
        let mut bytes = Zeroizing::new([0u8; 32]);
        secret.write_exact(&mut *bytes);
        Zeroizing::new(STANDARD.encode(*bytes))
    }
    pub fn load(encoded: &str) -> Result<Self, String> {
        let bytes = Zeroizing::new(
            STANDARD
                .decode(encoded)
                .map_err(|_| "Invalid device identity")?,
        );
        let secret = Private::from_bytes(&bytes).map_err(|_| "Invalid device identity")?;
        let public = Suite::sk_to_pk(&secret);
        Ok(Self { secret, public })
    }
    pub fn public(&self) -> String {
        STANDARD.encode(self.public.to_bytes())
    }
    pub fn seal(&self, recipient: &str, context: &Context, item: &Item) -> Result<Sealed, String> {
        let mut data =
            Zeroizing::new(serde_json::to_vec(item).map_err(|_| "Cannot encode this server")?);
        let padded = data.len().div_ceil(BLOCK) * BLOCK;
        data.resize(padded, b' ');
        let (encapped, sealed) = hpke::single_shot_seal::<AesGcm256, HkdfSha256, Suite>(
            &OpModeS::Auth((self.secret.clone(), self.public.clone())),
            &key(recipient)?,
            INFO,
            &data,
            &context.aad(),
        )
        .map_err(|_| "Cannot encrypt for this account")?;
        if sealed.len() > LIMIT {
            return Err("Credential too large to share".into());
        }
        Ok(Sealed {
            encapped: STANDARD.encode(encapped.to_bytes()),
            sealed: STANDARD.encode(sealed),
        })
    }
    pub fn open(
        &self,
        sender: &str,
        context: &Context,
        encapped: &str,
        sealed: &str,
    ) -> Result<Item, String> {
        let encapped = STANDARD.decode(encapped).map_err(|_| UNVERIFIED)?;
        let encapped = Encapped::from_bytes(&encapped).map_err(|_| UNVERIFIED)?;
        let sealed = STANDARD.decode(sealed).map_err(|_| UNVERIFIED)?;
        let data = Zeroizing::new(
            hpke::single_shot_open::<AesGcm256, HkdfSha256, Suite>(
                &OpModeR::Auth(key(sender).map_err(|_| UNVERIFIED)?),
                &self.secret,
                &encapped,
                INFO,
                &sealed,
                &context.aad(),
            )
            .map_err(|_| UNVERIFIED)?,
        );
        serde_json::from_slice(&data).map_err(|_| UNVERIFIED.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(secret: &str) -> Item {
        Item {
            entry: Host {
                id: "host".into(),
                label: "Web".into(),
                host: "hidden.example".into(),
                username: "deploy".into(),
                kind: "password".into(),
                tags: String::new(),
                port: 22,
            },
            secret: secret.into(),
            passphrase: "phrase".into(),
        }
    }
    fn context<'a>(share: &'a str, version: i64, recipient: &'a str) -> Context<'a> {
        Context {
            share,
            version,
            sender: "admin",
            recipient,
        }
    }
    #[test]
    fn only_the_named_recipient_opens_the_exact_record() {
        let admin = Identity::load(&Identity::generate()).unwrap();
        let member = Identity::load(&Identity::generate()).unwrap();
        let other = Identity::load(&Identity::generate()).unwrap();
        let ctx = context("share", 1, "member");
        let out = admin
            .seal(&member.public(), &ctx, &item("hunter2-secret"))
            .unwrap();
        let got = member
            .open(&admin.public(), &ctx, &out.encapped, &out.sealed)
            .unwrap();
        assert_eq!(got.secret, "hunter2-secret");
        assert_eq!(got.passphrase, "phrase");
        assert_eq!(got.entry.host, "hidden.example");
        let raw = STANDARD.decode(&out.sealed).unwrap();
        for value in ["hunter2-secret", "hidden.example", "deploy", "phrase"] {
            assert!(!raw.windows(value.len()).any(|w| w == value.as_bytes()));
        }
        let open = |who: &Identity, from: &Identity, ctx: Context, encapped: &str, sealed: &str| {
            who.open(&from.public(), &ctx, encapped, sealed).is_ok()
        };
        let (e, s) = (out.encapped.as_str(), out.sealed.as_str());
        assert!(open(&member, &admin, context("share", 1, "member"), e, s));
        assert!(!open(&other, &admin, context("share", 1, "member"), e, s));
        assert!(!open(&admin, &admin, context("share", 1, "member"), e, s));
        assert!(!open(&member, &other, context("share", 1, "member"), e, s));
        assert!(!open(&member, &admin, context("share", 2, "member"), e, s));
        assert!(!open(&member, &admin, context("other", 1, "member"), e, s));
        assert!(!open(&member, &admin, context("share", 1, "other"), e, s));
        let mut sender = context("share", 1, "member");
        sender.sender = "other";
        assert!(!open(&member, &admin, sender, e, s));
        let mut damaged = raw.clone();
        damaged[0] ^= 1;
        let damaged = STANDARD.encode(damaged);
        assert!(!open(
            &member,
            &admin,
            context("share", 1, "member"),
            e,
            &damaged
        ));
        assert!(!open(&member, &admin, context("share", 1, "member"), s, s));
        assert!(!open(
            &member,
            &admin,
            context("share", 1, "member"),
            "?",
            s
        ));
    }
    #[test]
    fn length_is_padded_and_bounded() {
        let admin = Identity::load(&Identity::generate()).unwrap();
        let member = Identity::load(&Identity::generate()).unwrap();
        let ctx = context("share", 1, "member");
        let size = |secret: &str| {
            let out = admin.seal(&member.public(), &ctx, &item(secret)).unwrap();
            STANDARD.decode(out.sealed).unwrap().len()
        };
        assert_eq!(size("short"), size("a much longer password than that"));
        assert_eq!(size("short"), BLOCK + 16);
        assert!(size(&"k".repeat(4000)) <= LIMIT);
        assert!(admin
            .seal(&member.public(), &ctx, &item(&"k".repeat(LIMIT)))
            .is_err());
    }
    #[test]
    fn identity_is_stable_and_rejects_bad_keys() {
        let encoded = Identity::generate();
        assert_ne!(*encoded, *Identity::generate());
        let a = Identity::load(&encoded).unwrap();
        assert_eq!(a.public(), Identity::load(&encoded).unwrap().public());
        assert_eq!(STANDARD.decode(a.public()).unwrap().len(), 32);
        let print = fingerprint(&a.public()).unwrap();
        assert_eq!(print.len(), 39);
        assert_eq!(print, fingerprint(&a.public()).unwrap());
        let b = Identity::load(&Identity::generate()).unwrap();
        assert_ne!(print, fingerprint(&b.public()).unwrap());
        assert!(fingerprint("?").is_err());
        assert!(Identity::load("").is_err());
        assert!(Identity::load("not base64").is_err());
        assert!(Identity::load(&STANDARD.encode([1u8; 31])).is_err());
        let ctx = context("share", 1, "member");
        assert!(a.seal("", &ctx, &item("x")).is_err());
        assert!(a
            .seal(&STANDARD.encode([1u8; 31]), &ctx, &item("x"))
            .is_err());
        // A low-order point would give every recipient the same shared secret.
        assert!(a
            .seal(&STANDARD.encode([0u8; 32]), &ctx, &item("x"))
            .is_err());
    }
}
