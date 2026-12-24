use crate::{
    auth::{self, Actor, Tx},
    error::*,
    state::App,
};
use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde::Deserialize;
use serde_json::{Value, json};

async fn manager(app: &App, h: &HeaderMap, write: bool) -> Result<(Tx<'static>, Actor)> {
    let mut tx = auth::write_tx(app).await?;
    let actor = auth::authorize(app, &mut tx, h, write).await?;
    actor.require("user.manage")?;
    Ok((tx, actor))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    page: Option<u32>,
    page_size: Option<u32>,
}
impl Page {
    fn bounds(self) -> Result<(i64, i64, i64)> {
        let page = i64::from(self.page.unwrap_or(1));
        let size = i64::from(self.page_size.unwrap_or(20));
        if page < 1 || !(1..=100).contains(&size) {
            return Err(INVALID);
        }
        Ok((page, size, (page - 1) * size))
    }
}
pub async fn roles(app: &App, h: &HeaderMap, query: Page) -> Result<Response> {
    let mut tx = auth::write_tx(app).await?;
    let actor = auth::authorize(app, &mut tx, h, false).await?;
    if actor.require("role.manage").is_err() {
        actor.require("user.manage")?
    }
    let (page, size, offset) = query.bounds()?;
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM roles")
        .fetch_one(&mut *tx)
        .await?;
    let roles: Vec<(i64, String, String,bool,String)> =
        sqlx::query_as("SELECT id,code,name,is_builtin,(SELECT json_group_array(permission_code) FROM role_permissions WHERE role_id=roles.id) FROM roles ORDER BY id LIMIT ? OFFSET ?")
            .bind(size)
            .bind(offset)
            .fetch_all(&mut *tx)
            .await?;
    tx.commit().await?;
    let items: Vec<_> = roles
        .into_iter()
        .map(|(id, code, name,builtin,permissions)| json!({"id":id,"code":code,"name":name,"is_builtin":builtin,"permissions":serde_json::from_str::<Value>(&permissions).unwrap_or(Value::Null)}))
        .collect();
    Ok(data(
        json!({"items":items,"total":total,"page":page,"page_size":size}),
    ))
}

pub async fn users(app: &App, h: &HeaderMap, query: Page) -> Result<Response> {
    let (mut tx, _) = manager(app, h, false).await?;
    let (page, size, offset) = query.bounds()?;
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&mut *tx)
        .await?;
    let rows: Vec<(i64, String, String, bool,Option<String>,String)> = sqlx::query_as(
        "SELECT id,username,display_name,is_active,last_login_at,(SELECT json_group_array(role_id) FROM user_roles WHERE user_id=users.id) FROM users ORDER BY id LIMIT ? OFFSET ?",
    )
    .bind(size)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let items:Vec<Value>=rows.into_iter().map(|(id,username,display_name,is_active,last,ids)|json!({"last_login_at":last,"role_ids":serde_json::from_str::<Value>(&ids).unwrap_or(Value::Null),"id":id,"username":username,"display_name":display_name,"is_active":is_active})).collect();
    Ok(data(
        json!({"items":items,"total":total,"page":page,"page_size":size}),
    ))
}

async fn allowed(tx: &mut Tx<'_>, actor: &Actor, role: i64) -> Result<()> {
    let code: String = sqlx::query_scalar("SELECT code FROM roles WHERE id=?")
        .bind(role)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(INVALID)?;
    if actor.admin {
        return Ok(());
    }
    if code == "ADMIN" {
        return Err(DENIED);
    }
    let permissions: Vec<String> =
        sqlx::query_scalar("SELECT permission_code FROM role_permissions WHERE role_id=?")
            .bind(role)
            .fetch_all(&mut **tx)
            .await?;
    for p in permissions {
        actor.require(&p)?
    }
    Ok(())
}

async fn target(tx: &mut Tx<'_>, actor: &Actor, id: i64) -> Result<()> {
    if id == actor.id && !actor.admin {
        return Err(DENIED);
    }
    if !sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM users WHERE id=?)")
        .bind(id)
        .fetch_one(&mut **tx)
        .await?
    {
        return Err(MISSING);
    }
    let roles: Vec<i64> = sqlx::query_scalar("SELECT role_id FROM user_roles WHERE user_id=?")
        .bind(id)
        .fetch_all(&mut **tx)
        .await?;
    for role in roles {
        allowed(tx, actor, role).await?
    }
    Ok(())
}

