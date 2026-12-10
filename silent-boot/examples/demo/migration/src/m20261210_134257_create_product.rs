use silent_boot::db::migrate::*;

silent_boot::migration! {
    /// 创建 product 表
    ///
    /// TODO: 在下面补充业务列（用 commented_column 加注释）。
    pub struct Migration;

    async fn up(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                commented_table(
                    manager,
                    Table::create()
                    .table(Product::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(Product::Id)
                            .string()
                            .not_null()
                            .primary_key()
                            .comment("product 编号"),
                    )
                    .col(
                        ColumnDef::new(Product::Name)
                            .string()
                            .not_null()
                            .comment("名称"),
                    )
                    .col(
                        ColumnDef::new(Product::Price)
                            .integer()
                            .not_null()
                            .default(0)
                            .comment("价格（分）"),
                    )
                    .col(
                        ColumnDef::new(Product::Stock)
                            .integer()
                            .not_null()
                            .default(0)
                            .comment("库存"),
                    )
                    .col(
                        ColumnDef::new(Product::CreatedBy)
                            .string()
                            .comment("创建人"),
                    )
                    .col(
                        ColumnDef::new(Product::UpdatedBy)
                            .string()
                            .comment("更新人"),
                    )
                    .col(
                        ColumnDef::new(Product::CreatedAt)
                            .date_time()
                            .not_null()
                            .comment("创建时间"),
                    )
                    .col(
                        ColumnDef::new(Product::UpdatedAt)
                            .date_time()
                            .not_null()
                            .comment("更新时间"),
                    )
                    .col(
                        ColumnDef::new(Product::DeletedAt)
                            .date_time()
                            .comment("删除时间"),
                    )
                    .to_owned(),
                    "product",
                ),
            )
            .await
    }

    async fn down(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Product::Table).to_owned())
            .await
    }
}

#[derive(Iden)]
enum Product {
    Table,
    Id,
    Name,
    Price,
    Stock,
    CreatedBy,
    UpdatedBy,
    CreatedAt,
    UpdatedAt,
    DeletedAt,
}
