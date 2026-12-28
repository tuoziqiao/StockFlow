use super::*;
struct Fixture {
    app: Router,
    db: sqlx::SqlitePool,
    sid: String,
    csrf: String,
    _dir: tempfile::TempDir,
}
impl Fixture {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("data")).unwrap();
        let db = database::prepare(dir.path()).await.unwrap();
        let state = Arc::new(state::State {
            db: db.clone(),
            host: HOST.into(),
            brand: Default::default(),
            session: config::load(dir.path()).unwrap().session,
            setup: Arc::new(Mutex::new(None)),
            dummy: String::new(),
            workers: Arc::new(tokio::sync::Semaphore::new(2)),
            dev: false,
            limits: Mutex::default(),
        });
        let mut tx = auth::write_tx(&state).await.unwrap();
        sqlx::query("INSERT INTO users(login_key,username,display_name,password_hash,created_at,updated_at) VALUES('tester','tester','测试','disabled',?,?)")
            .bind(auth::now().unwrap()).bind(auth::now().unwrap()).execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO user_roles SELECT 1,id FROM roles WHERE code='ADMIN'")
            .execute(&mut *tx)
            .await
            .unwrap();
        let raw = auth::issue(&state, &mut tx, 1, &axum::http::HeaderMap::new())
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let sid = format!("sf_session={raw}");
        let app = app::router(state);
        let info = data(send(&app, request("GET", "auth/me", Value::Null, &sid, "")).await).await;
        let csrf = info["csrf_token"].as_str().unwrap().to_owned();
        Self {
            app,
            db,
            sid,
            csrf,
            _dir: dir,
        }
    }
    async fn call(&self, method: &str, path: &str, payload: Value) -> Response {
        send(
            &self.app,
            request(method, path, payload, &self.sid, &self.csrf),
        )
        .await
    }
    async fn create(&self, path: &str, payload: Value) -> i64 {
        let res = self.call("POST", path, payload).await;
        assert_eq!(res.status(), 201);
        data(res).await["id"].as_i64().unwrap()
    }
    async fn movement(&self, key: u64, qty: i64) -> Response {
        let mut req = request(
            "POST",
            "transactions",
            json!({"sku_id":1,"type":"OUT","business_date":"2020-02-29","quantity":qty,"handler_name":"测试"}),
            &self.sid,
            &self.csrf,
        );
        req.headers_mut().insert(
            "idempotency-key",
            format!("00000000-0000-4000-8000-{key:012x}")
                .parse()
                .unwrap(),
        );
        send(&self.app, req).await
    }
}

#[tokio::test]
async fn concurrent_stock_idempotency_and_rollback() {
    let f = Arc::new(Fixture::new().await);
    f.create("products", json!({"name":"A"})).await;
    f.create("products/1/skus", json!({"unit":"件","opening_stock":10}))
        .await;
    let mut set = tokio::task::JoinSet::new();
    for k in 1..=50 {
        let client = f.clone();
        set.spawn(async move { (k, client.movement(k, 8).await) });
    }
    let mut winners = Vec::new();
    while let Some(job) = set.join_next().await {
        let (k, r) = job.unwrap();
        if r.status() == 201 {
            winners.push((k, data(r).await))
        } else {
            assert_eq!(r.status(), 409);
            let bytes = to_bytes(r.into_body(), 4096).await.unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap()["error"]["details"]["available"],
                2
            );
        }
    }
    assert_eq!(winners.len(), 1);
    let (key, original) = winners.pop().unwrap();
    assert_eq!(original["current_stock"], 2);
    let replay = f.movement(key, 8).await;
    assert_eq!(replay.status(), 201);
    assert_eq!(data(replay).await, original);
    assert_eq!(f.movement(key, 1).await.status(), 409);
    assert_eq!(
        f.call("PUT", "skus/1/opening", json!({"opening_stock":2}))
            .await
            .status(),
        409
    );
    assert_eq!(
        f.call("PATCH", "skus/1", json!({"unit":"个"}))
            .await
            .status(),
        409
    );
    assert_eq!(
        f.call("PATCH", "skus/1", json!({"is_active":false}))
            .await
            .status(),
        409
    );
    sqlx::query("CREATE TRIGGER fail_audit BEFORE INSERT ON operation_logs BEGIN SELECT RAISE(ABORT,'fixture'); END").execute(&f.db).await.unwrap();
    assert_eq!(f.movement(100, 1).await.status(), 500);
    let stats:(i64,i64,i64,i64)=sqlx::query_as("SELECT current_stock,(SELECT count(*) FROM inventory_transactions),(SELECT count(*) FROM idempotency_keys),(SELECT count(*) FROM operation_logs WHERE action='transaction.out') FROM inventory_balances").fetch_one(&f.db).await.unwrap();
    assert_eq!(stats, (2, 1, 1, 1));
    f.db.close().await;
}

