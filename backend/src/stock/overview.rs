use super::*;
use std::collections::BTreeMap;

pub(super) async fn dashboard(State(app): State<App>, h: HeaderMap) -> Result<Response> {
    let (session, a) = begin(&app, &h, "dashboard.read", false).await?;
    session.commit().await?;
    let mut tx = app.db.begin().await?;
    if sqlx::query("SELECT id FROM balance_errors LIMIT 1")
        .fetch_optional(&mut *tx)
        .await?
        .is_some()
    {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "BALANCE_MISMATCH",
            "库存对账异常，请联系管理员备份并排查",
        ));
    }
    let rows:Vec<(i64,String,String,i64,i64,i64)>=sqlx::query_as("SELECT product_id,product_name,unit,current_stock,total_in,total_out FROM ledger ORDER BY product_name").fetch_all(&mut *tx).await?;
    let count = rows.len();
    let mut totals = BTreeMap::<String, [i128; 3]>::new();
    let mut products = BTreeMap::<(String, String, i64), i128>::new();
    for (id, name, unit, stock, incoming, outgoing) in rows {
        let entry = totals.entry(unit.clone()).or_default();
        entry[0] += i128::from(stock);
        entry[1] += i128::from(incoming);
        entry[2] += i128::from(outgoing);
        *products.entry((unit, name, id)).or_default() += i128::from(stock);
    }
    let totals:Vec<_>=totals.into_iter().map(|(unit,v)|json!({"unit":unit,"stock":v[0].to_string(),"incoming":v[1].to_string(),"outgoing":v[2].to_string()})).collect();
    let products:Vec<_>=products.into_iter().map(|((unit,name,id),stock)|json!({"unit":unit,"name":name,"id":id,"stock":stock.to_string()})).collect();
    let today = movements::today()?;
    let dates: Vec<String> = (0..30)
        .rev()
        .map(|offset| (today - time::Duration::days(offset)).to_string())
        .collect();
    let mut daily = BTreeMap::<(String, String), [i128; 2]>::new();
    let mut product_flow = BTreeMap::<(i64, String, u8), [i128; 2]>::new();
    let week_start = (today - time::Duration::days(6)).to_string();
    // Sum in i128 like the dashboard totals, keeping each unit separate.
    let movements: Vec<(String, String, String, i64, i64)> = sqlx::query_as(
        "SELECT t.business_date, t.unit_snapshot, t.type, t.quantity, s.product_id
         FROM inventory_transactions t JOIN product_skus s ON s.id=t.sku_id
         WHERE business_date BETWEEN ? AND ?",
    )
    .bind(&dates[0])
    .bind(today.to_string())
    .fetch_all(&mut *tx)
    .await?;
    for (date, unit, kind, quantity, product_id) in movements {
        let direction = if kind == "IN" { 0 } else { 1 };
        for range in [7, 30] {
            if range == 7 && date < week_start {
                continue;
            }
            let totals = product_flow
                .entry((product_id, unit.clone(), range))
                .or_default();
            totals[direction] += i128::from(quantity);
        }
        let values = daily.entry((date, unit)).or_default();
        values[direction] += i128::from(quantity);
    }
    let daily: Vec<_> = daily
        .into_iter()
        .map(|((date, unit), values)| {
            json!({"date":date,"unit":unit,"incoming":values[0].to_string(),"outgoing":values[1].to_string()})
        })
        .collect();
    let product_flow: Vec<_> = product_flow
        .into_iter()
        .map(|((id, unit, range), values)| {
            json!({"id":id,"unit":unit,"range":range,"incoming":values[0].to_string(),"outgoing":values[1].to_string()})
        })
        .collect();
    let mut recent = Vec::new();
    if a.require("transaction.read").is_ok() {
        let rows:Vec<(i64,String,String,String,String,i64,String)>=sqlx::query_as("SELECT id,business_date,product_name_snapshot,specification_snapshot,type,quantity,unit_snapshot FROM inventory_transactions ORDER BY id DESC LIMIT 8").fetch_all(&mut *tx).await?;
        for (id, date, name, spec, kind, quantity, unit) in rows {
            recent.push(json!({"id":id,"date":date,"name":name,"spec":spec,"type":kind,"quantity":quantity,"unit":unit}));
        }
    }
    tx.commit().await?;
    Ok(data(
        json!({"count":count,"totals":totals,"products":products,"recent":recent,"dates":dates,"daily":daily,"product_flow":product_flow}),
    ))
}

pub(super) async fn options(State(app): State<App>, h: HeaderMap) -> Result<Response> {
    let mut tx = auth::write_tx(&app).await?;
    let a = auth::authorize(&app, &mut tx, &h, false).await?;
    if a.require("transaction.in").is_err() {
        a.require("transaction.out")?
    }
    let rows:Vec<(i64,i64,String,String,String,i64)>=sqlx::query_as("SELECT id,product_id,product_name,specification,unit,current_stock FROM ledger WHERE is_active ORDER BY product_name,specification").fetch_all(&mut *tx).await?;
    let items:Vec<_>=rows.into_iter().map(|(id,product_id,name,spec,unit,stock)|json!({"id":id,"product_id":product_id,"product_name":name,"specification":spec,"unit":unit,"current_stock":stock})).collect();
    let mut parties: Vec<String> =
        sqlx::query_scalar("SELECT name FROM counterparties WHERE is_active=1 ORDER BY name")
            .fetch_all(&mut *tx)
            .await?;
    if a.require("transaction.read").is_ok() {
        let history = sqlx::query_scalar::<_, String>(
            "SELECT counterparty FROM current_transactions t WHERE counterparty<>''
             AND NOT EXISTS (SELECT 1 FROM counterparties WHERE name=t.counterparty)
             AND NOT EXISTS (SELECT 1 FROM retired_counterparty_names WHERE name=t.counterparty)
             GROUP BY counterparty COLLATE NOCASE ORDER BY max(id) DESC LIMIT 100",
        )
        .fetch_all(&mut *tx)
        .await?;
        parties.extend(history);
    }
    tx.commit().await?;
    Ok(data(
        json!({"items":items,"parties":parties,"today":movements::today()?.to_string()}),
    ))
}
