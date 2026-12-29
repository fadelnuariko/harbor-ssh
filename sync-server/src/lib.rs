//! Account service helpers. SSH credentials are never inputs to this API.
use argon2::{
    password_hash::{rand_core::OsRng, SaltString},
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
};
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Semaphore;
pub struct ErrApi(pub u16, pub &'static str);
pub type Res<T> = Result<T, ErrApi>;
impl IntoResponse for ErrApi {
    fn into_response(self) -> Response {
        (
            StatusCode::from_u16(self.0).unwrap(),
            Json(json!({"error":self.1})),
        )
            .into_response()
    }
}
impl From<sqlx::Error> for ErrApi {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error()
            .is_some_and(|e| e.is_unique_violation())
        {
            CONFLICT
        } else {
            INTERNAL
        }
    }
}
pub const INTERNAL: ErrApi = ErrApi(500, "Kesalahan internal");
pub const CONFLICT: ErrApi = ErrApi(409, "Data sudah ada atau berubah");
pub const DENIED: ErrApi = ErrApi(403, "Akses ditolak atau undangan tidak berlaku");
pub const AUTH: ErrApi = ErrApi(401, "Login gagal atau sesi tidak berlaku");
pub const LIMIT: ErrApi = ErrApi(429, "Terlalu banyak permintaan, coba lagi nanti");
pub const BAD: ErrApi = ErrApi(400, "Periksa data yang dimasukkan");
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}
pub fn digest(s: &str) -> Vec<u8> {
    Sha256::digest(s.as_bytes()).to_vec()
}
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub fn text(s: &str) -> Res<String> {
    let s = s.trim();
    if s.is_empty() || s.len() > 120 || s.chars().any(char::is_control) {
        return Err(BAD);
    }
    Ok(s.to_owned())
}
pub fn email(s: &str) -> Res<String> {
    let s = s.trim().to_ascii_lowercase();
    let (a, b) = s.split_once('@').ok_or(BAD)?;
    if s.len() > 254
        || a.is_empty()
        || !b.contains('.')
        || b.contains('@')
        || b.starts_with('.')
        || b.ends_with('.')
        || !s.bytes().all(|x| x.is_ascii_graphic())
    {
        return Err(BAD);
    }
    Ok(s)
}
// Bound memory and move Argon2 off the async executor. Keep the permit in the worker on cancellation.
static WORKERS: Semaphore = Semaphore::const_new(2);
pub async fn password(pass: String, phc: Option<String>) -> Res<String> {
    if pass.len() > 512 || phc.is_none() && pass.chars().count() < 12 {
        return Err(ErrApi(
            400,
            "Gunakan minimal 12 karakter, maksimal 512 byte",
        ));
    }
    let permit = WORKERS.try_acquire().map_err(|_| LIMIT)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if let Some(encoded) = phc {
            let h = PasswordHash::new(&encoded).map_err(|_| INTERNAL)?;
            Argon2::default()
                .verify_password(pass.as_bytes(), &h)
                .map_err(|_| AUTH)?;
            Ok(encoded)
        } else {
            Ok(Argon2::default()
                .hash_password(pass.as_bytes(), &SaltString::generate(&mut OsRng))
                .map_err(|_| INTERNAL)?
                .to_string())
        }
    })
    .await
    .map_err(|_| INTERNAL)?
}
