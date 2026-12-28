use crate::{
    error::{BUSY, MISSING},
    state::App,
};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use rust_embed::RustEmbed;
use serde_json::json;

use tower_http::set_header::SetResponseHeaderLayer;

#[derive(RustEmbed)]
#[folder = "../frontend/dist/"]
struct Assets;

async fn health(State(app): State<App>) -> Response {
    if sqlx::query("SELECT count(*) FROM sqlite_schema")
        .fetch_one(&app.db)
        .await
        .is_ok()
    {
        Json(json!({"status":"ok"})).into_response()
    } else {
        BUSY.into_response()
    }
}
async fn fallback(method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return MISSING.into_response();
    }
    if !matches!(method, Method::GET | Method::HEAD) {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let (name, mime, cache) = match path {
        "/" | "/dashboard" | "/transactions" | "/products" | "/specifications" | "/inventory"
        | "/counterparties" | "/login" | "/setup" | "/account" | "/settings" | "/users"
        | "/roles" | "/403" | "/index.html" => {
            ("index.html", "text/html; charset=utf-8", "no-cache")
        }
        "/jht-logo.png" => ("jht-logo.png", "image/png", "no-cache"),
        "/jht-icon.png" => ("jht-icon.png", "image/png", "no-cache"),
        _ => {
            let Some(file) = path.strip_prefix("/assets/") else {
                return StatusCode::NOT_FOUND.into_response();
            };
            if !file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                || file.contains("..")
            {
                return StatusCode::NOT_FOUND.into_response();
            }
            let mime = if file.ends_with(".js") {
                "text/javascript"
            } else if file.ends_with(".css") {
                "text/css"
            } else {
                return StatusCode::NOT_FOUND.into_response();
            };
            (&path[1..], mime, "public,max-age=31536000,immutable")
        }
    };
    let Some(asset) = Assets::get(name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let body = if method == Method::HEAD {
        Vec::new()
    } else {
        asset.data.into_owned()
    };
    (
        [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)],
        body,
    )
        .into_response()
}

pub fn router(app: App) -> Router {
    crate::routes::router()
        .route("/api/v1/health", get(health))
        .fallback(fallback)
        .layer(axum::extract::DefaultBodyLimit::max(16384))
        .layer(axum::middleware::from_fn_with_state(app.clone(),crate::middleware::guard))
        .with_state(app)
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                // React Aria 3.54 usePress 注入的固定 touch-action 规则。
                "default-src 'self'; style-src 'self' 'sha256-38RhXrc7EdReTKsOm23ZPOCUgniTUUcjky8QOOrQx6o='; object-src 'none'; frame-ancestors 'none'; base-uri 'none'",
            ),
        ))
}
