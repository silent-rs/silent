//! `review` 的接口：从请求里取参数，调用 service，返回包络。由 `generate module --table review` 生成，之后归应用所有。
//!
//! 这里不写业务逻辑，也不直接操作实体。

use silent_boot::prelude::*;

use crate::dto::review::{CreateReviewDto, ReviewDto, ReviewQueryDto, UpdateReviewDto};
use crate::services::review::ReviewService;

pub fn route() -> Route {
    Route::new("reviews")
        .get(page)
        .post(create)
        .append(Route::new("<id>").get(detail).put(update).delete(remove))
}

#[utoipa::path(
    get,
    path = "/api/reviews",
    params(PageQuery),
    responses((status = 200, body = Envelope<PageResult<ReviewDto>>))
)]
async fn page(
    (State(app), page, ValidatedQuery(query), user): (
        State<AppState>,
        Page,
        ValidatedQuery<ReviewQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<ReviewDto>>> {
    user.require("review:list")?;
    Ok(Envelope::ok(
        ReviewService::page(app.db.db(), &page.0, &query).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/reviews",
    request_body = CreateReviewDto,
    responses(
        (status = 201, body = Envelope<ReviewDto>),
        (status = 422, description = "参数校验失败，data 里是字段错误")
    )
)]
async fn create(
    (State(app), ValidatedJson(input), user): (
        State<AppState>,
        ValidatedJson<CreateReviewDto>,
        CurrentUser,
    ),
) -> Result<Created<ReviewDto>> {
    user.require("review:create")?;
    Ok(Created(Envelope::created(
        ReviewService::create(app.db.db(), &input, &user.user_id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/reviews/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, body = Envelope<ReviewDto>), (status = 404))
)]
async fn detail(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<ReviewDto>> {
    user.require("review:list")?;
    Ok(Envelope::ok(ReviewService::get(app.db.db(), &id).await?))
}

#[utoipa::path(
    put,
    path = "/api/reviews/{id}",
    params(("id" = String, Path, description = "主键")),
    request_body = UpdateReviewDto,
    responses((status = 200, body = Envelope<ReviewDto>), (status = 404), (status = 422))
)]
async fn update(
    (State(app), Path(id), ValidatedJson(input), user): (
        State<AppState>,
        Path<String>,
        ValidatedJson<UpdateReviewDto>,
        CurrentUser,
    ),
) -> Result<Envelope<ReviewDto>> {
    user.require("review:update")?;
    Ok(Envelope::ok(
        ReviewService::update(app.db.db(), &id, &input, &user.user_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/reviews/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, description = "已删除，data 为 null"), (status = 404))
)]
async fn remove(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<serde_json::Value>> {
    user.require("review:delete")?;
    ReviewService::remove(app.db.db(), &id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
