use super::*;
use sqlx::{QueryBuilder, Sqlite};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Filters {
    by_product: Option<bool>,
    page: Option<u32>,
    page_size: Option<u32>,
    q: Option<String>,
    sort: Option<String>,
    order: Option<String>,
    product_id: Option<i64>,
    sku_id: Option<i64>,
    is_active: Option<bool>,
    specification: Option<String>,
    from: Option<String>,
    to: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    reversal_status: Option<String>,
    counterparty: Option<String>,
    handler_name: Option<String>,
    quantity: Option<i64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Products,
    Skus,
    Inventory,
    Transactions,
}
impl Source {
    fn table(self) -> &'static str {
        match self {
            Self::Products => "products",
            Self::Skus | Self::Inventory => "ledger",
            Self::Transactions => "current_transactions",
        }
    }
    fn fields(self) -> &'static str {
        match self {
            Self::Products => "id,name,is_active",
            Self::Skus => "id,product_id,product_name,specification,unit,remark,is_active,locked",
            Self::Inventory => {
                "id,product_id,product_name,specification,unit,remark,is_active,locked,opening_stock,total_in,total_out,current_stock"
            }
            Self::Transactions => {
                "id,sku_id,product_id,business_date,type,quantity,product_name,specification,unit,counterparty,handler_name,remark,actor_id,balance_after,created_at,reverses_id,reversed_by,reversal_reason"
            }
        }
    }
    fn permission(self) -> &'static str {
        match self {
            Self::Products | Self::Skus => "product.read",
            Self::Inventory => "inventory.read",
            Self::Transactions => "transaction.read",
        }
    }
}

fn filtered(
    source: Source,
    f: &Filters,
    id: Option<i64>,
    count: bool,
) -> Result<QueryBuilder<Sqlite>> {
    let grouped = f.by_product.unwrap_or(false);
    if grouped && (source != Source::Inventory || id.is_some()) {
        return Err(INVALID);
    }
    let mut b = QueryBuilder::new("SELECT ");
    if grouped && count {
        b.push("count(DISTINCT product_id)");
    } else if grouped {
        // Rank after filtering so a product never straddles two pages.
        b.push("* FROM (SELECT ").push(source.fields());
        if f.sort.as_deref().unwrap_or("product_name") == "product_name"
            && f.order.as_deref() == Some("desc")
        {
            b.push(", dense_rank() OVER (ORDER BY product_name DESC, product_id) AS product_rank");
        } else {
            b.push(", dense_rank() OVER (ORDER BY product_name, product_id) AS product_rank");
        }
    } else {
        b.push(if count { "count(*)" } else { source.fields() });
    }
    b.push(" FROM ").push(source.table()).push(" WHERE 1=1");
    if let Some(n) = id {
        b.push(" AND id=").push_bind(n);
    }
    if let Some(word) = &f.q {
        let q = clean(word, 0, 200)?.to_owned();
        if source == Source::Products {
            b.push(" AND instr(name,").push_bind(q).push(")>0");
        } else {
            b.push(" AND (instr(product_name,")
                .push_bind(q.clone())
                .push(")>0 OR instr(specification,")
                .push_bind(q)
                .push(")>0)");
        }
    }
    if let Some(active) = f.is_active {
        if source == Source::Transactions {
            return Err(INVALID);
        }
        b.push(" AND is_active=").push_bind(active);
    }
    if let Some(n) = f.product_id {
        b.push(if source == Source::Products {
            " AND id="
        } else {
            " AND product_id="
        })
        .push_bind(n);
    }
    if let Some(n) = f.sku_id {
        if source == Source::Products {
            return Err(INVALID);
        }
        b.push(if source == Source::Transactions {
            " AND sku_id="
        } else {
            " AND id="
        })
        .push_bind(n);
    }
    if let Some(s) = &f.specification {
        if source == Source::Products {
            return Err(INVALID);
        }
        b.push(" AND specification=").push_bind(s.trim().to_owned());
    }
    if source == Source::Transactions {
        if f.from
            .as_ref()
            .zip(f.to.as_ref())
            .is_some_and(|(start, end)| start > end)
        {
            return Err(INVALID);
        }
        for (fragment, date) in [
            (" AND business_date>=", &f.from),
            (" AND business_date<=", &f.to),
        ] {
            if let Some(v) = date {
                movements::date(v)?;
                b.push(fragment).push_bind(v.clone());
            }
        }
        if let Some(kind) = &f.kind {
            if !matches!(kind.as_str(), "IN" | "OUT") {
                return Err(INVALID);
            }
            b.push(" AND type=").push_bind(kind.clone());
        }
        if let Some(status) = f.reversal_status.as_deref() {
            b.push(match status {
                "unreversed" => " AND reverses_id IS NULL AND reversed_by IS NULL",
                "reversed" => " AND reversed_by IS NOT NULL",
                "reversal" => " AND reverses_id IS NOT NULL",
                _ => return Err(INVALID),
            });
        }
        if let Some(q) = f.quantity {
            b.push(" AND quantity=").push_bind(q);
        }
        for (col, word) in [
            ("counterparty", &f.counterparty),
            ("handler_name", &f.handler_name),
        ] {
            if let Some(v) = word {
                b.push(" AND instr(")
                    .push(col)
                    .push(",")
                    .push_bind(v.trim().to_owned())
                    .push(")>0");
            }
        }
    } else if f.from.is_some()
        || f.to.is_some()
        || f.kind.is_some()
        || f.reversal_status.is_some()
        || f.quantity.is_some()
        || f.counterparty.is_some()
        || f.handler_name.is_some()
    {
        return Err(INVALID);
    }
    Ok(b)
}

