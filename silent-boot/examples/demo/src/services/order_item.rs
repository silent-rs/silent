//! `order_item` 的业务逻辑：查询、新建、修改、删除。由 `generate module --table order_item` 生成，之后归应用所有。
//!
//! 审计字段（`created_at`、`updated_at`、`created_by`、`updated_by`）在这里写入：
//! SeaORM 不会自动填充，实体的文件也不手改。

use entity::order_item;
use sea_orm::sea_query::Expr;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QueryOrder, Set};
use silent_boot::prelude::*;

use crate::dto::order_item::{
    CreateOrderItemDto, OrderItemDto, OrderItemQueryDto, UpdateOrderItemDto,
};

pub struct OrderItemService;

/// 审计字段里的操作人：当前登录用户的 ID，由 api 层从 `CurrentUser` 取了传进来。
impl OrderItemService {
    /// 分页查询，只返回没删除的记录。
    pub async fn page(
        db: &sea_orm::DatabaseConnection,
        page: &PageQuery,
        _query: &OrderItemQueryDto,
    ) -> AppResult<PageResult<OrderItemDto>> {
        let mut select = order_item::Entity::find();
        select = select.filter(order_item::Column::DeletedAt.is_null());
        let select = select.order_by_desc(order_item::Column::CreatedAt);
        Ok(paginate(db, select, page, OrderItemDto::from).await?)
    }

    /// 按主键取一条，删除的不算。
    pub async fn get(db: &sea_orm::DatabaseConnection, id: &String) -> AppResult<OrderItemDto> {
        existing(db, id).await.map(OrderItemDto::from)
    }

    pub async fn create(
        db: &sea_orm::DatabaseConnection,
        _input: &CreateOrderItemDto,
        user_id: &str,
    ) -> AppResult<OrderItemDto> {
        let now = chrono::Local::now().naive_local();
        let model = order_item::ActiveModel {
            id: Set(scru128::new_string()),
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
        _input: &UpdateOrderItemDto,
        user_id: &str,
    ) -> AppResult<OrderItemDto> {
        let mut model: order_item::ActiveModel = existing(db, id).await?.into();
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
        let result = order_item::Entity::update_many()
            .col_expr(
                order_item::Column::DeletedAt,
                Expr::value(chrono::Local::now().naive_local()),
            )
            .col_expr(
                order_item::Column::UpdatedBy,
                Expr::value(Some(user_id.to_owned())),
            )
            .filter(order_item::Column::Id.eq(id))
            .filter(order_item::Column::DeletedAt.is_null())
            .exec(db)
            .await?;
        if result.rows_affected == 0 {
            return Err(AppError::not_found("order_item"));
        }
        Ok(())
    }
}

/// 按主键取一条没删除的记录，取不到就是 404。
async fn existing(db: &sea_orm::DatabaseConnection, id: &String) -> AppResult<order_item::Model> {
    order_item::Entity::find_by_id(id)
        .filter(order_item::Column::DeletedAt.is_null())
        .one(db)
        .await?
        .ok_or_else(|| AppError::not_found("order_item"))
}
