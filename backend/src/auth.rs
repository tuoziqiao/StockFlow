use crate::{
    error::*,
    middleware::{cookie, single},
    state::App,
};
use argon2::{
    Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version,
    password_hash::SaltString,
};
use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{Sqlite, Transaction};
use subtle::ConstantTimeEq;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

pub type Tx<'a> = Transaction<'a, Sqlite>;
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|&b| {
            [
                DIGITS[(b >> 4) as usize] as char,
                DIGITS[(b & 15) as usize] as char,
            ]
        })
        .collect()
}
pub fn random() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| INTERNAL)?;
    Ok(hex(&bytes))
}
fn digest(s: &str) -> String {
    hex(&Sha256::digest(s.as_bytes()))
}
fn csrf(sid: &str) -> String {
    digest(&format!("stockflow-csrf:{sid}"))
}
fn same(a: &str, b: &str) -> bool {
    bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}
pub fn stamp(t: OffsetDateTime) -> Result<String> {
    t.replace_nanosecond(0)
        .map_err(|_| INTERNAL)?
        .format(&Rfc3339)
        .map_err(|_| INTERNAL)
}
pub fn now() -> Result<String> {
    stamp(OffsetDateTime::now_utc())
}
fn algorithm() -> Result<Argon2<'static>> {
    Ok(Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(65536, 3, 1, None).map_err(|_| INTERNAL)?,
    ))
}
pub fn hash(password: &str) -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| INTERNAL)?;
    let salt = SaltString::encode_b64(&bytes).map_err(|_| INTERNAL)?;
    algorithm()?
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| INTERNAL)
}
fn verify(password: &str, encoded: &str) -> Result<bool> {
    let phc = PasswordHash::new(encoded).map_err(|_| INTERNAL)?;
    Ok(algorithm()?
        .verify_password(password.as_bytes(), &phc)
        .is_ok())
}
pub async fn work<T: Send + 'static>(
    app: &App,
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let permit = app.workers.clone().try_acquire_owned().map_err(|_| BUSY)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        f()
    })
    .await
    .map_err(|_| INTERNAL)?
}
pub fn password(value: &str) -> Result<()> {
    if !(12..=128).contains(&value.chars().count()) {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "PASSWORD_LENGTH",
            "密码长度须为 12 至 128 个字符",
        ));
    }
    Ok(())
}
pub fn key(name: &str) -> Result<String> {
    let s = name.trim();
    if !(3..=64).contains(&s.len())
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    {
        return Err(INVALID);
    }
    Ok(s.to_ascii_lowercase())
}
pub async fn audit(
    tx: &mut Tx<'_>,
    actor: Option<i64>,
    action: &str,
    target: Option<i64>,
    success: bool,
) -> Result<()> {
    sqlx::query("INSERT INTO operation_logs(actor_id,actor_name_snapshot,action,entity_type,entity_id,result,summary_json,request_id,created_at)
        VALUES(?,(SELECT display_name FROM users WHERE id=?),?,'user',?,?,'{}',?,?)")
        .bind(actor).bind(actor).bind(action).bind(target.map(|v|v.to_string()))
        .bind(if success{"SUCCESS"}else{"FAILURE"}).bind(request_id()).bind(now()?).execute(&mut **tx).await?;
    Ok(())
}

pub struct Actor {
    pub id: i64,
    pub name: String,
    pub username: String,
    pub permissions: Vec<String>,
    pub admin: bool,
    pub change: bool,
    pub csrf: String,
    pub sid: String,
}
impl Actor {
    pub fn require(&self, permission: &str) -> Result<()> {
        if self.change || !self.permissions.iter().any(|p| p == permission) {
            return Err(DENIED);
        }
        Ok(())
    }
}

/// 在调用方持有的写事务内核对会话、当前权限和 CSRF，再允许任何写入。
pub async fn authorize(
    app: &App,
    tx: &mut Tx<'_>,
    headers: &HeaderMap,
    write: bool,
) -> Result<Actor> {
    let raw = cookie(headers, "sf_session").ok_or(LOGIN)?;
    let sid = digest(raw);
    let instant = OffsetDateTime::now_utc();
    let current = stamp(instant)?;
    let (id,name,username,change,csrf_hash,admin):(i64,String,String,bool,String,bool)=sqlx::query_as(
      "SELECT u.id,u.display_name,u.username,u.must_change_password,s.csrf_hash,
       EXISTS(SELECT 1 FROM user_roles ur JOIN roles r ON r.id=ur.role_id WHERE ur.user_id=u.id AND r.code='ADMIN')
       FROM sessions s JOIN users u ON s.user_id=u.id
       WHERE s.id_hash=? AND s.auth_version=u.auth_version AND u.is_active=1 AND s.expires_at>? AND s.absolute_expires_at>?")
       .bind(&sid).bind(&current).bind(&current).fetch_optional(&mut **tx).await?.ok_or(LOGIN)?;
    let token = csrf(raw);
    if write
        && !same(
            &digest(single(headers, "x-csrf-token").ok_or(DENIED)?),
            &csrf_hash,
        )
    {
        return Err(DENIED);
    }
    let permissions = if change {
        Vec::new()
    } else {
        sqlx::query_scalar("SELECT DISTINCT rp.permission_code FROM user_roles ur JOIN role_permissions rp ON rp.role_id=ur.role_id WHERE ur.user_id=? ORDER BY 1")
        .bind(id).fetch_all(&mut **tx).await?
    };
    sqlx::query(
        "UPDATE sessions SET last_seen_at=?,expires_at=min(absolute_expires_at,?) WHERE id_hash=?",
    )
    .bind(current)
    .bind(stamp(
        instant + Duration::minutes(app.session.idle_minutes),
    )?)
    .bind(&sid)
    .execute(&mut **tx)
    .await?;
    Ok(Actor {
        id,
        name,
        username,
        change,
        permissions,
        admin,
        csrf: token,
        sid,
    })
}
pub async fn issue(app: &App, tx: &mut Tx<'_>, id: i64, headers: &HeaderMap) -> Result<String> {
    if let Some(old) = cookie(headers, "sf_session") {
        sqlx::query("DELETE FROM sessions WHERE id_hash=?")
            .bind(digest(old))
            .execute(&mut **tx)
            .await?;
    }
    let raw = random()?;
    let instant = OffsetDateTime::now_utc();
    let current = stamp(instant)?;
    sqlx::query("INSERT INTO sessions(id_hash,user_id,auth_version,csrf_hash,created_at,last_seen_at,expires_at,absolute_expires_at)
      SELECT ?,id,auth_version,?,?,?,?,? FROM users WHERE id=? AND is_active=1")
      .bind(digest(&raw)).bind(digest(&csrf(&raw))).bind(&current).bind(&current)
      .bind(stamp(instant+Duration::minutes(app.session.idle_minutes))?)
      .bind(stamp(instant+Duration::hours(app.session.absolute_hours))?).bind(id).execute(&mut **tx).await?;
    Ok(raw)
}
fn set_cookie(resp: &mut Response, name: &str, value: &str, options: &str) -> Result<()> {
    resp.headers_mut().append(
        "set-cookie",
        format!("{name}={value}; Path=/; HttpOnly; SameSite=Strict{options}")
            .parse()
            .map_err(|_| INTERNAL)?,
    );
    Ok(())
}
fn session_response(raw: &str) -> Result<Response> {
    let mut res = data(json!({"ok":true}));
    set_cookie(
        &mut res,
        "sf_session",
        raw,
        if raw.is_empty() { "; Max-Age=0" } else { "" },
    )?;
    set_cookie(&mut res, "sf_pre", "", "; Max-Age=0")?;
    Ok(res)
}

pub async fn write_tx(app: &App) -> Result<Tx<'static>> {
    Ok(app.db.begin_with("BEGIN IMMEDIATE").await?)
}
pub async fn me(app: &App, h: &HeaderMap, token_only: bool) -> Result<Response> {
    let mut tx = write_tx(app).await?;
    let a = authorize(app, &mut tx, h, false).await?;
    tx.commit().await?;
    Ok(data(if token_only {
        json!({"csrf_token":a.csrf})
    } else {
        json!({"id":a.id,"display_name":a.name,"username":a.username,"permissions":a.permissions,"must_change_password":a.change,"csrf_token":a.csrf,"is_admin":a.admin && !a.change})
    }))
}

pub fn preflight(headers: &HeaderMap) -> Result<()> {
    let token = single(headers, "x-csrf-token").ok_or(DENIED)?;
    if ["sf_pre", "sf_session"]
        .iter()
        .any(|name| cookie(headers, name).is_some_and(|raw| same(&csrf(raw), token)))
    {
        Ok(())
    } else {
        Err(DENIED)
    }
}
pub async fn csrf_token(app: &App, h: &HeaderMap) -> Result<Response> {
    match me(app, h, true).await {
        Err(e) if e.0 == StatusCode::UNAUTHORIZED => {
            let raw = random()?;
            let mut res = data(json!({"csrf_token":csrf(&raw)}));
            set_cookie(&mut res, "sf_pre", &raw, "; Max-Age=600")?;
            Ok(res)
        }
        result => result,
    }
}
pub async fn initialized(db: &sqlx::SqlitePool) -> Result<bool> {
    Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users)")
        .fetch_one(db)
        .await?)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    username: String,
    display_name: String,
    password: String,
    token: String,
}
pub async fn setup(app: &App, input: Setup) -> Result<Response> {
    app.throttle("setup".into(), 10)?;
    let login = key(&input.username)?;
    let display = input.display_name.trim();
    if !(1..=100).contains(&display.chars().count()) {
        return Err(INVALID);
    }
    password(&input.password)?;
    {
        let code = app.setup.lock().map_err(|_| INTERNAL)?;
        if !same(code.as_deref().ok_or(CONFLICT)?, input.token.trim()) {
            return Err(DENIED);
        }
    }
    let pwd = input.password;
    let phc = work(app, move || hash(&pwd)).await?;
    let mut tx = write_tx(app).await?;
    if sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM users)")
        .fetch_one(&mut *tx)
        .await?
    {
        return Err(CONFLICT);
    }
    let date = now()?;
    let id=sqlx::query("INSERT INTO users(login_key,username,display_name,password_hash,created_at,updated_at) VALUES(?,?,?,?,?,?)")
        .bind(login).bind(input.username.trim()).bind(display).bind(phc).bind(&date).bind(&date).execute(&mut *tx).await?.last_insert_rowid();
    let count = sqlx::query(
        "INSERT INTO user_roles(user_id,role_id) SELECT ?,id FROM roles WHERE code='ADMIN'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if count != 1 {
        return Err(INTERNAL);
    }
    audit(&mut tx, Some(id), "setup", Some(id), true).await?;
    tx.commit().await?;
    *app.setup.lock().map_err(|_| INTERNAL)? = None;
    Ok(data(json!({"initialized":true})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    username: String,
    password: String,
}
const BAD_LOGIN: ApiError = ApiError(
    StatusCode::UNAUTHORIZED,
    "INVALID_CREDENTIALS",
    "账号或密码错误",
);
pub async fn login(
    app: &App,
    h: &HeaderMap,
    input: Credentials,
    ip: std::net::IpAddr,
) -> Result<Response> {
    app.throttle(format!("ip:{ip}"), 40)?;
    let login = input.username.trim().to_ascii_lowercase();
    app.throttle(format!("account:{}", digest(&login)), 8)?;
    let row: Option<(i64, String, i64)> =
        sqlx::query_as("SELECT id,password_hash,auth_version FROM users WHERE login_key=?")
            .bind(login)
            .fetch_optional(&app.db)
            .await?;
    let phc = row
        .as_ref()
        .map_or_else(|| app.dummy.clone(), |r| r.1.clone());
    let valid = work(app, move || verify(&input.password, &phc)).await?;
    let mut tx = write_tx(app).await?;
    let Some((id, _, version)) = row.filter(|_| valid) else {
        audit(&mut tx, None, "login", None, false).await?;
        tx.commit().await?;
        return Err(BAD_LOGIN);
    };
    let updated = sqlx::query(
        "UPDATE users SET last_login_at=? WHERE id=? AND auth_version=? AND is_active=1",
    )
    .bind(now()?)
    .bind(id)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() != 1 {
        audit(&mut tx, None, "login", Some(id), false).await?;
        tx.commit().await?;
        return Err(BAD_LOGIN);
    }
    let raw = issue(app, &mut tx, id, h).await?;
    audit(&mut tx, Some(id), "login", Some(id), true).await?;
    tx.commit().await?;
    session_response(&raw)
}

pub async fn logout(app: &App, h: &HeaderMap) -> Result<Response> {
    let mut tx = write_tx(app).await?;
    let a = authorize(app, &mut tx, h, true).await?;
    sqlx::query("DELETE FROM sessions WHERE id_hash=?")
        .bind(a.sid)
        .execute(&mut *tx)
        .await?;
    audit(&mut tx, Some(a.id), "logout", Some(a.id), true).await?;
    tx.commit().await?;
    session_response("")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    current_password: String,
    new_password: String,
}
pub async fn change(app: &App, h: &HeaderMap, input: Change) -> Result<Response> {
    let mut tx = write_tx(app).await?;
    let a = authorize(app, &mut tx, h, true).await?;
    let old: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id=?")
        .bind(a.id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    app.throttle(format!("change:{}", a.id), 8)?;
    password(&input.new_password)?;
    if input.current_password == input.new_password {
        return Err(INVALID);
    }
    let new = work(app, move || {
        if !verify(&input.current_password, &old)? {
            return Err(ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "WRONG_PASSWORD",
                "当前密码错误",
            ));
        }
        hash(&input.new_password)
    })
    .await?;
    let mut tx = write_tx(app).await?;
    let a = authorize(app, &mut tx, h, true).await?;
    sqlx::query("UPDATE users SET password_hash=?,must_change_password=0,auth_version=auth_version+1,updated_at=? WHERE id=?")
     .bind(new).bind(now()?).bind(a.id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM sessions WHERE user_id=?")
        .bind(a.id)
        .execute(&mut *tx)
        .await?;
    let raw = issue(app, &mut tx, a.id, h).await?;
    audit(&mut tx, Some(a.id), "password.change", Some(a.id), true).await?;
    tx.commit().await?;
    session_response(&raw)
}
