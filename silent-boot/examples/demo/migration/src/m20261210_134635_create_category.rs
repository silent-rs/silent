use silent_boot::db::migrate::*;

silent_boot::migration! {
    /// 创建 category 表
    ///
    /// TODO: 在下面补充业务列（用 commented_column 加注释）。
    pub struct Migration;

    async fn up(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                commented_table(
                    manager,
                    Table::create()
                        .table(Category::Table)
                        .if_not_exists()
                        .col(
                            ColumnDef::new(Category::Id)
                                .string()
                                .not_null()
                                .primary_key()
                                .comment("category 编号"),
                        )
                        .col(
                            ColumnDef::new(Category::CreatedBy)
                                .string()
                                .comment("创建人"),
                        )
                        .col(
                            ColumnDef::new(Category::UpdatedBy)
                                .string()
                                .comment("更新人"),
                        )
                        .col(
                            ColumnDef::new(Category::CreatedAt)
                                .date_time()
                                .not_null()
                                .comment("创建时间"),
                        )
                        .col(
                            ColumnDef::new(Category::UpdatedAt)
                                .date_time()
                                .not_null()
                                .comment("更新时间"),
                        )
                        .col(
                            ColumnDef::new(Category::DeletedAt)
                                .date_time()
                                .comment("删除时间"),
                        )
                        .to_owned(),
                    "category",
                ),
            )
            .await
    }

    async fn down(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Category::Table).to_owned())
            .await
    }
}

#[derive(Iden)]
enum Category {
    Table,
    Id,
    CreatedBy,
    UpdatedBy,
    CreatedAt,
    UpdatedAt,
    DeletedAt,
}
