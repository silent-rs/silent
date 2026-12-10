//! `product` 的入参和出参。由 `generate module --table product` 生成，之后归应用所有。

use entity::product;
use silent_boot::prelude::*;

/// 新建一条 `product` 记录。
#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateProductDto {
    /// `name` 列。
    ///
    /// 新建时必须给。
    #[validate(length(min = 1))]
    pub name: String,

    /// `price` 列。
    ///
    /// 新建时可以不传，不传时用默认值 0。
    pub price: Option<i64>,

    /// `stock` 列。
    ///
    /// 新建时可以不传，不传时用默认值 0。
    pub stock: Option<i64>,
}

/// 修改一条 `product` 记录。没传的字段不动。
#[derive(Debug, Deserialize, Validate, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProductDto {
    /// `name` 列。
    ///
    /// 修改时必须给。
    #[validate(length(min = 1))]
    pub name: Option<String>,

    /// `price` 列。
    ///
    /// 修改时可以不传，不传时用默认值 0。
    pub price: Option<i64>,

    /// `stock` 列。
    ///
    /// 修改时可以不传，不传时用默认值 0。
    pub stock: Option<i64>,
}

/// 列表的查询条件。分页参数由 `Page` 提取器单独取，这里只有业务上的过滤条件。
#[derive(Debug, Deserialize, Validate, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ProductQueryDto {
    /// `name` 包含的关键字。
    #[validate(length(max = 100))]
    pub keyword: Option<String>,
}

/// 一条 `product` 记录的出参。
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProductDto {
    pub id: String,

    pub name: String,

    pub price: i64,

    pub stock: i64,

    pub created_by: Option<String>,

    pub updated_by: Option<String>,

    pub created_at: chrono::NaiveDateTime,

    pub updated_at: chrono::NaiveDateTime,
}

impl From<product::Model> for ProductDto {
    fn from(model: product::Model) -> Self {
        Self {
            id: model.id,

            name: model.name,

            price: model.price,

            stock: model.stock,

            created_by: model.created_by,

            updated_by: model.updated_by,

            created_at: model.created_at,

            updated_at: model.updated_at,
        }
    }
}
