use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewProduct {
    name: String,
    #[serde(default)]
    templates: Vec<templates::Template>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Product {
    name: Option<String>,
    is_active: Option<bool>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewSku {
    #[serde(default)]
    specification: String,
    unit: String,
    #[serde(default)]
    remark: String,
    opening_stock: Option<i64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sku {
    specification: Option<String>,
    unit: Option<String>,
    remark: Option<String>,
    is_active: Option<bool>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Opening {
    opening_stock: i64,
}

#[derive(Serialize, sqlx::FromRow)]
struct OpeningSku {
    id: i64,
    specification: String,
    unit: String,
    is_active: bool,
    locked: bool,
    opening_stock: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpeningChange {
    sku_id: i64,
    opening_stock: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OpeningBatch {
    changes: Vec<OpeningChange>,
}

pub(super) async fn create(
    State(app): State<App>,
    h: HeaderMap,
    input: Input<NewProduct>,
) -> Result<Response> {
    create_service(&app, &h, body(input)?).await
}
async fn create_service(app: &App, h: &HeaderMap, p: NewProduct) -> Result<Response> {
    let (mut tx, a) = begin(app, h, "product.manage", true).await?;

    let name = clean(&p.name, 1, 100)?;
    let now = auth::now()?;
    let id = sqlx::query("INSERT INTO products(name,created_at,updated_at) VALUES(?,?,?)")
        .bind(name)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
    audit(
        &mut tx,
        &a,
        "product.create",
        "product",
        id,
        json!({"name":name}),
    )
    .await?;
    apply_templates(&mut tx, &a, id, p.templates).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, data(json!({"id":id}))).into_response())
}
pub(super) async fn edit(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<Product>,
) -> Result<Response> {
    edit_service(&app, &h, id, body(input)?).await
}
async fn edit_service(app: &App, h: &HeaderMap, id: i64, p: Product) -> Result<Response> {
    let (mut tx, a) = begin(app, h, "product.manage", true).await?;

    let (old, enabled): (String, bool) =
        sqlx::query_as("SELECT name,is_active FROM products WHERE id=?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(MISSING)?;
    let name = clean(p.name.as_deref().unwrap_or(&old), 1, 100)?;
    let active = p.is_active.unwrap_or(enabled);
    if name != old
        && sqlx::query("SELECT 1 FROM ledger WHERE product_id=? AND locked")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .is_some()
    {
        return Err(LOCKED);
    }
    if !active && sqlx::query("SELECT 1 FROM product_skus WHERE product_id=? AND (is_active OR id IN (SELECT sku_id FROM inventory_balances WHERE current_stock<>0) OR id IN (SELECT id FROM balance_errors))").bind(id).fetch_optional(&mut *tx).await?.is_some(){
            return Err(ApiError(StatusCode::CONFLICT,"ACTIVE_SKUS","请先清空库存并停用全部规格"))
    }
    sqlx::query("UPDATE products SET name=?,is_active=?,updated_at=? WHERE id=?")
        .bind(name)
        .bind(active)
        .bind(auth::now()?)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    audit(
        &mut tx,
        &a,
        "product.edit",
        "product",
        id,
        json!({"name":name,"is_active":active}),
    )
    .await?;
    tx.commit().await?;
    Ok(data(json!({"id":id})))
}
pub(super) async fn add(
    State(app): State<App>,
    h: HeaderMap,
    Path(product): Path<i64>,
    input: Input<NewSku>,
) -> Result<Response> {
    add_service(&app, &h, product, body(input)?).await
}
async fn add_service(app: &App, h: &HeaderMap, product: i64, s: NewSku) -> Result<Response> {
    let (mut tx, a) = begin(app, h, "product.manage", true).await?;

    let id = insert_sku(&mut tx, &a, product, s).await?;
    templates::ensure_for_sku(&mut tx, &a, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, data(json!({"id":id}))).into_response())
}
async fn insert_sku(tx: &mut Tx<'_>, a: &Actor, product: i64, s: NewSku) -> Result<i64> {
    if s.opening_stock.is_some() {
        a.require("inventory.opening")?
    }
    let qty = s.opening_stock.unwrap_or(0);
    if !(0..=MAX).contains(&qty) {
        return Err(INVALID);
    }
    if !sqlx::query_scalar::<_, bool>("SELECT is_active FROM products WHERE id=?")
        .bind(product)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(MISSING)?
    {
        return Err(DISABLED);
    }
    let date = auth::now()?;
    let id=sqlx::query("INSERT INTO product_skus(product_id,specification,unit,remark,created_at,updated_at) VALUES(?,?,?,?,?,?)")
        .bind(product).bind(clean(&s.specification,0,100)?).bind(clean(&s.unit,1,20)?).bind(clean(&s.remark,0,500)?).bind(&date).bind(&date).execute(&mut **tx).await?.last_insert_rowid();
    sqlx::query("INSERT INTO inventory_balances(sku_id,opening_stock,current_stock,updated_at) VALUES(?,?,?,?)").bind(id).bind(qty).bind(qty).bind(date).execute(&mut **tx).await?;
    audit(
        tx,
        a,
        "sku.create",
        "sku",
        id,
        json!({"product_id":product,"opening_stock":qty}),
    )
    .await?;
    if s.opening_stock.is_some() {
        audit(
            tx,
            a,
            "inventory.opening",
            "sku",
            id,
            json!({"old":0,"new":qty}),
        )
        .await?
    }
    Ok(id)
}
pub(super) async fn modify(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<Sku>,
) -> Result<Response> {
    modify_service(&app, &h, id, body(input)?).await
}
async fn modify_service(app: &App, h: &HeaderMap, id: i64, s: Sku) -> Result<Response> {
    let (mut tx, a) = begin(app, h, "product.manage", true).await?;

    update_sku(&mut tx, &a, id, s).await?;
    tx.commit().await?;
    Ok(data(json!({"id":id})))
}
pub(super) async fn opening(
    State(app): State<App>,
    h: HeaderMap,
    Path(id): Path<i64>,
    input: Input<Opening>,
) -> Result<Response> {
    opening_service(&app, &h, id, body(input)?).await
}
async fn opening_service(app: &App, h: &HeaderMap, id: i64, qty: Opening) -> Result<Response> {
    let (mut tx, a) = begin(app, h, "inventory.opening", true).await?;
    let qty = qty.opening_stock;
    set_opening(&mut tx, &a, id, None, qty).await?;
    tx.commit().await?;
    Ok(data(json!({"sku_id":id,"current_stock":qty})))
}

pub(super) async fn opening_skus(
    State(app): State<App>,
    h: HeaderMap,
    Path(product): Path<i64>,
) -> Result<Response> {
    let (mut tx, a) = begin(&app, &h, "inventory.opening", false).await?;
    a.require("product.read")?;
    let rows = sqlx::query_as::<_, OpeningSku>(
        "SELECT id,specification,unit,is_active,locked,opening_stock
         FROM ledger WHERE product_id=? ORDER BY id",
    )
    .bind(product)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(data(json!(rows)))
}

pub(super) async fn opening_batch(
    State(app): State<App>,
    h: HeaderMap,
    Path(product): Path<i64>,
    input: Input<OpeningBatch>,
) -> Result<Response> {
    let batch = body(input)?;
    let (mut tx, a) = begin(&app, &h, "inventory.opening", true).await?;
    if batch.changes.is_empty() {
        return Err(INVALID);
    }
    let mut seen = std::collections::HashSet::new();
    for change in batch.changes {
        if !seen.insert(change.sku_id) {
            return Err(INVALID);
        }
        set_opening(
            &mut tx,
            &a,
            change.sku_id,
            Some(product),
            change.opening_stock,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(data(json!({"id":product})))
}

async fn set_opening(
    tx: &mut Tx<'_>,
    a: &Actor,
    id: i64,
    product: Option<i64>,
    qty: i64,
) -> Result<()> {
    if !(0..=MAX).contains(&qty) {
        return Err(INVALID);
    }
    reconcile(tx, id).await?;
    let (old, active): (i64, bool) = sqlx::query_as(
        "SELECT opening_stock,is_active FROM ledger WHERE id=? AND (? IS NULL OR product_id=?)",
    )
    .bind(id)
    .bind(product)
    .bind(product)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(MISSING)?;
    if !active {
        return Err(DISABLED);
    }
    let result = sqlx::query(
        "UPDATE inventory_balances SET opening_stock=?,current_stock=?,updated_at=?
         WHERE sku_id=? AND NOT EXISTS(SELECT 1 FROM inventory_transactions WHERE sku_id=?)",
    )
    .bind(qty)
    .bind(qty)
    .bind(auth::now()?)
    .bind(id)
    .bind(id)
    .execute(&mut **tx)
    .await?;
    if result.rows_affected() != 1 {
        return Err(LOCKED);
    }
    audit(
        tx,
        a,
        "inventory.opening",
        "sku",
        id,
        json!({"old":old,"new":qty}),
    )
    .await
}

async fn apply_templates(
    tx: &mut Tx<'_>,
    a: &Actor,
    id: i64,
    items: Vec<templates::Template>,
) -> Result<()> {
    for t in items {
        templates::validate(tx, &t).await?;
        insert_sku(
            tx,
            a,
            id,
            NewSku {
                specification: t.specification,
                unit: t.unit,
                remark: String::new(),
                opening_stock: None,
            },
        )
        .await?;
    }
    Ok(())
}

async fn update_sku(tx: &mut Tx<'_>, a: &Actor, id: i64, s: Sku) -> Result<()> {
    reconcile(tx, id).await?;
    let (spec,unit,note,enabled,locked,qty,parent):(String,String,String,bool,bool,i64,bool)=sqlx::query_as("SELECT l.specification,l.unit,l.remark,l.is_active,l.locked,l.current_stock,p.is_active FROM ledger l JOIN products p ON p.id=l.product_id WHERE l.id=?").bind(id).fetch_optional(&mut **tx).await?.ok_or(MISSING)?;
    let new_spec = clean(s.specification.as_deref().unwrap_or(&spec), 0, 100)?;
    let new_unit = clean(s.unit.as_deref().unwrap_or(&unit), 1, 20)?;
    if locked && (spec != new_spec || unit != new_unit) {
        return Err(LOCKED);
    }
    let active = s.is_active.unwrap_or(enabled);
    if active && !parent {
        return Err(DISABLED);
    }
    if !active && qty != 0 {
        return Err(NONZERO);
    }
    sqlx::query("UPDATE product_skus SET specification=?,unit=?,remark=?,is_active=?,updated_at=? WHERE id=?").bind(new_spec).bind(new_unit).bind(clean(s.remark.as_deref().unwrap_or(&note),0,500)?).bind(active).bind(auth::now()?).bind(id).execute(&mut **tx).await?;
    audit(
        tx,
        a,
        "sku.edit",
        "sku",
        id,
        json!({"is_active":active,"specification":new_spec,"unit":new_unit}),
    )
    .await?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Batch {
    templates: Vec<templates::Template>,
    changes: Vec<StatusChange>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusChange {
    id: i64,
    specification: String,
    unit: String,
    is_active: bool,
}

pub(super) async fn batch(
    State(app): State<App>,
    h: HeaderMap,
    Path(product): Path<i64>,
    input: Input<Batch>,
) -> Result<Response> {
    batch_service(&app, &h, product, body(input)?).await
}

// Only update explicitly changed rows. Stale selections roll back the entire batch.
async fn batch_service(app: &App, h: &HeaderMap, product: i64, batch: Batch) -> Result<Response> {
    let (mut tx, a) = begin(app, h, "product.manage", true).await?;
    if batch.templates.is_empty() && batch.changes.is_empty() {
        return Err(INVALID);
    }
    for change in batch.changes {
        let matches = sqlx::query("SELECT 1 FROM product_skus WHERE id=? AND product_id=? AND specification=? AND unit=? AND is_active<>?")
            .bind(change.id)
            .bind(product)
            .bind(change.specification)
            .bind(change.unit)
            .bind(change.is_active)
            .fetch_optional(&mut *tx)
            .await?;
        if matches.is_none() {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "SKU_CHANGED",
                "产品规格已变更，请刷新后重新选择",
            ));
        }
        let status = Sku {
            specification: None,
            unit: None,
            remark: None,
            is_active: Some(change.is_active),
        };
        update_sku(&mut tx, &a, change.id, status).await?;
    }
    apply_templates(&mut tx, &a, product, batch.templates).await?;
    tx.commit().await?;
    Ok(data(json!({"id":product})))
}
