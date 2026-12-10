//! `order_item` 的接口：从请求里取参数，调用 service，返回包络。由 `generate module --table order_item` 生成，之后归应用所有。
//!
//! 这里不写业务逻辑，也不直接操作实体。

use silent_boot::prelude::*;

use crate::dto::order_item::{
    CreateOrderItemDto, OrderItemDto, OrderItemQueryDto, UpdateOrderItemDto,
};
use crate::services::order_item::OrderItemService;

pub fn route() -> Route {
    Route::new("order_items")
        .get(page)
        .post(create)
        .append(Route::new("<id>").get(detail).put(update).delete(remove))
}

#[utoipa::path(
    get,
    path = "/api/order_items",
    params(PageQuery),
    responses((status = 200, body = Envelope<PageResult<OrderItemDto>>))
)]
async fn page(
    (State(app), page, ValidatedQuery(query), user): (
        State<AppState>,
        Page,
        ValidatedQuery<OrderItemQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<OrderItemDto>>> {
    user.require("order_item:list")?;
    Ok(Envelope::ok(
        OrderItemService::page(app.db.db(), &page.0, &query).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/order_items",
    request_body = CreateOrderItemDto,
    responses(
        (status = 201, body = Envelope<OrderItemDto>),
        (status = 422, description = "参数校验失败，data 里是字段错误")
    )
)]
async fn create(
    (State(app), ValidatedJson(input), user): (
        State<AppState>,
        ValidatedJson<CreateOrderItemDto>,
        CurrentUser,
    ),
) -> Result<Created<OrderItemDto>> {
    user.require("order_item:create")?;
    Ok(Created(Envelope::created(
        OrderItemService::create(app.db.db(), &input, &user.user_id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/order_items/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, body = Envelope<OrderItemDto>), (status = 404))
)]
async fn detail(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<OrderItemDto>> {
    user.require("order_item:list")?;
    Ok(Envelope::ok(OrderItemService::get(app.db.db(), &id).await?))
}

#[utoipa::path(
    put,
    path = "/api/order_items/{id}",
    params(("id" = String, Path, description = "主键")),
    request_body = UpdateOrderItemDto,
    responses((status = 200, body = Envelope<OrderItemDto>), (status = 404), (status = 422))
)]
async fn update(
    (State(app), Path(id), ValidatedJson(input), user): (
        State<AppState>,
        Path<String>,
        ValidatedJson<UpdateOrderItemDto>,
        CurrentUser,
    ),
) -> Result<Envelope<OrderItemDto>> {
    user.require("order_item:update")?;
    Ok(Envelope::ok(
        OrderItemService::update(app.db.db(), &id, &input, &user.user_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/order_items/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, description = "已删除，data 为 null"), (status = 404))
)]
async fn remove(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<serde_json::Value>> {
    user.require("order_item:delete")?;
    OrderItemService::remove(app.db.db(), &id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