#[tokio::test]
async fn historical_ledger() {
    let f = Fixture::new().await;
    for name in ["3D01新款", "3D01", "3D02", "水离子"] {
        f.create("products", json!({"name":name})).await;
    }
    let expected = [
        (1, "美规", 10, 18, 4, 24),
        (1, "欧规", 0, 9, 0, 9),
        (1, "英规", 0, 9, 0, 9),
        (2, "欧规", 1, 0, 0, 1),
        (2, "美规", 76, 9, 20, 65),
        (2, "英规", 6, 0, 0, 6),
        (3, "美规", 27, 0, 0, 27),
        (3, "欧规", 18, 0, 0, 18),
        (4, "", 73, 0, 10, 63),
    ];
    for (p, s, qty, _, _, _) in expected {
        f.create(
            &format!("products/{p}/skus"),
            json!({"specification":s,"unit":"个","opening_stock":qty}),
        )
        .await;
    }
    // 历史导入是 P4 范围，仅在临时库中构造原始流水及余额快照。
    for (day, id, delta) in [
        (7, 5, -8i64),
        (7, 1, -2),
        (7, 9, -1),
        (8, 5, -3),
        (8, 9, -4),
        (9, 5, -4),
        (10, 1, 18),
        (10, 2, 9),
        (10, 3, 9),
        (10, 5, 9),
        (10, 5, -5),
        (10, 1, -2),
        (10, 9, -5),
    ] {
        let mut tx = f.db.begin().await.unwrap();
        sqlx::query("UPDATE inventory_balances SET total_in=total_in+?,total_out=total_out+?,current_stock=current_stock+? WHERE sku_id=?")
          .bind(delta.max(0)).bind((-delta).max(0)).bind(delta).bind(id).execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO inventory_transactions(sku_id,business_date,type,quantity,product_name_snapshot,specification_snapshot,unit_snapshot,counterparty,handler_name,actor_id,balance_after,created_at)
          SELECT id,?,?,?,product_name,specification,unit,?,?,1,current_stock,? FROM ledger WHERE id=?")
          .bind(format!("2026-12-{day:02}")).bind(if delta>0{"IN"}else{"OUT"}).bind(delta.abs())
          .bind(if delta>0{""}else{"独立站发货"}).bind(if delta>0{""}else{"黄观锦"}).bind(auth::now().unwrap()).bind(id).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }
    let ledger = data(f.call("GET", "inventory?sort=id", Value::Null).await).await;
    assert_eq!(ledger["total"], 9);
    let mut totals = [0i64; 4];
    for (i, (product, s, o, incoming, outgoing, current)) in expected.into_iter().enumerate() {
        let row = &ledger["items"][i];
        assert_eq!(row["product_id"], product);
        assert_eq!(row["specification"], s);
        for (j, (field, v)) in [
            ("opening_stock", o),
            ("total_in", incoming),
            ("total_out", outgoing),
            ("current_stock", current),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(row[field], v);
            totals[j] += row[field].as_i64().unwrap();
        }
    }
    assert_eq!(totals, [211, 45, 34, 222]);
    let rows = data(f.call("GET", "transactions", Value::Null).await).await;
    assert_eq!(rows["total"], 13);
    assert_eq!(
        rows["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["handler_name"] == "")
            .count(),
        4
    );
    sqlx::query("UPDATE inventory_balances SET total_in=total_in+1,current_stock=current_stock+1 WHERE sku_id=1").execute(&f.db).await.unwrap();
    assert_eq!(f.movement(1, 1).await.status(), 503);
    f.db.close().await;
}

#[tokio::test]
async fn p1_upgrade_and_manual_inbound() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("data")).unwrap();
    let db = database::open(&dir.path().join("data/stockflow.db"))
        .await
        .unwrap();
    sqlx::migrate!().run_to(3, &db).await.unwrap();
    sqlx::query("INSERT INTO app_meta VALUES('p1','retained')")
        .execute(&db)
        .await
        .unwrap();
    db.close().await;
    let upgraded = database::prepare(dir.path()).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT value FROM app_meta WHERE key='p1'")
            .fetch_one(&upgraded)
            .await
            .unwrap(),
        "retained"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ledger")
            .fetch_one(&upgraded)
            .await
            .unwrap(),
        0
    );
    upgraded.close().await;
    let f = Fixture::new().await;
    f.create("products", json!({"name":"电机"})).await;
    f.create("products/1/skus", json!({"unit":"件","specification":"　"}))
        .await;
    assert_eq!(
        f.call("POST", "products/1/skus", json!({"unit":"件"}))
            .await
            .status(),
        409
    );
    assert_eq!(
        f.call("PUT", "skus/1/opening", json!({"opening_stock":24}))
            .await
            .status(),
        200
    );
    let inbound = |qty: i64, handler: Option<&str>| {
        let mut body = json!({"sku_id":1,"type":"IN","business_date":"2020-02-29","quantity":qty});
        if let Some(name) = handler {
            body["handler_name"] = json!(name);
        }
        let mut req = request("POST", "transactions", body, &f.sid, &f.csrf);
        req.headers_mut().insert(
            "idempotency-key",
            "00000000-0000-4000-8000-000000000001".parse().unwrap(),
        );
        req
    };
    assert_eq!(send(&f.app, inbound(0, None)).await.status(), 422);
    let (a, b) = tokio::join!(
        send(&f.app, inbound(2, None)),
        send(&f.app, inbound(2, Some("其他人")))
    );
    assert_eq!(a.status(), 201);
    assert_eq!(b.status(), 201);
    assert_eq!(data(a).await, data(b).await);
    assert_eq!(
        data(f.call("GET", "inventory/1", Value::Null).await).await["current_stock"],
        26
    );
    let list = data(
        f.call("GET", "transactions?type=IN&page_size=1", Value::Null)
            .await,
    )
    .await;
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["business_no"], "TX-1");
    assert_eq!(list["items"][0]["business_date"], "2020-02-29");
    assert_eq!(list["items"][0]["handler_name"], "测试");
    f.db.close().await;
}

