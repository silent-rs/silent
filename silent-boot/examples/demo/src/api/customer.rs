//! `customer` 的接口：从请求里取参数，调用 service，返回包络。由 `generate module --table customer` 生成，之后归应用所有。
//!
//! 这里不写业务逻辑，也不直接操作实体。

use silent_boot::prelude::*;

use crate::dto::customer::{CreateCustomerDto, CustomerDto, CustomerQueryDto, UpdateCustomerDto};
use crate::services::customer::CustomerService;

pub fn route() -> Route {
    Route::new("customers")
        .get(page)
        .post(create)
        .append(Route::new("<id>").get(detail).put(update).delete(remove))
}

#[utoipa::path(
    get,
    path = "/api/customers",
    params(PageQuery),
    responses((status = 200, body = Envelope<PageResult<CustomerDto>>))
)]
async fn page(
    (State(app), page, ValidatedQuery(query), user): (
        State<AppState>,
        Page,
        ValidatedQuery<CustomerQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<CustomerDto>>> {
    user.require("customer:list")?;
    Ok(Envelope::ok(
        CustomerService::page(app.db.db(), &page.0, &query).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/customers",
    request_body = CreateCustomerDto,
    responses(
        (status = 201, body = Envelope<CustomerDto>),
        (status = 422, description = "参数校验失败，data 里是字段错误")
    )
)]
async fn create(
    (State(app), ValidatedJson(input), user): (
        State<AppState>,
        ValidatedJson<CreateCustomerDto>,
        CurrentUser,
    ),
) -> Result<Created<CustomerDto>> {
    user.require("customer:create")?;
    Ok(Created(Envelope::created(
        CustomerService::create(app.db.db(), &input, &user.user_id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/customers/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, body = Envelope<CustomerDto>), (status = 404))
)]
async fn detail(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<CustomerDto>> {
    user.require("customer:list")?;
    Ok(Envelope::ok(CustomerService::get(app.db.db(), &id).await?))
}

#[utoipa::path(
    put,
    path = "/api/customers/{id}",
    params(("id" = String, Path, description = "主键")),
    request_body = UpdateCustomerDto,
    responses((status = 200, body = Envelope<CustomerDto>), (status = 404), (status = 422))
)]
async fn update(
    (State(app), Path(id), ValidatedJson(input), user): (
        State<AppState>,
        Path<String>,
        ValidatedJson<UpdateCustomerDto>,
        CurrentUser,
    ),
) -> Result<Envelope<CustomerDto>> {
    user.require("customer:update")?;
    Ok(Envelope::ok(
        CustomerService::update(app.db.db(), &id, &input, &user.user_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/customers/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, description = "已删除，data 为 null"), (status = 404))
)]
async fn remove(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<serde_json::Value>> {
    user.require("customer:delete")?;
    CustomerService::remove(app.db.db(), &id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
