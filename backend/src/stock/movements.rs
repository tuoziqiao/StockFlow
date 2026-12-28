use super::*;
use sha2::{Digest, Sha256};
use time::{Date, OffsetDateTime, UtcOffset};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Movement {
    business_date: String,
    #[serde(rename = "type")]
    kind: String,
    sku_id: i64,
    quantity: i64,
    #[serde(default)]
    counterparty: String,
    #[serde(default)]
    handler_name: String,
    #[serde(default)]
    remark: String,
}
pub(super) fn date(value: &str) -> Result<Date> {
    if value.len() != 10
        || !value.is_ascii()
        || value.as_bytes()[4] != b'-'
        || value.as_bytes()[7] != b'-'
    {
        return Err(INVALID);
    }
    let year = value[..4].parse::<i32>().map_err(|_| INVALID)?;
    let month = value[5..7].parse::<u8>().map_err(|_| INVALID)?;
    let day = value[8..].parse::<u8>().map_err(|_| INVALID)?;
    let d = Date::from_calendar_date(year, month.try_into().map_err(|_| INVALID)?, day)
        .map_err(|_| INVALID)?;
    if year < 1 || d.to_string() != value {
        return Err(INVALID);
    }
    Ok(d)
}
fn key(h: &HeaderMap) -> Result<String> {
    let k = crate::middleware::single(h, "idempotency-key").ok_or(INVALID)?;
    if k.len() != 36
        || !k.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return Err(INVALID);
    }
    Ok(k.to_ascii_lowercase())
}
pub(super) async fn record(
    State(app): State<App>,
    h: HeaderMap,
    input: Input<Movement>,
) -> Result<Response> {
    post_movement(&app, &h, Command::Register(body(input)?)).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reason {
    reason: String,
}
pub(super) async fn reverse(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<Reason>,
) -> Result<Response> {
    post_movement(&app, &h, Command::Reverse(id, body(input)?.reason)).await
}
enum Command {
    Register(Movement),
    Reverse(i64, String),
}
pub(super) fn today() -> Result<Date> {
    Ok(OffsetDateTime::now_utc()
        .to_offset(UtcOffset::from_hms(8, 0, 0).map_err(|_| INTERNAL)?)
        .date())
}

// 幂等记录、余额、不可变快照及审计共用同一个写事务。
async fn post_movement(app: &App, h: &HeaderMap, command: Command) -> Result<Response> {
    let mut tx = auth::write_tx(app).await?;
    let a = auth::authorize(app, &mut tx, h, true).await?;
    let (mut m, original, reason) = match command {
        Command::Register(m) => (m, None, None),
        Command::Reverse(id, reason) => {
            a.require("transaction.reverse")?;
            let reason = clean(&reason, 1, 500)?.to_owned();
            let (sku_id,kind,quantity,counterparty,parent):(i64,String,i64,String,Option<i64>)=sqlx::query_as("SELECT sku_id,type,quantity,counterparty,reverses_id FROM current_transactions WHERE id=?")
                .bind(id).fetch_optional(&mut *tx).await?.ok_or(MISSING)?;
            if parent.is_some() {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "REVERSAL_TARGET",
                    "不能冲销冲销记录",
                ));
            }
            (
                Movement {
                    sku_id,
                    kind: if kind == "IN" { "OUT" } else { "IN" }.into(),
                    quantity,
                    counterparty,
                    business_date: today()?.to_string(),
                    handler_name: a.name.clone(),
                    remark: String::new(),
                },
                Some(id),
                Some(reason),
            )
        }
    };
    let action = if original.is_some() {
        "transaction.reverse"
    } else {
        match m.kind.as_str() {
            "IN" => "transaction.in",
            "OUT" => "transaction.out",
            _ => return Err(INVALID),
        }
    };
    a.require(action)?;
    let key = key(h)?;
    if action == "transaction.in" {
        // 入库经办人由服务端填写，账号改名不应影响同一请求的重试。
        m.handler_name.clear();
    } else {
        m.handler_name = clean(&m.handler_name, 1, 100)?.to_owned();
    }
    m.counterparty = clean(&m.counterparty, 0, 200)?.to_owned();
    m.remark = clean(&m.remark, 0, 500)?.to_owned();
    let payload = if let Some(id) = original {
        serde_json::to_vec(&(id, &reason))
    } else {
        serde_json::to_vec(&m)
    }
    .map_err(|_| INTERNAL)?;
    let hash = auth::hex(&Sha256::digest(payload));
    let scope = if original.is_some() {
        "reverse"
    } else {
        "transaction"
    };
    let previous:Option<(String,String)>=sqlx::query_as("SELECT payload_sha256,response_json FROM idempotency_keys WHERE actor_id=? AND scope=? AND request_key=?")
     .bind(a.id).bind(scope).bind(&key).fetch_optional(&mut *tx).await?;
    if let Some((saved, body)) = previous {
        if saved != hash {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "IDEMPOTENCY_CONFLICT",
                "该请求标识已用于其他登记",
            ));
        }
        tx.commit().await?;
        let response: Value = serde_json::from_str(&body).map_err(|_| INTERNAL)?;
        return Ok((StatusCode::CREATED, Json(response)).into_response());
    }
    if let Some(id) = original
        && sqlx::query("SELECT 1 FROM inventory_transactions WHERE reverses_id=?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .is_some()
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "ALREADY_REVERSED",
            "该笔流水已冲销",
        ));
    }
    let today = today()?;
    if date(&m.business_date)? > today
        || !(1..=1_000_000_000).contains(&m.quantity)
        || !(1..=MAX).contains(&m.sku_id)
    {
        return Err(INVALID);
    }
    // 手工入库以提交时的业务日期为准，跨日重试仍优先返回原幂等结果。
    if original.is_none() && m.kind == "IN" {
        m.business_date = today.to_string();
        m.handler_name = clean(&a.name, 1, 100)?.to_owned();
    }
    reconcile(&mut tx, m.sku_id).await?;
    let (name, spec, unit, active): (String, String, String, bool) =
        sqlx::query_as("SELECT product_name,specification,unit,is_active FROM ledger WHERE id=?")
            .bind(m.sku_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(MISSING)?;
    if !active {
        return Err(DISABLED);
    }
    let now = auth::now()?;
    let q = m.quantity;
    // 余额只由带边界条件的单条 UPDATE 修改，库存不足和累计溢出均不得写流水。
    let update = if m.kind == "IN" {
        sqlx::query("UPDATE inventory_balances SET total_in=total_in+?,current_stock=current_stock+?,updated_at=? WHERE sku_id=? AND total_in<=? AND current_stock<=?").bind(q).bind(q).bind(&now).bind(m.sku_id).bind(MAX-q).bind(MAX-q)
    } else {
        sqlx::query("UPDATE inventory_balances SET total_out=total_out+?,current_stock=current_stock-?,updated_at=? WHERE sku_id=? AND total_out<=? AND current_stock>=?").bind(q).bind(q).bind(&now).bind(m.sku_id).bind(MAX-q).bind(q)
    };
    let count = update.execute(&mut *tx).await?.rows_affected();
    let stock: i64 =
        sqlx::query_scalar("SELECT current_stock FROM inventory_balances WHERE sku_id=?")
            .bind(m.sku_id)
            .fetch_one(&mut *tx)
            .await?;
    if count != 1 {
        if m.kind == "OUT" && stock < q {
            tx.rollback().await?;
            return Ok((StatusCode::CONFLICT,Json(json!({"request_id":request_id(),"error":{"code":"INSUFFICIENT_STOCK","message":"库存不足","details":{"available":stock}}}))).into_response());
        }
        return Err(ApiError(
            StatusCode::CONFLICT,
            "STOCK_OVERFLOW",
            "库存或累计数量超过安全上限",
        ));
    }
    if original.is_none() && !m.counterparty.is_empty() {
        counterparties::ensure_for_movement(&mut tx, &a, &m.counterparty).await?;
    }
    let id=sqlx::query("INSERT INTO inventory_transactions(sku_id,business_date,type,quantity,product_name_snapshot,specification_snapshot,unit_snapshot,counterparty,handler_name,remark,actor_id,balance_after,created_at,reverses_id,reversal_reason) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
      .bind(m.sku_id).bind(m.business_date).bind(m.kind).bind(q).bind(name).bind(spec).bind(unit).bind(m.counterparty).bind(m.handler_name).bind(m.remark).bind(a.id).bind(stock).bind(&now).bind(original).bind(&reason).execute(&mut *tx).await?.last_insert_rowid();
    audit(
        &mut tx,
        &a,
        action,
        "transaction",
        id,
        json!({"sku_id":m.sku_id,"quantity":q,"balance_after":stock,"reverses_id":original}),
    )
    .await?;
    let result = json!({"request_id":request_id(),"data":{"id":id,"business_no":format!("TX-{id}"),"quantity":q,"current_stock":stock}});
    sqlx::query("INSERT INTO idempotency_keys(actor_id,scope,request_key,payload_sha256,status_code,response_json,created_at) VALUES(?,?,?,?,201,?,?)")
        .bind(a.id).bind(scope).bind(key).bind(hash).bind(result.to_string()).bind(now).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(result)).into_response())
}
