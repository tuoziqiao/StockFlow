use axum::{
    Router,
    body::Body,
    http::{Request, header},
    routing::get,
};
use tower::ServiceExt;
use tower_sessions::{MemoryStore, Session, SessionManagerLayer};

#[tokio::test]
async fn cookie_roundtrip() {
    async fn visit(session: Session) -> String {
        let n = session.get::<i32>("count").await.unwrap().unwrap_or(0) + 1;
        session.insert("count", n).await.unwrap();
        n.to_string()
    }
    let app = Router::new()
        .route("/", get(visit))
        .layer(SessionManagerLayer::new(MemoryStore::default()).with_secure(false));
    let first = app
        .clone()
        .oneshot(Request::new(Body::empty()))
        .await
        .unwrap();
    let cookie = first.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
    let req = Request::builder()
        .header(header::COOKIE, cookie.split(';').next().unwrap())
        .body(Body::empty())
        .unwrap();
    let second = app.oneshot(req).await.unwrap();
    assert_eq!(
        axum::body::to_bytes(second.into_body(), 8).await.unwrap(),
        "2"
    );
}
