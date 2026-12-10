//! `shipment` 的接口：从请求里取参数，调用 service，返回包络。由 `generate module --table shipment` 生成，之后归应用所有。
//!
//! 这里不写业务逻辑，也不直接操作实体。

use silent_boot::prelude::*;

use crate::dto::shipment::{CreateShipmentDto, ShipmentDto, ShipmentQueryDto, UpdateShipmentDto};
use crate::services::shipment::ShipmentService;

pub fn route() -> Route {
    Route::new("shipments")
        .get(page)
        .post(create)
        .append(Route::new("<id>").get(detail).put(update).delete(remove))
}

#[utoipa::path(
    get,
    path = "/api/shipments",
    params(PageQuery),
    responses((status = 200, body = Envelope<PageResult<ShipmentDto>>))
)]
async fn page(
    (State(app), page, ValidatedQuery(query), user): (
        State<AppState>,
        Page,
        ValidatedQuery<ShipmentQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<ShipmentDto>>> {
    user.require("shipment:list")?;
    Ok(Envelope::ok(
        ShipmentService::page(app.db.db(), &page.0, &query).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/shipments",
    request_body = CreateShipmentDto,
    responses(
        (status = 201, body = Envelope<ShipmentDto>),
        (status = 422, description = "参数校验失败，data 里是字段错误")
    )
)]
async fn create(
    (State(app), ValidatedJson(input), user): (
        State<AppState>,
        ValidatedJson<CreateShipmentDto>,
        CurrentUser,
    ),
) -> Result<Created<ShipmentDto>> {
    user.require("shipment:create")?;
    Ok(Created(Envelope::created(
        ShipmentService::create(app.db.db(), &input, &user.user_id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/shipments/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, body = Envelope<ShipmentDto>), (status = 404))
)]
async fn detail(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<ShipmentDto>> {
    user.require("shipment:list")?;
    Ok(Envelope::ok(ShipmentService::get(app.db.db(), &id).await?))
}

#[utoipa::path(
    put,
    path = "/api/shipments/{id}",
    params(("id" = String, Path, description = "主键")),
    request_body = UpdateShipmentDto,
    responses((status = 200, body = Envelope<ShipmentDto>), (status = 404), (status = 422))
)]
async fn update(
    (State(app), Path(id), ValidatedJson(input), user): (
        State<AppState>,
        Path<String>,
        ValidatedJson<UpdateShipmentDto>,
        CurrentUser,
    ),
) -> Result<Envelope<ShipmentDto>> {
    user.require("shipment:update")?;
    Ok(Envelope::ok(
        ShipmentService::update(app.db.db(), &id, &input, &user.user_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/shipments/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, description = "已删除，data 为 null"), (status = 404))
)]
async fn remove(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<serde_json::Value>> {
    user.require("shipment:delete")?;
    ShipmentService::remove(app.db.db(), &id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
