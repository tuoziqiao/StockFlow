use crate::{app, auth, config, database, state};
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{Request, StatusCode},
    response::Response,
};
use serde_json::{Value, json};
use std::{
    fs,
    net::SocketAddr,
    sync::{Arc, Mutex},
};
use tower::ServiceExt;

const HOST: &str = "127.0.0.1:8080";
const ORIGIN: &str = "http://127.0.0.1:8080";

fn request(method: &str, path: &str, payload: Value, cookie: &str, csrf: &str) -> Request<Body> {
    Request::builder()
        .uri(format!("/api/v1/{path}"))
        .method(method)
        .extension(ConnectInfo("127.0.0.1:9000".parse::<SocketAddr>().unwrap()))
        .header("host", HOST)
        .header("origin", ORIGIN)
        .header("cookie", cookie)
        .header("content-type", "application/json")
        .header("x-csrf-token", csrf)
        .body(Body::from(payload.to_string()))
        .unwrap()
}
async fn send(router: &Router, req: Request<Body>) -> Response {
    router.clone().oneshot(req).await.unwrap()
}
fn cookie(res: &Response) -> String {
    res.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}
async fn data(res: Response) -> Value {
    let bytes = to_bytes(res.into_body(), 65536).await.unwrap();
    serde_json::from_slice::<Value>(&bytes).unwrap()["data"].clone()
}

#[tokio::test]
async fn migrations_preserve_previous_schema_and_reject_newer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("data")).unwrap();
    let db = database::open(&root.join("data/stockflow.db"))
        .await
        .unwrap();
    sqlx::migrate!().run_to(1, &db).await.unwrap();
    sqlx::query("INSERT INTO app_meta VALUES('marker','keep')")
        .execute(&db)
        .await
        .unwrap();
    db.close().await;
    for _ in 0..2 {
        let pool = database::prepare(root).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT value FROM app_meta WHERE key='marker'")
                .fetch_one(&pool)
                .await
                .unwrap(),
            "keep"
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        let counts: Vec<i64> = sqlx::query_scalar(
            "SELECT COUNT(*) FROM role_permissions GROUP BY role_id ORDER BY COUNT(*)",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(counts, [3, 8, 18]);
        pool.close().await;
    }
    let files: Vec<_> = fs::read_dir(root.join("backups"))
        .unwrap()
        .flatten()
        .map(|f| f.path())
        .filter(|f| f.extension().is_some_and(|s| s == "db"))
        .collect();
    assert_eq!(files.len(), 1);
    let restored = root.join("restored.db");
    fs::copy(&files[0], &restored).unwrap();
    let snapshot = database::open(&restored).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT value FROM app_meta WHERE key='marker'")
            .fetch_one(&snapshot)
            .await
            .unwrap(),
        "keep"
    );
    snapshot.close().await;
    let db = database::prepare(root).await.unwrap();
    sqlx::query("UPDATE _sqlx_migrations SET version=999 WHERE version=2")
        .execute(&db)
        .await
        .unwrap();
    db.close().await;
    assert!(database::prepare(root).await.is_err());
}

