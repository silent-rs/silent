//! `warehouse` 的接口：从请求里取参数，调用 service，返回包络。由 `generate module --table warehouse` 生成，之后归应用所有。
//!
//! 这里不写业务逻辑，也不直接操作实体。

use silent_boot::prelude::*;

use crate::dto::warehouse::{
    CreateWarehouseDto, UpdateWarehouseDto, WarehouseDto, WarehouseQueryDto,
};
use crate::services::warehouse::WarehouseService;

pub fn route() -> Route {
    Route::new("warehouses")
        .get(page)
        .post(create)
        .append(Route::new("<id>").get(detail).put(update).delete(remove))
}

#[utoipa::path(
    get,
    path = "/api/warehouses",
    params(PageQuery),
    responses((status = 200, body = Envelope<PageResult<WarehouseDto>>))
)]
async fn page(
    (State(app), page, ValidatedQuery(query), user): (
        State<AppState>,
        Page,
        ValidatedQuery<WarehouseQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<WarehouseDto>>> {
    user.require("warehouse:list")?;
    Ok(Envelope::ok(
        WarehouseService::page(app.db.db(), &page.0, &query).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/warehouses",
    request_body = CreateWarehouseDto,
    responses(
        (status = 201, body = Envelope<WarehouseDto>),
        (status = 422, description = "参数校验失败，data 里是字段错误")
    )
)]
async fn create(
    (State(app), ValidatedJson(input), user): (
        State<AppState>,
        ValidatedJson<CreateWarehouseDto>,
        CurrentUser,
    ),
) -> Result<Created<WarehouseDto>> {
    user.require("warehouse:create")?;
    Ok(Created(Envelope::created(
        WarehouseService::create(app.db.db(), &input, &user.user_id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/warehouses/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, body = Envelope<WarehouseDto>), (status = 404))
)]
async fn detail(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<WarehouseDto>> {
    user.require("warehouse:list")?;
    Ok(Envelope::ok(WarehouseService::get(app.db.db(), &id).await?))
}

#[utoipa::path(
    put,
    path = "/api/warehouses/{id}",
    params(("id" = String, Path, description = "主键")),
    request_body = UpdateWarehouseDto,
    responses((status = 200, body = Envelope<WarehouseDto>), (status = 404), (status = 422))
)]
async fn update(
    (State(app), Path(id), ValidatedJson(input), user): (
        State<AppState>,
        Path<String>,
        ValidatedJson<UpdateWarehouseDto>,
        CurrentUser,
    ),
) -> Result<Envelope<WarehouseDto>> {
    user.require("warehouse:update")?;
    Ok(Envelope::ok(
        WarehouseService::update(app.db.db(), &id, &input, &user.user_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/warehouses/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, description = "已删除，data 为 null"), (status = 404))
)]
async fn remove(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<serde_json::Value>> {
    user.require("warehouse:delete")?;
    WarehouseService::remove(app.db.db(), &id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
