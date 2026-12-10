//! `supplier` 的接口：从请求里取参数，调用 service，返回包络。由 `generate module --table supplier` 生成，之后归应用所有。
//!
//! 这里不写业务逻辑，也不直接操作实体。

use silent_boot::prelude::*;

use crate::dto::supplier::{CreateSupplierDto, SupplierDto, SupplierQueryDto, UpdateSupplierDto};
use crate::services::supplier::SupplierService;

pub fn route() -> Route {
    Route::new("suppliers")
        .get(page)
        .post(create)
        .append(Route::new("<id>").get(detail).put(update).delete(remove))
}

#[utoipa::path(
    get,
    path = "/api/suppliers",
    params(PageQuery),
    responses((status = 200, body = Envelope<PageResult<SupplierDto>>))
)]
async fn page(
    (State(app), page, ValidatedQuery(query), user): (
        State<AppState>,
        Page,
        ValidatedQuery<SupplierQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<SupplierDto>>> {
    user.require("supplier:list")?;
    Ok(Envelope::ok(
        SupplierService::page(app.db.db(), &page.0, &query).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/suppliers",
    request_body = CreateSupplierDto,
    responses(
        (status = 201, body = Envelope<SupplierDto>),
        (status = 422, description = "参数校验失败，data 里是字段错误")
    )
)]
async fn create(
    (State(app), ValidatedJson(input), user): (
        State<AppState>,
        ValidatedJson<CreateSupplierDto>,
        CurrentUser,
    ),
) -> Result<Created<SupplierDto>> {
    user.require("supplier:create")?;
    Ok(Created(Envelope::created(
        SupplierService::create(app.db.db(), &input, &user.user_id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/suppliers/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, body = Envelope<SupplierDto>), (status = 404))
)]
async fn detail(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<SupplierDto>> {
    user.require("supplier:list")?;
    Ok(Envelope::ok(SupplierService::get(app.db.db(), &id).await?))
}

#[utoipa::path(
    put,
    path = "/api/suppliers/{id}",
    params(("id" = String, Path, description = "主键")),
    request_body = UpdateSupplierDto,
    responses((status = 200, body = Envelope<SupplierDto>), (status = 404), (status = 422))
)]
async fn update(
    (State(app), Path(id), ValidatedJson(input), user): (
        State<AppState>,
        Path<String>,
        ValidatedJson<UpdateSupplierDto>,
        CurrentUser,
    ),
) -> Result<Envelope<SupplierDto>> {
    user.require("supplier:update")?;
    Ok(Envelope::ok(
        SupplierService::update(app.db.db(), &id, &input, &user.user_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/suppliers/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, description = "已删除，data 为 null"), (status = 404))
)]
async fn remove(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<serde_json::Value>> {
    user.require("supplier:delete")?;
    SupplierService::remove(app.db.db(), &id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