async fn list(
    app: App,
    h: HeaderMap,
    source: Source,
    f: Filters,
    id: Option<i64>,
) -> Result<Response> {
    use sqlx::Row;
    let page = f.page.unwrap_or(1);
    let size = f.page_size.unwrap_or(20);
    if page == 0 || !(1..=100).contains(&size) {
        return Err(INVALID);
    }
    let default = match source {
        Source::Products => "name",
        Source::Transactions => "business_date",
        _ => "product_name",
    };
    let sort = f.sort.as_deref().unwrap_or(default);
    let column = source
        .fields()
        .split(',')
        .find(|v| *v == sort)
        .ok_or(INVALID)?;
    let direction = match f.order.as_deref() {
        Some("asc") => " ASC",
        Some("desc") => " DESC",
        None if source == Source::Transactions => " DESC",
        None => " ASC",
        _ => return Err(INVALID),
    };
    // 会话续期需要写锁，汇总与分页在独立的同一只读快照内完成。
    let (session, _) = begin(&app, &h, source.permission(), false).await?;
    session.commit().await?;
    let mut tx = app.db.begin().await?;
    if source == Source::Inventory
        && sqlx::query("SELECT id FROM balance_errors LIMIT 1")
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
    let total: i64 = filtered(source, &f, id, true)?
        .build_query_scalar()
        .fetch_one(&mut *tx)
        .await?;
    let mut query = filtered(source, &f, id, false)?;
    let offset = i64::from(page - 1) * i64::from(size);
    if f.by_product.unwrap_or(false) {
        query
            .push(") WHERE product_rank BETWEEN ")
            .push_bind(offset + 1)
            .push(" AND ")
            .push_bind(offset + i64::from(size))
            .push(" ORDER BY product_rank, ")
            .push(column)
            .push(direction)
            .push(", specification, id");
    } else {
        query
            .push(" ORDER BY ")
            .push(column)
            .push(direction)
            .push(",id")
            .push(direction)
            .push(" LIMIT ")
            .push_bind(i64::from(size))
            .push(" OFFSET ")
            .push_bind(offset);
    }
    let rows = query.build().fetch_all(&mut *tx).await?;
    let changes = match (source, id) {
        (Source::Transactions, Some(id)) => Some(corrections::history(&mut tx, id).await?),
        _ => None,
    };
    tx.commit().await?;
    let mut items = Vec::new();
    for row in rows {
        let mut item = json!({});
        for name in source.fields().split(',') {
            item[name] = match name {
                "locked" | "is_active" => json!(row.try_get::<bool, _>(name)?),
                "id" | "product_id" | "sku_id" | "quantity" | "actor_id" | "current_stock"
                | "opening_stock" | "total_in" | "total_out" | "balance_after" | "reverses_id"
                | "reversed_by" => {
                    json!(row.try_get::<Option<i64>, _>(name)?)
                }
                _ => json!(row.try_get::<Option<String>, _>(name)?),
            };
        }
        if source == Source::Transactions {
            item["business_no"] = json!(format!("TX-{}", row.try_get::<i64, _>("id")?));
        }
        if source == Source::Inventory {
            item["sku_id"] = item["id"].clone();
        }
        items.push(item);
    }
    if id.is_some() {
        let mut item = items.pop().ok_or(MISSING)?;
        if let Some(changes) = changes {
            item["counterparty_changes"] = changes;
        }
        return Ok(data(item));
    }
    Ok(data(
        json!({"items":items,"total":total,"page":page,"page_size":size}),
    ))
}
pub(super) async fn products(
    State(app): State<App>,
    h: HeaderMap,
    Query(f): Query<Filters>,
) -> Result<Response> {
    list(app, h, Source::Products, f, None).await
}
pub(super) async fn skus(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    Query(mut f): Query<Filters>,
) -> Result<Response> {
    f.product_id = Some(id);
    list(app, h, Source::Skus, f, None).await
}
pub(super) async fn inventory(
    State(app): State<App>,
    h: HeaderMap,
    Query(f): Query<Filters>,
) -> Result<Response> {
    list(app, h, Source::Inventory, f, None).await
}
pub(super) async fn balance(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Response> {
    list(app, h, Source::Inventory, Filters::default(), Some(id)).await
}
pub(super) async fn transaction_specifications(
    State(app): State<App>,
    h: HeaderMap,
) -> Result<Response> {
    let (session, _) = begin(&app, &h, "transaction.read", false).await?;
    session.commit().await?;
    // locked 表示已有流水，停用后仍需支持历史查询。
    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id, product_name, specification FROM ledger
         WHERE locked ORDER BY product_name, specification, id",
    )
    .fetch_all(&app.db)
    .await?;
    let items: Vec<_> = rows
        .into_iter()
        .map(|(id, name, spec)| json!({"id":id,"product_name":name,"specification":spec}))
        .collect();
    Ok(data(json!({"items":items})))
}

pub(super) async fn transactions(
    State(app): State<App>,
    h: HeaderMap,
    Query(f): Query<Filters>,
) -> Result<Response> {
    list(app, h, Source::Transactions, f, None).await
}
pub(super) async fn detail(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Response> {
    list(app, h, Source::Transactions, Filters::default(), Some(id)).await
}