#[tokio::test]
async fn p3_reverse_and_aggregate() {
    let f = Fixture::new().await;
    f.create("products", json!({"name":"样品"})).await;
    f.create("products/1/skus", json!({"unit":"个","opening_stock":10}))
        .await;
    f.create(
        "products/1/skus",
        json!({"unit":"件","specification":"箱装","opening_stock":2}),
    )
    .await;
    assert_eq!(f.movement(1, 3).await.status(), 201);
    let reverse = |id: i64, key: i64| {
        let mut req = request(
            "POST",
            &format!("transactions/{id}/reverse"),
            json!({"reason":"录错"}),
            &f.sid,
            &f.csrf,
        );
        req.headers_mut().insert(
            "idempotency-key",
            format!("00000000-0000-4000-8000-{key:012x}")
                .parse()
                .unwrap(),
        );
        req
    };
    let (a, b) = tokio::join!(send(&f.app, reverse(1, 2)), send(&f.app, reverse(1, 2)));
    assert_eq!(a.status(), 201);
    assert_eq!(b.status(), 201);
    assert_eq!(data(a).await, data(b).await);
    assert_eq!(send(&f.app, reverse(1, 3)).await.status(), 409);
    assert_eq!(send(&f.app, reverse(2, 4)).await.status(), 409);
    let original = data(f.call("GET", "transactions/1", Value::Null).await).await;
    assert_eq!(original["reversed_by"], 2);
    let row = data(f.call("GET", "inventory/1", Value::Null).await).await;
    assert_eq!(row["current_stock"], 10);
    assert_eq!(row["total_out"], 3);
    assert_eq!(row["total_in"], 3);
    let summary = data(f.call("GET", "dashboard", Value::Null).await).await;
    assert_eq!(summary["totals"].as_array().unwrap().len(), 2);
    let mut inbound = request(
        "POST",
        "transactions",
        json!({"type":"IN","sku_id":1,"business_date":"2020-02-29","handler_name":"测试","quantity":5}),
        &f.sid,
        &f.csrf,
    );
    inbound.headers_mut().insert(
        "idempotency-key",
        "00000000-0000-4000-8000-000000000005".parse().unwrap(),
    );
    assert_eq!(send(&f.app, inbound).await.status(), 201);
    assert_eq!(f.movement(6, 15).await.status(), 201);
    assert_eq!(send(&f.app, reverse(3, 7)).await.status(), 409);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM inventory_transactions")
            .fetch_one(&f.db)
            .await
            .unwrap(),
        4
    );
    f.db.close().await;
}

