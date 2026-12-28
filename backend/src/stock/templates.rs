use super::*;

#[derive(Deserialize, Serialize, sqlx::FromRow)]
#[serde(deny_unknown_fields)]
pub(super) struct Template {
    id: i64,
    pub specification: String,
    pub unit: String,
    is_active: bool,
}

pub(super) async fn list(State(app): State<App>, h: HeaderMap) -> Result<Response> {
    let (mut tx, _) = begin(&app, &h, "product.manage", false).await?;
    let rows = sqlx::query_as::<_, Template>(
        "SELECT * FROM spec_templates ORDER BY is_active DESC,specification,unit",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(data(json!(rows)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    specification: String,
    unit: String,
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
async fn save(app: &App, h: &HeaderMap, id: Option<i64>, p: Change) -> Result<Response> {
    let (mut tx, a) = begin(app, h, "product.manage", true).await?;
    let spec = clean(&p.specification, 1, 100)?;
    let unit = clean(&p.unit, 1, 20)?;
    let (id, status, action) = if let Some(id) = id {
        if sqlx::query("UPDATE spec_templates SET specification=?,unit=?,is_active=? WHERE id=?")
            .bind(spec)
            .bind(unit)
            .bind(p.is_active)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 0
        {
            return Err(MISSING);
        }
        (id, StatusCode::OK, "template.edit")
    } else {
        let id =
            sqlx::query("INSERT INTO spec_templates(specification,unit,is_active) VALUES(?,?,?)")
                .bind(spec)
                .bind(unit)
                .bind(p.is_active)
                .execute(&mut *tx)
                .await?
                .last_insert_rowid();
        (id, StatusCode::CREATED, "template.create")
    };
    audit(
        &mut tx,
        &a,
        action,
        "spec_template",
        id,
        json!({"specification":spec,"unit":unit,"is_active":p.is_active}),
    )
    .await?;
    tx.commit().await?;
    Ok((status, data(json!({"id":id}))).into_response())
}

// Record only missing templates in the same transaction as the manual SKU.
pub(super) async fn ensure_for_sku(tx: &mut Tx<'_>, a: &Actor, sku_id: i64) -> Result<()> {
    let inserted = sqlx::query_as::<_, (i64, String, String)>(
        "INSERT INTO spec_templates(specification,unit)
         SELECT specification,unit FROM product_skus WHERE id=? AND specification<>''
         ON CONFLICT(specification,unit) DO NOTHING
         RETURNING id,specification,unit",
    )
    .bind(sku_id)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some((id, specification, unit)) = inserted {
        audit(
            tx,
            a,
            "template.create",
            "spec_template",
            id,
            json!({"specification":specification,"unit":unit,"is_active":true,"source":"sku","sku_id":sku_id}),
        )
        .await?;
    }
    Ok(())
}

pub(super) async fn validate(tx: &mut Tx<'_>, t: &Template) -> Result<()> {
    if sqlx::query(
        "SELECT 1 FROM spec_templates WHERE id=? AND specification=? AND unit=? AND is_active=1",
    )
    .bind(t.id)
    .bind(&t.specification)
    .bind(&t.unit)
    .fetch_optional(&mut **tx)
    .await?
    .is_none()
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "TEMPLATE_CHANGED",
            "规格已变更或停用，请刷新后重新选择",
        ));
    }
    Ok(())
}
