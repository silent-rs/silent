//! `tag` 的接口：从请求里取参数，调用 service，返回包络。由 `generate module --table tag` 生成，之后归应用所有。
//!
//! 这里不写业务逻辑，也不直接操作实体。

use silent_boot::prelude::*;

use crate::dto::tag::{CreateTagDto, TagDto, TagQueryDto, UpdateTagDto};
use crate::services::tag::TagService;

pub fn route() -> Route {
    Route::new("tags")
        .get(page)
        .post(create)
        .append(Route::new("<id>").get(detail).put(update).delete(remove))
}

#[utoipa::path(
    get,
    path = "/api/tags",
    params(PageQuery),
    responses((status = 200, body = Envelope<PageResult<TagDto>>))
)]
async fn page(
    (State(app), page, ValidatedQuery(query), user): (
        State<AppState>,
        Page,
        ValidatedQuery<TagQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<TagDto>>> {
    user.require("tag:list")?;
    Ok(Envelope::ok(
        TagService::page(app.db.db(), &page.0, &query).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/tags",
    request_body = CreateTagDto,
    responses(
        (status = 201, body = Envelope<TagDto>),
        (status = 422, description = "参数校验失败，data 里是字段错误")
    )
)]
async fn create(
    (State(app), ValidatedJson(input), user): (
        State<AppState>,
        ValidatedJson<CreateTagDto>,
        CurrentUser,
    ),
) -> Result<Created<TagDto>> {
    user.require("tag:create")?;
    Ok(Created(Envelope::created(
        TagService::create(app.db.db(), &input, &user.user_id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/tags/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, body = Envelope<TagDto>), (status = 404))
)]
async fn detail(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<TagDto>> {
    user.require("tag:list")?;
    Ok(Envelope::ok(TagService::get(app.db.db(), &id).await?))
}

#[utoipa::path(
    put,
    path = "/api/tags/{id}",
    params(("id" = String, Path, description = "主键")),
    request_body = UpdateTagDto,
    responses((status = 200, body = Envelope<TagDto>), (status = 404), (status = 422))
)]
async fn update(
    (State(app), Path(id), ValidatedJson(input), user): (
        State<AppState>,
        Path<String>,
        ValidatedJson<UpdateTagDto>,
        CurrentUser,
    ),
) -> Result<Envelope<TagDto>> {
    user.require("tag:update")?;
    Ok(Envelope::ok(
        TagService::update(app.db.db(), &id, &input, &user.user_id).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/api/tags/{id}",
    params(("id" = String, Path, description = "主键")),
    responses((status = 200, description = "已删除，data 为 null"), (status = 404))
)]
async fn remove(
    (State(app), Path(id), user): (State<AppState>, Path<String>, CurrentUser),
) -> Result<Envelope<serde_json::Value>> {
    user.require("tag:delete")?;
    TagService::remove(app.db.db(), &id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
