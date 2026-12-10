use silent_boot::db::migrate::*;

silent_boot::migration! {
    /// 创建 order_item 表
    ///
    /// TODO: 在下面补充业务列（用 commented_column 加注释）。
    pub struct Migration;

    async fn up(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                commented_table(
                    manager,
                    Table::create()
                        .table(OrderItem::Table)
                        .if_not_exists()
                        .col(
                            ColumnDef::new(OrderItem::Id)
                                .string()
                                .not_null()
                                .primary_key()
                                .comment("order_item 编号"),
                        )
                        .col(
                            ColumnDef::new(OrderItem::CreatedBy)
                                .string()
                                .comment("创建人"),
                        )
                        .col(
                            ColumnDef::new(OrderItem::UpdatedBy)
                                .string()
                                .comment("更新人"),
                        )
                        .col(
                            ColumnDef::new(OrderItem::CreatedAt)
                                .date_time()
                                .not_null()
                                .comment("创建时间"),
                        )
                        .col(
                            ColumnDef::new(OrderItem::UpdatedAt)
                                .date_time()
                                .not_null()
                                .comment("更新时间"),
                        )
                        .col(
                            ColumnDef::new(OrderItem::DeletedAt)
                                .date_time()
                                .comment("删除时间"),
                        )
                        .to_owned(),
                    "order_item",
                ),
            )
            .await
    }

    async fn down(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(OrderItem::Table).to_owned())
            .await
    }
}

#[derive(Iden)]
enum OrderItem {
    Table,
    Id,
    CreatedBy,
    UpdatedBy,
    CreatedAt,
    UpdatedAt,
    DeletedAt,
}