#[tokio::test]
async fn local_setup_cookie_csrf_rbac_and_revocation() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("data")).unwrap();
    let pool = database::prepare(dir.path()).await.unwrap();
    let secret = auth::random().unwrap();
    let app = app::router(Arc::new(state::State {
        db: pool.clone(),
        host: HOST.into(),
        brand: Default::default(),
        session: config::load(dir.path()).unwrap().session,
        setup: Arc::new(Mutex::new(Some(secret.clone()))),
        dummy: auth::hash(&auth::random().unwrap()).unwrap(),
        workers: Arc::new(tokio::sync::Semaphore::new(2)),
        dev: false,
        limits: Mutex::default(),
    }));
    let anon = send(&app, request("GET", "auth/csrf", Value::Null, "", "")).await;
    let pre = cookie(&anon);
    let csrf = data(anon).await["csrf_token"].as_str().unwrap().to_owned();
    let pwd = auth::random().unwrap();
    let setup = || {
        request(
            "POST",
            "setup",
            json!({"username":"Owner","display_name":"管理员","password":pwd,"token":secret}),
            &pre,
            &csrf,
        )
    };
    let mut remote = setup();
    remote
        .extensions_mut()
        .insert(ConnectInfo("192.0.2.1:8080".parse::<SocketAddr>().unwrap()));
    remote
        .headers_mut()
        .insert("x-forwarded-for", "127.0.0.1".parse().unwrap());
    assert_eq!(send(&app, remote).await.status(), 403);
    let mut invalid = setup();
    invalid.headers_mut().remove("origin");
    assert_eq!(send(&app, invalid).await.status(), 403);
    let mut foreign = setup();
    foreign
        .headers_mut()
        .insert("host", "example.invalid".parse().unwrap());
    assert_eq!(send(&app, foreign).await.status(), 403);
    assert_eq!(
        send(&app, request("GET", "users", Value::Null, "", ""))
            .await
            .status(),
        401
    );
    let (left, right) = tokio::join!(send(&app, setup()), send(&app, setup()));
    let mut codes = [left.status(), right.status()];
    codes.sort();
    assert_eq!(codes, [StatusCode::OK, StatusCode::CONFLICT]);
    assert_eq!(send(&app, setup()).await.status(), 409);
    let login = || {
        request(
            "POST",
            "auth/login",
            json!({"username":"owner","password":pwd}),
            &pre,
            &csrf,
        )
    };
    let res = send(&app, login()).await;
    assert_eq!(res.status(), 200);
    let sid = cookie(&res);
    let me = || request("GET", "auth/me", Value::Null, &sid, "");
    let identity = data(send(&app, me()).await).await;
    let token = identity["csrf_token"].as_str().unwrap();
    assert_eq!(identity["permissions"].as_array().unwrap().len(), 18);
    assert_eq!(
        send(&app, request("POST", "auth/logout", json!({}), &sid, "bad"))
            .await
            .status(),
        403
    );
    assert_eq!(
        send(
            &app,
            request("PATCH", "users/1", json!({"is_active":false}), &sid, token)
        )
        .await
        .status(),
        409
    );
    assert_eq!(
        send(
            &app,
            request("PUT", "users/1/roles", json!({"role_ids":[3]}), &sid, token)
        )
        .await
        .status(),
        409
    );
    let viewer_pwd = auth::random().unwrap();
    let user = send(
        &app,
        request(
            "POST",
            "users",
            json!({"username":"guest","display_name":"只读","password":viewer_pwd,"role_ids":[3]}),
            &sid,
            token,
        ),
    )
    .await;
    assert_eq!(user.status(), 200);
    let viewer = send(
        &app,
        request(
            "POST",
            "auth/login",
            json!({"username":"guest","password":viewer_pwd}),
            &pre,
            &csrf,
        ),
    )
    .await;
    let guest = cookie(&viewer);
    let info = data(send(&app, request("GET", "auth/me", Value::Null, &guest, "")).await).await;
    assert_eq!(info["must_change_password"], true);
    let changed = send(
        &app,
        request(
            "POST",
            "auth/password",
            json!({"current_password":viewer_pwd,"new_password":auth::random().unwrap()}),
            &guest,
            info["csrf_token"].as_str().unwrap(),
        ),
    )
    .await;
    let fresh = cookie(&changed);
    assert_ne!(guest, fresh);
    assert_eq!(
        send(&app, request("GET", "auth/me", Value::Null, &guest, ""))
            .await
            .status(),
        401
    );
    assert_eq!(
        send(&app, request("GET", "users", Value::Null, &fresh, ""))
            .await
            .status(),
        403
    );
    assert_eq!(
        send(
            &app,
            request("PUT", "users/2/roles", json!({"role_ids":[2]}), &sid, token)
        )
        .await
        .status(),
        200
    );
    assert_eq!(
        send(&app, request("GET", "auth/me", Value::Null, &fresh, ""))
            .await
            .status(),
        401
    );
    sqlx::query("UPDATE sessions SET expires_at='2000-01-01T00:00:00Z'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(send(&app, me()).await.status(), 401);
    pool.close().await;
}
mod p2;
