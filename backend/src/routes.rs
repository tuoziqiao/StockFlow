use crate::{
    access::{self, Mutation},
    auth,
    error::*,
    state::App,
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Query, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, patch, post, put},
};
use serde_json::json;
use std::net::SocketAddr;

pub(crate) type Input<T> = std::result::Result<Json<T>, JsonRejection>;
pub(crate) fn body<T>(input: Input<T>) -> Result<T> {
    input.map(|Json(v)| v).map_err(|err| match err.status() {
        StatusCode::PAYLOAD_TOO_LARGE => {
            ApiError(StatusCode::PAYLOAD_TOO_LARGE, "TOO_LARGE", "请求过大")
        }
        StatusCode::UNPROCESSABLE_ENTITY => INVALID,
        _ => ApiError(StatusCode::BAD_REQUEST, "BAD_REQUEST", "请求格式错误"),
    })
}
pub fn router() -> Router<App> {
    Router::new()
        .merge(crate::stock::router())
        .route("/api/v1/setup/status", get(status))
        .route("/api/v1/setup", post(setup))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/csrf", get(csrf))
        .route("/api/v1/auth/password", post(password))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/users", get(users).post(create))
        .route("/api/v1/users/{id}", patch(active))
        .route("/api/v1/users/{id}/roles", put(roles_for_user))
        .route("/api/v1/users/{id}/revoke-sessions", post(revoke))
        .route("/api/v1/users/{id}/reset-password", post(reset))
        .route("/api/v1/permissions", get(crate::roles::permissions))
        .route(
            "/api/v1/roles/{id}",
            patch(crate::roles::edit).delete(crate::roles::remove),
        )
        .route("/api/v1/roles", get(roles).post(crate::roles::create))
        .route("/api/v1/settings", get(settings))
}
async fn settings(
    State(app): State<App>,
    h: HeaderMap,
    lan: Option<axum::Extension<crate::middleware::LanEnabled>>,
) -> Result<Response> {
    let mut tx = auth::write_tx(&app).await?;
    let actor = auth::authorize(&app, &mut tx, &h, false).await?;
    actor.require("settings.read")?;
    tx.commit().await?;
    Ok(data(
        json!({"lan_enabled":lan.is_some(),"timezone":"Asia/Shanghai"}),
    ))
}
async fn status(State(app): State<App>) -> Result<Response> {
    Ok(data(
        json!({"initialized":auth::initialized(&app.db).await?, "brand":app.brand.read().map_err(|_| crate::error::INTERNAL)?.clone()}),
    ))
}
async fn setup(
    State(app): State<App>,
    h: HeaderMap,
    input: Input<auth::Setup>,
) -> Result<Response> {
    auth::preflight(&h)?;
    auth::setup(&app, body(input)?).await
}
async fn login(
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    input: Input<auth::Credentials>,
) -> Result<Response> {
    auth::preflight(&h)?;
    auth::login(&app, &h, body(input)?, peer.ip()).await
}
async fn me(State(app): State<App>, h: HeaderMap) -> Result<Response> {
    auth::me(&app, &h, false).await
}
async fn csrf(State(app): State<App>, h: HeaderMap) -> Result<Response> {
    auth::csrf_token(&app, &h).await
}
async fn password(
    State(app): State<App>,
    h: HeaderMap,
    input: Input<auth::Change>,
) -> Result<Response> {
    auth::change(&app, &h, body(input)?).await
}
async fn logout(State(app): State<App>, h: HeaderMap) -> Result<Response> {
    auth::logout(&app, &h).await
}
async fn users(
    State(app): State<App>,
    h: HeaderMap,
    Query(query): Query<access::Page>,
) -> Result<Response> {
    access::users(&app, &h, query).await
}
async fn roles(
    State(app): State<App>,
    h: HeaderMap,
    Query(query): Query<access::Page>,
) -> Result<Response> {
    access::roles(&app, &h, query).await
}
async fn create(
    State(app): State<App>,
    h: HeaderMap,
    input: Input<access::NewUser>,
) -> Result<Response> {
    access::create(&app, &h, body(input)?).await
}
async fn active(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<access::Active>,
) -> Result<Response> {
    access::update(&app, &h, id, Mutation::Profile(body(input)?)).await
}
async fn roles_for_user(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<access::Roles>,
) -> Result<Response> {
    access::update(&app, &h, id, Mutation::Roles(body(input)?.role_ids)).await
}
async fn reset(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<access::Reset>,
) -> Result<Response> {
    access::update(&app, &h, id, Mutation::Reset(body(input)?.password)).await
}
async fn revoke(State(app): State<App>, h: HeaderMap, Path(id): Path<i64>) -> Result<Response> {
    access::update(&app, &h, id, Mutation::Revoke).await
}
