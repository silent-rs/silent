use silent_boot::db::migrate::*;

silent_boot::migration! {
    /// 创建 customer 表
    ///
    /// TODO: 在下面补充业务列（用 commented_column 加注释）。
    pub struct Migration;

    async fn up(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                commented_table(
                    manager,
                    Table::create()
                        .table(Customer::Table)
                        .if_not_exists()
                        .col(
                            ColumnDef::new(Customer::Id)
                                .string()
                                .not_null()
                                .primary_key()
                                .comment("customer 编号"),
                        )
                        .col(
                            ColumnDef::new(Customer::CreatedBy)
                                .string()
                                .comment("创建人"),
                        )
                        .col(
                            ColumnDef::new(Customer::UpdatedBy)
                                .string()
                                .comment("更新人"),
                        )
                        .col(
                            ColumnDef::new(Customer::CreatedAt)
                                .date_time()
                                .not_null()
                                .comment("创建时间"),
                        )
                        .col(
                            ColumnDef::new(Customer::UpdatedAt)
                                .date_time()
                                .not_null()
                                .comment("更新时间"),
                        )
                        .col(
                            ColumnDef::new(Customer::DeletedAt)
                                .date_time()
                                .comment("删除时间"),
                        )
                        .to_owned(),
                    "customer",
                ),
            )
            .await
    }

    async fn down(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Customer::Table).to_owned())
            .await
    }
}

#[derive(Iden)]
enum Customer {
    Table,
    Id,
    CreatedBy,
    UpdatedBy,
    CreatedAt,
    UpdatedAt,
    DeletedAt,
}