async fn assign(tx: &mut Tx<'_>, actor: &Actor, id: i64, roles: Vec<i64>) -> Result<()> {
    sqlx::query("DELETE FROM user_roles WHERE user_id=?")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    for role in roles {
        allowed(tx, actor, role).await?;
        sqlx::query("INSERT INTO user_roles(user_id,role_id) VALUES(?,?)")
            .bind(id)
            .bind(role)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewUser {
    username: String,
    display_name: String,
    password: String,
    role_ids: Vec<i64>,
}
pub async fn create(app: &App, h: &HeaderMap, input: NewUser) -> Result<Response> {
    let (tx, _) = manager(app, h, true).await?;
    tx.commit().await?;
    let key = auth::key(&input.username)?;
    let name = input.display_name.trim();
    if !(1..=100).contains(&name.chars().count()) {
        return Err(INVALID);
    }
    auth::password(&input.password)?;
    let pwd = input.password;
    let phc = auth::work(app, move || auth::hash(&pwd)).await?;
    let (mut tx, actor) = manager(app, h, true).await?;
    let date = auth::now()?;
    let id=sqlx::query("INSERT INTO users(login_key,username,display_name,password_hash,must_change_password,created_at,updated_at) VALUES(?,?,?,?,1,?,?)")
       .bind(key).bind(input.username.trim()).bind(name).bind(phc).bind(&date).bind(&date).execute(&mut *tx).await?.last_insert_rowid();
    assign(&mut tx, &actor, id, input.role_ids).await?;
    auth::audit(&mut tx, Some(actor.id), "user.create", Some(id), true).await?;
    tx.commit().await?;
    Ok(data(json!({"id":id})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Active {
    pub is_active: Option<bool>,
    pub display_name: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roles {
    pub role_ids: Vec<i64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reset {
    pub password: String,
}
pub enum Mutation {
    Profile(Active),
    Roles(Vec<i64>),
    Reset(String),
    Revoke,
}

/// 先持写锁，再检查权限、修改、验证剩余管理员并撤销会话。任何错误回滚全部变更。
pub async fn update(app: &App, h: &HeaderMap, id: i64, op: Mutation) -> Result<Response> {
    let op = if let Mutation::Reset(pwd) = op {
        let (mut tx, a) = manager(app, h, true).await?;
        target(&mut tx, &a, id).await?;
        if a.id == id {
            return Err(DENIED);
        }
        tx.commit().await?;
        auth::password(&pwd)?;
        Mutation::Reset(auth::work(app, move || auth::hash(&pwd)).await?)
    } else {
        op
    };
    let (mut tx, actor) = manager(app, h, true).await?;
    target(&mut tx, &actor, id).await?;
    let action = match op {
        Mutation::Profile(profile) => {
            if profile.is_active.is_none() && profile.display_name.is_none() {
                return Err(INVALID);
            }
            let name = profile.display_name.as_deref().map(str::trim);
            if name.is_some_and(|s| !(1..=100).contains(&s.chars().count()) || s.contains('\0')) {
                return Err(INVALID);
            }
            sqlx::query("UPDATE users SET is_active=coalesce(?,is_active),display_name=coalesce(?,display_name) WHERE id=?")
                .bind(profile.is_active).bind(name)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            "user.profile"
        }
        Mutation::Roles(ids) => {
            assign(&mut tx, &actor, id, ids).await?;
            "user.roles"
        }
        Mutation::Reset(phc) => {
            sqlx::query("UPDATE users SET password_hash=?,must_change_password=1 WHERE id=?")
                .bind(phc)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            "user.reset"
        }
        Mutation::Revoke => "user.revoke",
    };
    let remains:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users u JOIN user_roles ur ON ur.user_id=u.id JOIN roles r ON r.id=ur.role_id WHERE r.code='ADMIN' AND u.is_active=1)").fetch_one(&mut *tx).await?;
    if !remains {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "LAST_ADMIN",
            "必须保留至少一名启用的管理员",
        ));
    }
    sqlx::query("UPDATE users SET auth_version=auth_version+1,updated_at=? WHERE id=?")
        .bind(auth::now()?)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id=?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    auth::audit(&mut tx, Some(actor.id), action, Some(id), true).await?;
    tx.commit().await?;
    Ok(data(json!({"ok":true})))
}
