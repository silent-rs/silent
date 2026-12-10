use silent_boot::db::migrate::*;

silent_boot::migration! {
    /// 创建 shipment 表
    ///
    /// TODO: 在下面补充业务列（用 commented_column 加注释）。
    pub struct Migration;

    async fn up(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                commented_table(
                    manager,
                    Table::create()
                        .table(Shipment::Table)
                        .if_not_exists()
                        .col(
                            ColumnDef::new(Shipment::Id)
                                .string()
                                .not_null()
                                .primary_key()
                                .comment("shipment 编号"),
                        )
                        .col(
                            ColumnDef::new(Shipment::CreatedBy)
                                .string()
                                .comment("创建人"),
                        )
                        .col(
                            ColumnDef::new(Shipment::UpdatedBy)
                                .string()
                                .comment("更新人"),
                        )
                        .col(
                            ColumnDef::new(Shipment::CreatedAt)
                                .date_time()
                                .not_null()
                                .comment("创建时间"),
                        )
                        .col(
                            ColumnDef::new(Shipment::UpdatedAt)
                                .date_time()
                                .not_null()
                                .comment("更新时间"),
                        )
                        .col(
                            ColumnDef::new(Shipment::DeletedAt)
                                .date_time()
                                .comment("删除时间"),
                        )
                        .to_owned(),
                    "shipment",
                ),
            )
            .await
    }

    async fn down(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Shipment::Table).to_owned())
            .await
    }
}

#[derive(Iden)]
enum Shipment {
    Table,
    Id,
    CreatedBy,
    UpdatedBy,
    CreatedAt,
    UpdatedAt,
    DeletedAt,
}
