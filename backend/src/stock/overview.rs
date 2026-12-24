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
    let mut recent = Vec::new();
    if a.require("transaction.read").is_ok() {
        let rows:Vec<(i64,String,String,String,String,i64,String)>=sqlx::query_as("SELECT id,business_date,product_name_snapshot,specification_snapshot,type,quantity,unit_snapshot FROM inventory_transactions ORDER BY id DESC LIMIT 8").fetch_all(&mut *tx).await?;
        for (id, date, name, spec, kind, quantity, unit) in rows {
            recent.push(json!({"id":id,"date":date,"name":name,"spec":spec,"type":kind,"quantity":quantity,"unit":unit}));
        }
    }
    tx.commit().await?;
    Ok(data(
        json!({"count":count,"totals":totals,"products":products,"recent":recent}),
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
    let parties: Vec<String> = if a.require("transaction.read").is_ok() {
        sqlx::query_scalar("SELECT counterparty FROM inventory_transactions WHERE counterparty<>'' GROUP BY counterparty ORDER BY max(id) DESC LIMIT 100").fetch_all(&mut *tx).await?
    } else {
        vec![]
    };
    tx.commit().await?;
    Ok(data(
        json!({"items":items,"parties":parties,"today":movements::today()?.to_string()}),
    ))
}
