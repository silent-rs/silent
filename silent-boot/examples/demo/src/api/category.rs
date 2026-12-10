//! `category` 的接口：从请求里取参数，调用 service，返回包络。由 `generate module --table category` 生成，之后归应用所有。
//!
//! 这里不写业务逻辑，也不直接操作实体。

use silent_boot::prelude::*;

use crate::dto::category::{CategoryDto, CategoryQueryDto, CreateCategoryDto, UpdateCategoryDto};
use crate::services::category::CategoryService;

pub fn route() -> Route {
    Route::new("categorys")
        .get(page)
        .post(create)
        .append(Route::new("<id>").get(detail).put(update).delete(remove))
}

#[utoipa::path(
    get,
    path = "/api/categorys",
    params(PageQuery),
    responses((status = 200, body = Envelope<PageResult<CategoryDto>>))
)]
async fn page(
    (State(app), page, ValidatedQuery(query), user): (
        State<AppState>,
        Page,
        ValidatedQuery<CategoryQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<CategoryDto>>> {
    user.require("category:list")?;
    Ok(Envelope::ok(
        CategoryService::page(app.db.db(), &page.0, &query).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/categorys",
    request_body = CreateCategoryDto,
    responses(
        (status = 201, body = Envelope<CategoryDto>),
        (status = 422, description = "参数校验失败，data 里是字段错误")
    )
)]
async fn create(
    (State(app), ValidatedJson(input), user): (
        State<AppState>,
        ValidatedJson<CreateCategoryDto>,
        CurrentUser,
    ),
) -> Result<Created<CategoryDto>> {
    user.require("category:create")?;
    Ok(Created(Envelope::created(
        CategoryService::create(app.db.db(), &input, &user.user_id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/categorys/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, body = Envelope<CategoryDto>), (status = 404))
)]
async fn detail(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<CategoryDto>> {
    user.require("category:list")?;
    Ok(Envelope::ok(CategoryService::get(app.db.db(), &id).await?))
}

#[utoipa::path(
    put,
    path = "/api/categorys/{id}",
    params(("id" = String, Path, description = "主键")),
    request_body = UpdateCategoryDto,
    responses((status = 200, body = Envelope<CategoryDto>), (status = 404), (status = 422))
)]
async fn update(
    (State(app), Path(id), ValidatedJson(input), user): (
        State<AppState>,
        Path<String>,
        ValidatedJson<UpdateCategoryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<CategoryDto>> {
    user.require("category:update")?;
    Ok(Envelope::ok(
        CategoryService::update(app.db.db(), &id, &input, &user.user_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/categorys/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, description = "已删除，data 为 null"), (status = 404))
)]
async fn remove(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<serde_json::Value>> {
    user.require("category:delete")?;
    CategoryService::remove(app.db.db(), &id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
