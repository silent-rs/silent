//! `category` 的入参和出参。由 `generate module --table category` 生成，之后归应用所有。

use entity::category;
use silent_boot::prelude::*;

/// 新建一条 `category` 记录。
#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateCategoryDto {}

/// 修改一条 `category` 记录。没传的字段不动。
#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCategoryDto {}

/// 列表的查询条件。分页参数由 `Page` 提取器单独取，这里只有业务上的过滤条件。
#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CategoryQueryDto {}

/// 一条 `category` 记录的出参。
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryDto {
    pub id: String,

    pub created_by: Option<String>,

    pub updated_by: Option<String>,

    pub created_at: chrono::NaiveDateTime,

    pub updated_at: chrono::NaiveDateTime,
}

impl From<category::Model> for CategoryDto {
    fn from(model: category::Model) -> Self {
        Self {
            id: model.id,

            created_by: model.created_by,

            updated_by: model.updated_by,

            created_at: model.created_at,

            updated_at: model.updated_at,
        }
    }
}