#[tokio::test]
async fn p3_role_lifecycle() {
    let f = Fixture::new().await;
    let payload = json!({"name":"盘点员","permissions":["inventory.read"]});
    assert_eq!(
        f.call("PATCH", "roles/1", payload.clone()).await.status(),
        403
    );
    let id = data(f.call("POST", "roles", payload.clone()).await).await["id"]
        .as_i64()
        .unwrap();
    let path = format!("roles/{id}");
    assert_eq!(f.call("PATCH", &path, payload).await.status(), 200);
    assert_eq!(f.call("DELETE", &path, Value::Null).await.status(), 200);
    f.db.close().await;
}

#[tokio::test]
async fn template_copy_is_atomic() {
    let f = Fixture::new().await;
    let mut t = json!({"specification":"XL","unit":"件","is_active":true});
    let id = f.create("spec-templates", t.clone()).await;
    t["id"] = json!(id);
    assert_eq!(
        data(f.call("GET", "spec-templates", Value::Null).await).await,
        json!([t])
    );
    let bad = f
        .call("POST", "products", json!({"name":"外套","templates":[t,t]}))
        .await;
    assert!(!bad.status().is_success());
    f.create("products", json!({"name":"外套","templates":[t]}))
        .await;
    assert_eq!(
        f.call(
            "PATCH",
            &format!("spec-templates/{id}"),
            json!({"specification":"S","unit":"件","is_active":false})
        )
        .await
        .status(),
        200
    );
    assert_eq!(
        f.call("POST", "products", json!({"name":"上衣","templates":[t]}))
            .await
            .status(),
        409
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ledger WHERE specification='XL' AND current_stock=0"
        )
        .fetch_one(&f.db)
        .await
        .unwrap(),
        1
    );
}

#[tokio::test]
async fn upgrade_reuses_existing_specs() {
    let dir = tempfile::tempdir().unwrap();
    let db = database::open(&dir.path().join("upgrade.db"))
        .await
        .unwrap();
    let migrations = sqlx::migrate!();
    migrations.run_to(4, &db).await.unwrap();
    for name in ["A", "B"] {
        let id = sqlx::query("INSERT INTO products(name,created_at,updated_at) VALUES(?,'x','x')")
            .bind(name)
            .execute(&db)
            .await
            .unwrap()
            .last_insert_rowid();
        sqlx::query("INSERT INTO product_skus(product_id,specification,unit,created_at,updated_at) VALUES(?,'XL','件','x','x')").bind(id).execute(&db).await.unwrap();
    }
    migrations.run(&db).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM spec_templates")
            .fetch_one(&db)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM product_skus")
            .fetch_one(&db)
            .await
            .unwrap(),
        2
    );
}
