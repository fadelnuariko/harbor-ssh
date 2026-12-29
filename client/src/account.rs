use serde::{Deserialize, Serialize};
use std::time::Duration;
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
// The token stays in this process; the UI only receives the profile.
#[derive(Clone)]
pub struct Session {
    base: String,
    token: Zeroizing<String>,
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
        .limit(65536)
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

pub fn sign_in(server: &str, email: &str, password: &str) -> Result<Session, String> {
    let base = base(server)?;
    let body = Zeroizing::new(
        serde_json::to_vec(&Login {
            email: email.trim(),
            password,
        })
        .map_err(|_| "Invalid sign-in details")?,
    );
    let (status, text) = send(&base, "login", None, Some(&body))?;
    let token = match status {
        200 => Zeroizing::new(
            serde_json::from_str::<Token>(&text)
                .map_err(|_| UNEXPECTED)?
                .token,
        ),
        400 | 401 => return Err("Incorrect email or password".into()),
        429 => return Err("Too many attempts. Try again in a minute.".into()),
        _ => return Err(format!("Account server error ({status})")),
    };
    let profile = me(&base, &token)?.ok_or(UNEXPECTED)?;
    Ok(Session {
        base,
        token,
        profile,
    })
}

impl Session {
    pub fn refresh(&self) -> Result<Option<Profile>, String> {
        me(&self.base, &self.token)
    }
    pub fn same(&self, other: &Session) -> bool {
        *self.token == *other.token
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
        let stale = Session {
            token: Zeroizing::new("stale".into()),
            ..session.clone()
        };
        assert!(stale.refresh().unwrap().is_none());
        assert!(!stale.same(&session));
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
