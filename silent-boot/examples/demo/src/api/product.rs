//! `product` 的接口：从请求里取参数，调用 service，返回包络。由 `generate module --table product` 生成，之后归应用所有。
//!
//! 这里不写业务逻辑，也不直接操作实体。

use silent_boot::prelude::*;

use crate::dto::product::{CreateProductDto, ProductDto, ProductQueryDto, UpdateProductDto};
use crate::services::product::ProductService;

pub fn route() -> Route {
    Route::new("products")
        .get(page)
        .post(create)
        .append(Route::new("<id>").get(detail).put(update).delete(remove))
}

#[utoipa::path(
    get,
    path = "/api/products",
    params(ProductQueryDto, PageQuery),
    responses((status = 200, body = Envelope<PageResult<ProductDto>>))
)]
async fn page(
    (State(app), page, ValidatedQuery(query), user): (
        State<AppState>,
        Page,
        ValidatedQuery<ProductQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<ProductDto>>> {
    user.require("product:list")?;
    Ok(Envelope::ok(
        ProductService::page(app.db.db(), &page.0, &query).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/products",
    request_body = CreateProductDto,
    responses(
        (status = 201, body = Envelope<ProductDto>),
        (status = 422, description = "参数校验失败，data 里是字段错误")
    )
)]
async fn create(
    (State(app), ValidatedJson(input), user): (
        State<AppState>,
        ValidatedJson<CreateProductDto>,
        CurrentUser,
    ),
) -> Result<Created<ProductDto>> {
    user.require("product:create")?;
    Ok(Created(Envelope::created(
        ProductService::create(app.db.db(), &input, &user.user_id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/products/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, body = Envelope<ProductDto>), (status = 404))
)]
async fn detail(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<ProductDto>> {
    user.require("product:list")?;
    Ok(Envelope::ok(ProductService::get(app.db.db(), &id).await?))
}

#[utoipa::path(
    put,
    path = "/api/products/{id}",
    params(("id" = String, Path, description = "主键")),
    request_body = UpdateProductDto,
    responses((status = 200, body = Envelope<ProductDto>), (status = 404), (status = 422))
)]
async fn update(
    (State(app), Path(id), ValidatedJson(input), user): (
        State<AppState>,
        Path<String>,
        ValidatedJson<UpdateProductDto>,
        CurrentUser,
    ),
) -> Result<Envelope<ProductDto>> {
    user.require("product:update")?;
    Ok(Envelope::ok(
        ProductService::update(app.db.db(), &id, &input, &user.user_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/products/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, description = "已删除，data 为 null"), (status = 404))
)]
async fn remove(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<serde_json::Value>> {
    user.require("product:delete")?;
    ProductService::remove(app.db.db(), &id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
