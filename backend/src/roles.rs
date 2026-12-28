use crate::{
    auth,
    error::*,
    routes::{Input, body},
    state::App,
};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    name: String,
    permissions: Vec<String>,
}

pub async fn permissions(State(app): State<App>, h: HeaderMap) -> Result<Response> {
    let mut tx = auth::write_tx(&app).await?;
    auth::authorize(&app, &mut tx, &h, false)
        .await?
        .require("role.manage")?;
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT code,name FROM permissions ORDER BY code")
            .fetch_all(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(data(json!(rows)))
}
pub async fn create(State(app): State<App>, h: HeaderMap, input: Input<Role>) -> Result<Response> {
    save(&app, &h, None, Some(body(input)?)).await
}
pub async fn edit(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<Role>,
) -> Result<Response> {
    save(&app, &h, Some(id), Some(body(input)?)).await
}
pub async fn remove(State(app): State<App>, h: HeaderMap, Path(id): Path<i64>) -> Result<Response> {
    save(&app, &h, Some(id), None).await
}

// 预置角色只允许修改权限。权限变更触发 0003 中的会话撤销，与审计共用事务。
async fn save(
    app: &App,
    h: &HeaderMap,
    target: Option<i64>,
    input: Option<Role>,
) -> Result<Response> {
    let mut tx = auth::write_tx(app).await?;
    let a = auth::authorize(app, &mut tx, h, true).await?;
    a.require("role.manage")?;
    if !a.admin {
        return Err(DENIED);
    }
    let mut builtin = false;
    let mut admin_role = false;
    if let Some(id) = target {
        let (code, name, preset): (String, String, bool) =
            sqlx::query_as("SELECT code,name,is_builtin FROM roles WHERE id=?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(MISSING)?;
        builtin = preset;
        admin_role = code == "ADMIN";
        if builtin && input.as_ref().is_none_or(|role| role.name != name) {
            return Err(DENIED);
        }
    }
    let now = auth::now()?;
    let (id, action, summary) = if let Some(role) = input {
        let name = role.name.trim();
        if !(1..=100).contains(&name.chars().count()) || name.contains('\0') {
            return Err(INVALID);
        }
        let id = if let Some(id) = target {
            if admin_role && !role.permissions.iter().any(|p| p == "role.manage") {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "ADMIN_ROLE_MANAGE_REQUIRED",
                    "管理员必须保留管理角色权限",
                ));
            }
            if !builtin {
                sqlx::query("UPDATE roles SET name=?,updated_at=? WHERE id=?")
                    .bind(name)
                    .bind(&now)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
            id
        } else {
            sqlx::query("INSERT INTO roles(code,name,created_at,updated_at) VALUES(?,?,?,?)")
                .bind(auth::random()?)
                .bind(name)
                .bind(&now)
                .bind(&now)
                .execute(&mut *tx)
                .await?
                .last_insert_rowid()
        };
        let existing: Vec<String> =
            sqlx::query_scalar("SELECT permission_code FROM role_permissions WHERE role_id=?")
                .bind(id)
                .fetch_all(&mut *tx)
                .await?;
        for p in &existing {
            if !role.permissions.contains(p) {
                sqlx::query("DELETE FROM role_permissions WHERE role_id=? AND permission_code=?")
                    .bind(id)
                    .bind(p)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        for p in &role.permissions {
            if !existing.contains(p) {
                // 管理员可恢复本角色已撤销的权限，其他角色仍受授予范围限制。
                if admin_role {
                    if sqlx::query("SELECT 1 FROM permissions WHERE code=?")
                        .bind(p)
                        .fetch_optional(&mut *tx)
                        .await?
                        .is_none()
                    {
                        return Err(INVALID);
                    }
                } else {
                    a.require(p)?;
                }
                sqlx::query("INSERT INTO role_permissions VALUES(?,?)")
                    .bind(id)
                    .bind(p)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        (
            id,
            if target.is_some() {
                "role.edit"
            } else {
                "role.create"
            },
            json!({"name":name,"permissions":role.permissions}),
        )
    } else {
        let id = target.ok_or(INVALID)?;
        if sqlx::query("SELECT 1 FROM user_roles WHERE role_id=?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .is_some()
        {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "ROLE_ASSIGNED",
                "请先解除该角色与账号的关联",
            ));
        }
        sqlx::query("DELETE FROM role_permissions WHERE role_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM roles WHERE id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        (id, "role.delete", json!({}))
    };
    crate::stock::audit(&mut tx, &a, action, "role", id, summary).await?;
    tx.commit().await?;
    Ok(data(json!({"id":id})))
}
