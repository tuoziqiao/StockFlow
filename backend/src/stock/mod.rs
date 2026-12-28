mod catalog;
mod corrections;
mod counterparties;
mod lists;
mod movements;
mod overview;
mod templates;
use crate::{
    auth::{self, Actor, Tx},
    error::*,
    routes::{Input, body},
    state::App,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, patch, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAX: i64 = 9_007_199_254_740_991;
const LOCKED: ApiError = ApiError(
    StatusCode::CONFLICT,
    "IDENTITY_LOCKED",
    "已有流水，不能修改身份或库存初值",
);
const DISABLED: ApiError = ApiError(StatusCode::CONFLICT, "DISABLED", "请先启用产品和规格");
const NONZERO: ApiError = ApiError(
    StatusCode::CONFLICT,
    "NONZERO_STOCK",
    "库存非零，不允许停用",
);
fn clean(value: &str, min: usize, max: usize) -> Result<&str> {
    let s = value.trim();
    if s.contains('\0') || !(min..=max).contains(&s.chars().count()) {
        return Err(INVALID);
    }
    Ok(s)
}
async fn begin(
    app: &App,
    h: &HeaderMap,
    permission: &str,
    write: bool,
) -> Result<(Tx<'static>, Actor)> {
    let mut tx = auth::write_tx(app).await?;
    let a = auth::authorize(app, &mut tx, h, write).await?;
    a.require(permission)?;
    Ok((tx, a))
}
async fn reconcile(tx: &mut Tx<'_>, id: i64) -> Result<()> {
    if sqlx::query("SELECT id FROM balance_errors WHERE id=?")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .is_some()
    {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "BALANCE_MISMATCH",
            "库存对账异常，请联系管理员备份并排查",
        ));
    }
    Ok(())
}
pub(crate) async fn audit(
    tx: &mut Tx<'_>,
    a: &Actor,
    action: &str,
    entity: &str,
    id: i64,
    summary: Value,
) -> Result<()> {
    sqlx::query("INSERT INTO operation_logs(actor_id,actor_name_snapshot,action,entity_type,entity_id,result,summary_json,request_id,created_at)
     VALUES(?,?,?,?,?,'SUCCESS',?,?,?)").bind(a.id).bind(&a.name).bind(action).bind(entity).bind(id.to_string()).bind(summary.to_string()).bind(request_id()).bind(auth::now()?).execute(&mut **tx).await?;
    Ok(())
}
pub fn router() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/spec-templates",
            get(templates::list).post(templates::create),
        )
        .route("/api/v1/spec-templates/{id}", patch(templates::edit))
        .route(
            "/api/v1/counterparties",
            get(counterparties::list).post(counterparties::create),
        )
        .route("/api/v1/counterparties/{id}", patch(counterparties::edit))
        .route("/api/v1/dashboard", get(overview::dashboard))
        .route(
            "/api/v1/transactions/{id}/reverse",
            post(movements::reverse),
        )
        .route("/api/v1/transactions/options", get(overview::options))
        .route(
            "/api/v1/transactions/specifications",
            get(lists::transaction_specifications),
        )
        .route(
            "/api/v1/products",
            get(lists::products).post(catalog::create),
        )
        .route("/api/v1/products/{id}", patch(catalog::edit))
        .route(
            "/api/v1/products/{id}/skus",
            get(lists::skus).post(catalog::add).patch(catalog::batch),
        )
        .route(
            "/api/v1/products/{id}/opening",
            get(catalog::opening_skus).put(catalog::opening_batch),
        )
        .route("/api/v1/skus/{id}", patch(catalog::modify))
        .route("/api/v1/skus/{id}/opening", put(catalog::opening))
        .route("/api/v1/inventory", get(lists::inventory))
        .route("/api/v1/inventory/{id}", get(lists::balance))
        .route(
            "/api/v1/transactions",
            get(lists::transactions).post(movements::record),
        )
        .route("/api/v1/transactions/{id}", get(lists::detail))
        .route(
            "/api/v1/transactions/{id}/counterparty",
            patch(corrections::correct),
        )
}
