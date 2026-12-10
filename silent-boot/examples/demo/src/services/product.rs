//! `product` 的业务逻辑：查询、新建、修改、删除。由 `generate module --table product` 生成，之后归应用所有。
//!
//! 审计字段（`created_at`、`updated_at`、`created_by`、`updated_by`）在这里写入：
//! SeaORM 不会自动填充，实体的文件也不手改。

use entity::product;
use sea_orm::sea_query::Expr;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QueryOrder, Set};
use silent_boot::prelude::*;

use crate::dto::product::{CreateProductDto, ProductDto, ProductQueryDto, UpdateProductDto};

pub struct ProductService;

/// 审计字段里的操作人：当前登录用户的 ID，由 api 层从 `CurrentUser` 取了传进来。
impl ProductService {
    /// 分页查询，只返回没删除的记录。
    pub async fn page(
        db: &sea_orm::DatabaseConnection,
        page: &PageQuery,
        query: &ProductQueryDto,
    ) -> AppResult<PageResult<ProductDto>> {
        let mut select = product::Entity::find();
        select = select.filter(product::Column::DeletedAt.is_null());
        if let Some(keyword) = query.keyword.as_deref().filter(|k| !k.is_empty()) {
            select = select.filter(product::Column::Name.contains(keyword));
        }
        let select = select.order_by_desc(product::Column::CreatedAt);
        Ok(paginate(db, select, page, ProductDto::from).await?)
    }

    /// 按主键取一条，删除的不算。
    pub async fn get(db: &sea_orm::DatabaseConnection, id: &String) -> AppResult<ProductDto> {
        existing(db, id).await.map(ProductDto::from)
    }

    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        input: &CreateProductDto,
        user_id: &str,
    ) -> AppResult<ProductDto> {
        let now = chrono::Local::now().naive_local();
        let model = product::ActiveModel {
            id: Set(scru128::new_string()),
            name: Set(input.name.clone()),
            price: Set(input.price.unwrap_or(0)),
            stock: Set(input.stock.unwrap_or(0)),
            created_at: Set(now),
            updated_at: Set(now),
            created_by: Set(Some(user_id.to_owned())),
            updated_by: Set(Some(user_id.to_owned())),
            ..Default::default()
        }
        .insert(db)
        .await?;
        Ok(model.into())
    }

    /// 没传的字段不动。
    pub async fn update(
        db: &sea_orm::DatabaseConnection,
        id: &String,
        input: &UpdateProductDto,
        user_id: &str,
    ) -> AppResult<ProductDto> {
        let mut model: product::ActiveModel = existing(db, id).await?.into();
        if let Some(name) = input.name.clone() {
            model.name = Set(name);
        }
        if let Some(price) = input.price {
            model.price = Set(price);
        }
        if let Some(stock) = input.stock {
            model.stock = Set(stock);
        }
        model.updated_at = Set(chrono::Local::now().naive_local());
        model.updated_by = Set(Some(user_id.to_owned()));
        Ok(model.update(db).await?.into())
    }

    /// 软删除：写 `deleted_at`，不删行。
    pub async fn remove(
        db: &sea_orm::DatabaseConnection,
        id: &String,
        user_id: &str,
    ) -> AppResult<()> {
        let result = product::Entity::update_many()
            .col_expr(
                product::Column::DeletedAt,
                Expr::value(chrono::Local::now().naive_local()),
            )
            .col_expr(
                product::Column::UpdatedBy,
                Expr::value(Some(user_id.to_owned())),
            )
            .filter(product::Column::Id.eq(id))
            .filter(product::Column::DeletedAt.is_null())
            .exec(db)
            .await?;
        if result.rows_affected == 0 {
            return Err(AppError::not_found("product"));
        }
        Ok(())
    }
}

/// 按主键取一条没删除的记录，取不到就是 404。
async fn existing(db: &sea_orm::DatabaseConnection, id: &String) -> AppResult<product::Model> {
    product::Entity::find_by_id(id)
        .filter(product::Column::DeletedAt.is_null())
        .one(db)
        .await?
        .ok_or_else(|| AppError::not_found("product"))
}
