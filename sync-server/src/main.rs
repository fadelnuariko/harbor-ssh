use axum::{
    extract::{DefaultBodyLimit, Path, State},
    http::HeaderMap,
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    Row, SqliteConnection, SqlitePool,
};
use std::{
    env,
    sync::{Arc, Mutex},
    time::Duration,
};
use subtle::ConstantTimeEq;
use sync_server::*;
mod session;
mod share;
struct App {
    db: SqlitePool,
    secret: String,
    bootstrap: Option<Vec<u8>>,
    dummy: String,
    budget: Mutex<(i64, u32)>,
}
type Shared = Arc<App>;
type Out = Res<Json<Value>>;
#[derive(Serialize, Deserialize)]
struct Claims {
    sub: String,
    exp: i64,
    generation: i64,
    iss: String,
    aud: String,
}
impl App {
    fn issue(&self, sub: String, generation: i64) -> Out {
        Ok(Json(json!({"token":self.token(sub, generation)?})))
    }
    fn token(&self, sub: String, generation: i64) -> Res<String> {
        let claims = Claims {
            sub,
            exp: now() + 3600,
            generation,
            iss: "harbor".into(),
            aud: "accounts".into(),
        };
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(self.secret.as_bytes()),
        )
        .map_err(|_| INTERNAL)
    }
    // Checks an email and password, returning the account ID and its token generation.
    async fn verify(&self, address: &str, pass: String) -> Res<(String, i64)> {
        self.throttle()?;
        let row = sqlx::query("SELECT id,phc,generation FROM accounts WHERE email=? AND active=1")
            .bind(email(address)?)
            .fetch_optional(&self.db)
            .await?;
        let phc = row
            .as_ref()
            .map(|r| r.get("phc"))
            .unwrap_or_else(|| self.dummy.clone());
        password(pass, Some(phc)).await?;
        let row = row.ok_or(AUTH)?;
        Ok((row.get("id"), row.get("generation")))
    }
    fn throttle(&self) -> Res<()> {
        let mut b = self.budget.lock().map_err(|_| INTERNAL)?;
        if now() - b.0 >= 60 {
            *b = (now(), 0)
        }
        if b.1 >= 60 {
            return Err(LIMIT);
        }
        b.1 += 1;
        Ok(())
    }
}
struct Actor {
    id: String,
    role: String,
    generation: i64,
}
impl Actor {
    fn manager(&self) -> Res<()> {
        if self.role == "member" {
            Err(DENIED)
        } else {
            Ok(())
        }
    }
}
async fn actor(app: &App, h: &HeaderMap, c: &mut SqliteConnection) -> Res<Actor> {
    let token = h
        .get("authorization")
        .and_then(|x| x.to_str().ok())
        .and_then(|x| x.strip_prefix("Bearer "))
        .ok_or(AUTH)?;
    let mut v = Validation::new(Algorithm::HS256);
    v.set_issuer(&["harbor"]);
    v.set_audience(&["accounts"]);
    v.leeway = 0;
    let cl = decode::<Claims>(token, &DecodingKey::from_secret(app.secret.as_bytes()), &v)
        .map_err(|_| AUTH)?
        .claims;
    let role: String =
        sqlx::query_scalar("SELECT role FROM accounts WHERE id=? AND active=1 AND generation=?")
            .bind(&cl.sub)
            .bind(cl.generation)
            .fetch_optional(c)
            .await?
            .ok_or(AUTH)?;
    Ok(Actor {
        id: cl.sub,
        role,
        generation: cl.generation,
    })
}
async fn configured(db: &SqlitePool) -> Res<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM organization)")
            .fetch_one(db)
            .await?,
    )
}
async fn status(State(s): State<Shared>) -> Out {
    Ok(Json(json!({"configured":configured(&s.db).await?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Signup {
    code: String,
    email: String,
    name: String,
    password: String,
    organization: Option<String>,
}
async fn register(s: Shared, input: Signup, setup: bool) -> Out {
    s.throttle()?;
    let email = email(&input.email)?;
    let name = text(&input.name)?;
    let hash = digest(&input.code);
    if setup {
        if configured(&s.db).await? {
            return Err(CONFLICT);
        }
        if !bool::from(s.bootstrap.as_ref().ok_or(DENIED)?.ct_eq(&hash)) {
            return Err(DENIED);
        }
    } else if !sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM invitations WHERE email=? AND digest=? AND expires>?)",
    )
    .bind(&email)
    .bind(&hash)
    .bind(now())
    .fetch_one(&s.db)
    .await?
    {
        return Err(DENIED);
    }
    let phc = password(input.password, None).await?;
    let mut tx = s.db.begin_with("BEGIN IMMEDIATE").await?;
    if setup {
        let org = text(&input.organization.ok_or(BAD)?)?;
        sqlx::query("INSERT INTO organization VALUES(1,?)")
            .bind(org)
            .execute(&mut *tx)
            .await?;
    } else if sqlx::query("DELETE FROM invitations WHERE email=? AND digest=? AND expires>?")
        .bind(&email)
        .bind(hash)
        .bind(now())
        .execute(&mut *tx)
        .await?
        .rows_affected()
        != 1
    {
        return Err(DENIED);
    }
    let uid = id();
    sqlx::query("INSERT INTO accounts(id,name,email,phc,role) VALUES(?,?,?,?,?)")
        .bind(&uid)
        .bind(name)
        .bind(email)
        .bind(phc)
        .bind(if setup { "owner" } else { "member" })
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    s.issue(uid, 0)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    email: String,
    password: String,
}
async fn login(State(s): State<Shared>, Json(body): Json<Login>) -> Out {
    let (id, generation) = s.verify(&body.email, body.password).await?;
    s.issue(id, generation)
}
async fn read(State(s): State<Shared>, Path(path): Path<String>, h: HeaderMap) -> Out {
    let mut tx = s.db.begin().await?;
    let a = actor(&s, &h, &mut tx).await?;
    if path == "me" {
        let row=sqlx::query("SELECT a.name,a.email,o.name AS org FROM accounts a CROSS JOIN organization o WHERE a.id=?").bind(a.id.clone()).fetch_one(&mut *tx).await?;
        return Ok(Json(
            json!({"id":a.id,"role":a.role,"name":row.get::<String,_>("name"),"email":row.get::<String,_>("email"),"organization":row.get::<String,_>("org")}),
        ));
    }
    a.manager()?;
    let result:Vec<Value>=match path.as_str(){
 "members"=>sqlx::query("SELECT id,email,name,role,active FROM accounts ORDER BY name").fetch_all(&mut *tx).await?.iter().map(|r|json!({"id":r.get::<String,_>(0),"email":r.get::<String,_>(1),"name":r.get::<String,_>(2),"role":r.get::<String,_>(3),"active":r.get::<bool,_>(4)})).collect(),
 "invites"=>sqlx::query("SELECT id,email,expires FROM invitations WHERE expires>? ORDER BY expires").bind(now()).fetch_all(&mut *tx).await?.iter().map(|r|json!({"id":r.get::<String,_>(0),"email":r.get::<String,_>(1),"expires":r.get::<i64,_>(2)})).collect(),
 _=>return Err(BAD)};
    Ok(Json(json!(result)))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    id: Option<String>,
    email: Option<String>,
    role: Option<String>,
    active: Option<bool>,
    password: Option<String>,
    new_password: Option<String>,
}
async fn write(
    State(s): State<Shared>,
    Path(path): Path<String>,
    h: HeaderMap,
    Json(body): Json<Change>,
) -> Out {
    if path == "password" {
        let mut c = s.db.acquire().await?;
        let a = actor(&s, &h, &mut c).await?;
        s.throttle()?;
        let old = sqlx::query_scalar("SELECT phc FROM accounts WHERE id=?")
            .bind(&a.id)
            .fetch_one(&mut *c)
            .await?;
        drop(c);
        password(body.password.ok_or(BAD)?, Some(old)).await?;
        let phc = password(body.new_password.ok_or(BAD)?, None).await?;
        if sqlx::query("UPDATE accounts SET phc=?,generation=generation+1 WHERE id=? AND generation=? AND active=1").bind(phc).bind(a.id).bind(a.generation).execute(&s.db).await?.rows_affected()!=1{return Err(AUTH)}
        return Ok(Json(json!({"ok":true})));
    }
    let mut tx = s.db.begin_with("BEGIN IMMEDIATE").await?;
    let a = actor(&s, &h, &mut tx).await?;
    let mut result = json!({"ok":true});
    if path != "logout" {
        a.manager()?
    }
    match path.as_str() {
        "logout" => {
            sqlx::query("UPDATE accounts SET generation=generation+1 WHERE id=?")
                .bind(&a.id)
                .execute(&mut *tx)
                .await?;
            // Signing out ends every issued token. Device sessions move to the new generation, so a
            // desktop stays signed in; a password change, suspension or role change still ends them.
            sqlx::query("UPDATE sessions SET generation=? WHERE account=? AND generation=?")
                .bind(a.generation + 1)
                .bind(&a.id)
                .bind(a.generation)
                .execute(&mut *tx)
                .await?;
        }
        "invite" => {
            let email = email(&body.email.ok_or(BAD)?)?;
            if sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM accounts WHERE email=?)")
                .bind(&email)
                .fetch_one(&mut *tx)
                .await?
            {
                return Err(CONFLICT);
            }
            sqlx::query("DELETE FROM invitations WHERE expires<=?")
                .bind(now())
                .execute(&mut *tx)
                .await?;
            let code = format!("{}{}", id(), id());
            let expires = now() + 86400;
            sqlx::query(
                "INSERT INTO invitations(id,email,digest,expires,creator) VALUES(?,?,?,?,?)",
            )
            .bind(id())
            .bind(email)
            .bind(digest(&code))
            .bind(expires)
            .bind(a.id)
            .execute(&mut *tx)
            .await?;
            result = json!({"code":code,"expires":expires});
        }
        "revoke" => {
            if sqlx::query("DELETE FROM invitations WHERE id=?")
                .bind(body.id.ok_or(BAD)?)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                != 1
            {
                return Err(CONFLICT);
            }
        }
        "member" => {
            let uid = body.id.ok_or(BAD)?;
            let role = body.role.ok_or(BAD)?;
            let active = body.active.ok_or(BAD)?;
            let previous: String = sqlx::query_scalar("SELECT role FROM accounts WHERE id=?")
                .bind(&uid)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(BAD)?;
            if previous == "owner"
                || !matches!(role.as_str(), "admin" | "member")
                || (a.role != "owner" && (role != "member" || previous != "member"))
            {
                return Err(DENIED);
            }
            sqlx::query("UPDATE accounts SET role=?, active=?, generation=generation+1 WHERE id=?")
                .bind(&role)
                .bind(active)
                .bind(&uid)
                .execute(&mut *tx)
                .await?;
            if !active {
                share::forget(&mut tx, &uid).await?;
            }
            if !active || role != "admin" {
                sqlx::query("DELETE FROM invitations WHERE creator=?")
                    .bind(uid)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        _ => return Err(BAD),
    }
    tx.commit().await?;
    Ok(Json(result))
}
#[tokio::main(worker_threads = 2)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let secret = env::var("HARBOR_JWT")?;
    let setup = env::var("HARBOR_SETUP").ok();
    if secret.len() < 32 || setup.as_ref().is_some_and(|x| x.len() < 32 || x == &secret) {
        return Err("Use independent random secrets of at least 32 bytes".into());
    }
    let options = SqliteConnectOptions::new()
        .filename("accounts.sqlite")
        .create_if_missing(true)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let db = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await?;
    sqlx::raw_sql(include_str!("../accounts.sql"))
        .execute(&db)
        .await?;
    if setup.is_none() && !configured(&db).await.map_err(|_| "Invalid database")? {
        return Err("HARBOR_SETUP required for first run".into());
    }
    let state = Arc::new(App {
        db,
        secret,
        bootstrap: setup.map(|x| digest(&x)),
        dummy: password(id(), None)
            .await
            .map_err(|_| "Argon2 unavailable")?,
        budget: Mutex::new((now(), 0)),
    });
    let app=Router::new().route("/",get(||async{Html(include_str!("../web/index.html"))}))
 .route("/app.js",get(||async{([("content-type","text/javascript; charset=utf-8")],include_str!("../web/app.js"))}))
 .route("/style.css",get(||async{([("content-type","text/css; charset=utf-8")],include_str!("../web/style.css"))}))
 .route("/api/status",get(status)).route("/api/login",post(login))
 .route("/api/setup",post(|State(s):State<Shared>,Json(input):Json<Signup>|register(s,input,true)))
 .route("/api/join",post(|State(s):State<Shared>,Json(input):Json<Signup>|register(s,input,false)))
 .route("/api/device",post(share::device)).route("/api/devices",get(share::devices))
 .route("/api/shares",get(share::shares)).route("/api/access",get(share::access))
 .route("/api/unshare",post(share::unshare)).route("/api/session/{action}",post(session::session))
 .route("/api/share",post(share::share).layer(DefaultBodyLimit::max(share::BODY)))
 .route("/api/{action}",get(read).post(write)).layer(DefaultBodyLimit::max(8192))
 .layer(axum::middleware::map_response(|mut response:axum::response::Response|async move{
 for(k,v) in [("cache-control","no-store"),("content-security-policy","default-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"),("referrer-policy","no-referrer"),("x-content-type-options","nosniff")] {response.headers_mut().insert(k,v.parse().unwrap());}response.into_response()})).with_state(state);
    let port: u16 = env::var("HARBOR_PORT")
        .unwrap_or_else(|_| "8787".into())
        .parse()?;
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    eprintln!("Harbor accounts: {}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}
