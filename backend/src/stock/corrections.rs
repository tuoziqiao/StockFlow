use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Correction {
    counterparty: String,
    change_id: i64,
    #[serde(default)]
    reason: String,
}

#[derive(sqlx::FromRow, Serialize)]
struct Change {
    id: i64,
    old_name: String,
    new_name: String,
    reason: String,
    actor_id: i64,
    actor_name: String,
    created_at: String,
}

pub(super) async fn history(tx: &mut Tx<'_>, id: i64) -> Result<Value> {
    let rows = sqlx::query_as::<_, Change>(
        "SELECT * FROM transaction_counterparty_changes WHERE transaction_id=? ORDER BY id DESC",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(json!(rows))
}

#[derive(sqlx::FromRow)]
struct Current {
    counterparty: String,
    change_id: i64,
    inbound: bool,
    reversed: bool,
}

// 持有写锁后检查版本，防止后提交的更正覆盖其他人刚保存的结果。
pub(super) async fn correct(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<Correction>,
) -> Result<Response> {
    let (mut tx, a) = begin(&app, &h, "transaction.read", true).await?;
    let p = body(input)?;
    let current = sqlx::query_as::<_, Current>(
        "SELECT counterparty,change_id,type='IN' AS inbound,
         (reverses_id IS NOT NULL OR reversed_by IS NOT NULL) AS reversed
         FROM current_transactions WHERE id=?",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(MISSING)?;
    a.require(if current.inbound {
        "transaction.in"
    } else {
        "transaction.out"
    })?;
    if current.reversed || current.change_id != p.change_id {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "TRANSACTION_CHANGED",
            "流水已冲销或往来单位已变更，请重新打开详情查看",
        ));
    }
    let name = clean(&p.counterparty, 0, 200)?;
    let reason = clean(&p.reason, 0, 500)?;
    if name == current.counterparty {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "UNCHANGED_COUNTERPARTY",
            "往来单位没有变化",
        ));
    }
    if !name.is_empty() {
        counterparties::ensure_for_movement(&mut tx, &a, name).await?;
    }
    let change_id = sqlx::query(
        "INSERT INTO transaction_counterparty_changes
         (transaction_id,old_name,new_name,reason,actor_id,actor_name,created_at)
         VALUES(?,?,?,?,?,?,?)",
    )
    .bind(id)
    .bind(&current.counterparty)
    .bind(name)
    .bind(reason)
    .bind(a.id)
    .bind(&a.name)
    .bind(auth::now()?)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    audit(
        &mut tx,
        &a,
        "transaction.counterparty",
        "transaction",
        id,
        json!({"change_id":change_id,"old_name":current.counterparty,"new_name":name,"reason":reason}),
    )
    .await?;
    tx.commit().await?;
    Ok(data(json!({"id":id,"change_id":change_id})))
}
