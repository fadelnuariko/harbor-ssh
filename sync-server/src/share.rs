//! Sharing records. Only public keys, display labels and ciphertext sealed on a device pass through here.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

const RECIPIENTS: usize = 50;
const SEALED: usize = 8192;
// Every account may share, so the number of shares one account can hold on the server is bounded.
const OWNED: i64 = 200;
pub const BODY: usize = 1 << 20;

fn bytes(s: &str, min: usize, max: usize) -> Res<Vec<u8>> {
    let v = STANDARD.decode(s).map_err(|_| BAD)?;
    if v.len() < min || v.len() > max {
        return Err(BAD);
    }
    Ok(v)
}
pub async fn forget(c: &mut SqliteConnection, account: &str) -> Res<()> {
    sqlx::query("DELETE FROM grants WHERE account=?")
        .bind(account)
        .execute(&mut *c)
        .await?;
    prune(c).await
}
async fn prune(c: &mut SqliteConnection) -> Res<()> {
    sqlx::query("DELETE FROM shares WHERE NOT EXISTS(SELECT 1 FROM grants WHERE share=shares.id)")
        .execute(c)
        .await?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    key: String,
    #[serde(default)]
    replace: bool,
}
pub async fn device(State(s): State<Shared>, h: HeaderMap, Json(body): Json<Device>) -> Out {
    let mut tx = s.db.begin_with("BEGIN IMMEDIATE").await?;
    let a = actor(&s, &h, &mut tx).await?;
    let key = bytes(&body.key, 32, 32)?;
    let old: Option<Vec<u8>> = sqlx::query_scalar("SELECT box_pub FROM devices WHERE account=?")
        .bind(&a.id)
        .fetch_optional(&mut *tx)
        .await?;
    if old.as_ref() != Some(&key) {
        if old.is_some() {
            if !body.replace {
                return Err(CONFLICT);
            }
            forget(&mut tx, &a.id).await?;
        }
        sqlx::query("INSERT INTO devices(account,box_pub,created) VALUES(?,?,?) ON CONFLICT(account) DO UPDATE SET box_pub=excluded.box_pub,created=excluded.created")
            .bind(&a.id)
            .bind(key)
            .bind(now())
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
pub async fn devices(State(s): State<Shared>, h: HeaderMap) -> Out {
    let mut tx = s.db.begin().await?;
    actor(&s, &h, &mut tx).await?;
    let rows = sqlx::query("SELECT a.id,a.name,a.email,a.role,d.box_pub FROM accounts a LEFT JOIN devices d ON d.account=a.id WHERE a.active=1 ORDER BY a.name")
        .fetch_all(&mut *tx)
        .await?;
    let result: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"id":r.get::<String,_>(0),"name":r.get::<String,_>(1),"email":r.get::<String,_>(2),"role":r.get::<String,_>(3),
                "key":r.get::<Option<Vec<u8>>,_>(4).map(|k|STANDARD.encode(k))})
        })
        .collect();
    Ok(Json(json!(result)))
}
pub async fn shares(State(s): State<Shared>, h: HeaderMap) -> Out {
    let mut tx = s.db.begin().await?;
    let a = actor(&s, &h, &mut tx).await?;
    let rows = sqlx::query("SELECT s.id,s.label,s.version,s.updated,s.sender,a.name,a.email,s.sender_pub,g.encapped,g.sealed FROM grants g JOIN shares s ON s.id=g.share JOIN accounts a ON a.id=s.sender WHERE g.account=? ORDER BY s.label,s.id")
        .bind(a.id)
        .fetch_all(&mut *tx)
        .await?;
    let result: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"id":r.get::<String,_>(0),"label":r.get::<String,_>(1),"version":r.get::<i64,_>(2),"updated":r.get::<i64,_>(3),
                "sender":{"id":r.get::<String,_>(4),"name":r.get::<String,_>(5),"email":r.get::<String,_>(6)},
                "key":STANDARD.encode(r.get::<Vec<u8>,_>(7)),"encapped":STANDARD.encode(r.get::<Vec<u8>,_>(8)),"sealed":STANDARD.encode(r.get::<Vec<u8>,_>(9))})
        })
        .collect();
    Ok(Json(json!(result)))
}
pub async fn access(State(s): State<Shared>, h: HeaderMap) -> Out {
    let mut tx = s.db.begin().await?;
    let a = actor(&s, &h, &mut tx).await?;
    // Owners and admins see every share; other accounts only the ones they sent.
    let rows = sqlx::query("SELECT s.id,s.label,s.version,s.updated,s.sender,a.name,r.id,r.name,r.email FROM shares s JOIN accounts a ON a.id=s.sender JOIN grants g ON g.share=s.id JOIN accounts r ON r.id=g.account WHERE ? OR s.sender=? ORDER BY s.label,s.id,r.name")
        .bind(a.manager().is_ok())
        .bind(&a.id)
        .fetch_all(&mut *tx)
        .await?;
    let mut result: Vec<Value> = Vec::new();
    for r in &rows {
        let sid: String = r.get(0);
        if result.last().is_none_or(|x| x["id"] != sid.as_str()) {
            result.push(json!({"id":sid,"label":r.get::<String,_>(1),"version":r.get::<i64,_>(2),"updated":r.get::<i64,_>(3),
                "sender":{"id":r.get::<String,_>(4),"name":r.get::<String,_>(5)},"accounts":[]}));
        }
        if let Some(Value::Array(list)) = result.last_mut().map(|x| &mut x["accounts"]) {
            list.push(json!({"id":r.get::<String,_>(6),"name":r.get::<String,_>(7),"email":r.get::<String,_>(8)}));
        }
    }
    Ok(Json(json!(result)))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    account: String,
    key: String,
    encapped: String,
    sealed: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Share {
    id: String,
    base: i64,
    label: String,
    key: String,
    grants: Vec<Grant>,
}
pub async fn share(State(s): State<Shared>, h: HeaderMap, Json(body): Json<Share>) -> Out {
    let mut tx = s.db.begin_with("BEGIN IMMEDIATE").await?;
    let a = actor(&s, &h, &mut tx).await?;
    let label = text(&body.label)?;
    let canonical = uuid::Uuid::parse_str(&body.id).map(|u| u.to_string()).ok();
    if canonical.as_deref() != Some(body.id.as_str())
        || body.base < 0
        || body.grants.is_empty()
        || body.grants.len() > RECIPIENTS
    {
        return Err(BAD);
    }
    let key = bytes(&body.key, 32, 32)?;
    let own: Option<Vec<u8>> = sqlx::query_scalar("SELECT box_pub FROM devices WHERE account=?")
        .bind(&a.id)
        .fetch_optional(&mut *tx)
        .await?;
    if own.as_ref() != Some(&key) {
        return Err(CONFLICT);
    }
    if body.base == 0 {
        let owned: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM shares WHERE sender=?")
            .bind(&a.id)
            .fetch_one(&mut *tx)
            .await?;
        if owned >= OWNED {
            return Err(LIMIT);
        }
        sqlx::query(
            "INSERT INTO shares(id,label,sender,sender_pub,version,updated) VALUES(?,?,?,?,1,?)",
        )
        .bind(&body.id)
        .bind(label)
        .bind(&a.id)
        .bind(key)
        .bind(now())
        .execute(&mut *tx)
        .await?;
    } else {
        // Only the account that created a share may replace it.
        if sqlx::query("UPDATE shares SET label=?,sender_pub=?,version=version+1,updated=? WHERE id=? AND version=? AND sender=?")
            .bind(label)
            .bind(key)
            .bind(now())
            .bind(&body.id)
            .bind(body.base)
            .bind(&a.id)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            != 1
        {
            return Err(CONFLICT);
        }
        sqlx::query("DELETE FROM grants WHERE share=?")
            .bind(&body.id)
            .execute(&mut *tx)
            .await?;
    }
    for g in &body.grants {
        let current: Option<Vec<u8>> = sqlx::query_scalar("SELECT d.box_pub FROM devices d JOIN accounts a ON a.id=d.account WHERE a.id=? AND a.active=1")
            .bind(&g.account)
            .fetch_optional(&mut *tx)
            .await?;
        if current != Some(bytes(&g.key, 32, 32)?) {
            return Err(CONFLICT);
        }
        sqlx::query("INSERT INTO grants(share,account,encapped,sealed) VALUES(?,?,?,?)")
            .bind(&body.id)
            .bind(&g.account)
            .bind(bytes(&g.encapped, 32, 32)?)
            .bind(bytes(&g.sealed, 16, SEALED)?)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"version":body.base+1})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unshare {
    id: String,
    account: Option<String>,
}
pub async fn unshare(State(s): State<Shared>, h: HeaderMap, Json(body): Json<Unshare>) -> Out {
    let mut tx = s.db.begin_with("BEGIN IMMEDIATE").await?;
    let a = actor(&s, &h, &mut tx).await?;
    let sender: Option<String> = sqlx::query_scalar("SELECT sender FROM shares WHERE id=?")
        .bind(&body.id)
        .fetch_optional(&mut *tx)
        .await?;
    // The sender may withdraw its own share; owners and admins may withdraw any.
    if sender.ok_or(CONFLICT)? != a.id {
        a.manager()?;
    }
    let done = if let Some(account) = body.account {
        sqlx::query("DELETE FROM grants WHERE share=? AND account=?")
            .bind(body.id)
            .bind(account)
            .execute(&mut *tx)
            .await?
    } else {
        sqlx::query("DELETE FROM shares WHERE id=?")
            .bind(body.id)
            .execute(&mut *tx)
            .await?
    };
    if done.rows_affected() != 1 {
        return Err(CONFLICT);
    }
    prune(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
