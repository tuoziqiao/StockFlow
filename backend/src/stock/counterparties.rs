use super::*;

#[derive(Serialize, sqlx::FromRow)]
struct Counterparty {
    id: i64,
    name: String,
    is_active: bool,
}

pub(super) async fn list(State(app): State<App>, h: HeaderMap) -> Result<Response> {
    let (mut tx, _) = begin(&app, &h, "counterparty.manage", false).await?;
    let rows = sqlx::query_as::<_, Counterparty>(
        "SELECT id,name,is_active FROM counterparties ORDER BY is_active DESC,name",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(data(json!(rows)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    name: String,
    is_active: bool,
}

pub(super) async fn create(
    State(app): State<App>,
    h: HeaderMap,
    input: Input<Change>,
) -> Result<Response> {
    save(&app, &h, None, body(input)?).await
}

pub(super) async fn edit(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<Change>,
) -> Result<Response> {
    save(&app, &h, Some(id), body(input)?).await
}

fn validate_name(value: &str) -> Result<&str> {
    let name = clean(value, 1, 200)?;
    if name.contains(['\r', '\n']) {
        return Err(INVALID);
    }
    Ok(name)
}

// 与出入库共用事务，只补建缺失的单位，不修改已有名称或启停状态。
pub(super) async fn ensure_for_movement(tx: &mut Tx<'_>, a: &Actor, name: &str) -> Result<()> {
    let name = validate_name(name)?;
    let inserted = sqlx::query(
        "INSERT INTO counterparties(name,is_active) VALUES(?,1) ON CONFLICT(name) DO NOTHING",
    )
    .bind(name)
    .execute(&mut **tx)
    .await?;
    if inserted.rows_affected() == 1 {
        audit(
            tx,
            a,
            "counterparty.create",
            "counterparty",
            inserted.last_insert_rowid(),
            json!({"name":name,"is_active":true,"source":"transaction"}),
        )
        .await?;
    }
    Ok(())
}

// 只维护登记候选名称，既有流水保留交易时的名称。
async fn save(app: &App, h: &HeaderMap, id: Option<i64>, p: Change) -> Result<Response> {
    let (mut tx, a) = begin(app, h, "counterparty.manage", true).await?;
    let name = validate_name(&p.name)?;
    let (id, status, action) = if let Some(id) = id {
        sqlx::query(
            "INSERT INTO retired_counterparty_names(name)
             SELECT name FROM counterparties WHERE id=? AND name<>?
             ON CONFLICT(name) DO NOTHING",
        )
        .bind(id)
        .bind(name)
        .execute(&mut *tx)
        .await?;
        if sqlx::query("UPDATE counterparties SET name=?,is_active=? WHERE id=?")
            .bind(name)
            .bind(p.is_active)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 0
        {
            return Err(MISSING);
        }
        (id, StatusCode::OK, "counterparty.edit")
    } else {
        let id = sqlx::query("INSERT INTO counterparties(name,is_active) VALUES(?,?)")
            .bind(name)
            .bind(p.is_active)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
        (id, StatusCode::CREATED, "counterparty.create")
    };
    audit(
        &mut tx,
        &a,
        action,
        "counterparty",
        id,
        json!({"name":name,"is_active":p.is_active}),
    )
    .await?;
    tx.commit().await?;
    Ok((status, data(json!({"id":id}))).into_response())
}
