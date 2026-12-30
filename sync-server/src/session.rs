//! Device sessions. A desktop keeps a long random token and trades it for the usual one-hour token.
//! Only a digest of that token is stored. A password change, suspension or role change ends them all; logout does not.
use super::*;

const LIFETIME: i64 = 30 * 86400;
const DEVICES: i64 = 10;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    email: Option<String>,
    password: Option<String>,
    refresh: Option<String>,
}
pub async fn session(
    State(s): State<Shared>,
    Path(action): Path<String>,
    Json(body): Json<Request>,
) -> Out {
    if action == "open" {
        let (account, generation) = s
            .verify(&body.email.ok_or(BAD)?, body.password.ok_or(BAD)?)
            .await?;
        let refresh = format!("{}{}", id(), id());
        let mut tx = s.db.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("DELETE FROM sessions WHERE expires<=? OR generation<>(SELECT generation FROM accounts WHERE id=sessions.account)")
            .bind(now())
            .execute(&mut *tx)
            .await?;
        // The least recently used sessions make room for the new one.
        sqlx::query("DELETE FROM sessions WHERE account=? AND digest NOT IN (SELECT digest FROM sessions WHERE account=? ORDER BY used DESC,rowid DESC LIMIT ?)")
            .bind(&account)
            .bind(&account)
            .bind(DEVICES - 1)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO sessions(digest,account,generation,created,used,expires) VALUES(?,?,?,?,?,?)")
            .bind(digest(&refresh))
            .bind(&account)
            .bind(generation)
            .bind(now())
            .bind(now())
            .bind(now() + LIFETIME)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Json(
            json!({"token":s.token(account, generation)?,"refresh":refresh}),
        ));
    }
    let hash = digest(&body.refresh.ok_or(BAD)?);
    match action.as_str() {
        "renew" => {
            let row = sqlx::query("SELECT a.id,a.generation FROM sessions s JOIN accounts a ON a.id=s.account WHERE s.digest=? AND s.expires>? AND a.active=1 AND a.generation=s.generation")
                .bind(&hash)
                .bind(now())
                .fetch_optional(&s.db)
                .await?
                .ok_or(AUTH)?;
            sqlx::query("UPDATE sessions SET used=?,expires=? WHERE digest=?")
                .bind(now())
                .bind(now() + LIFETIME)
                .bind(hash)
                .execute(&s.db)
                .await?;
            s.issue(row.get(0), row.get(1))
        }
        "close" => {
            sqlx::query("DELETE FROM sessions WHERE digest=?")
                .bind(hash)
                .execute(&s.db)
                .await?;
            Ok(Json(json!({"ok":true})))
        }
        _ => Err(BAD),
    }
}
