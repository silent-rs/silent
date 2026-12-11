//! 框架迁移：配置中心快照表 `sys_config_snapshot`，见 `docs/design.md` §8。
//!
//! 一行一个版本：`namespace + env + version` 唯一，`content` 是整份配置快照的 TOML 原文。
//! 发布即插入新行，回滚就是把旧版本内容重新发布为新版本，不改历史行。
use crate::db::migrate::*;

#[derive(DeriveIden)]
enum SysConfigSnapshot {
    Table,
    Id,
    Namespace,
    Env,
    Version,
    Format,
    Content,
    Checksum,
    ReleasedBy,
    ReleasedAt,
}

crate::migration! {
    /// 创建 sys_config_snapshot 表（配置中心快照）。
    pub struct Migration;

    async fn up(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(SysConfigSnapshot::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(SysConfigSnapshot::Id)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(SysConfigSnapshot::Namespace)
                            .string()
                            .not_null(),
                    )
                    .col(ColumnDef::new(SysConfigSnapshot::Env).string().not_null())
                    .col(
                        ColumnDef::new(SysConfigSnapshot::Version)
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(SysConfigSnapshot::Format)
                            .string()
                            .not_null()
                            .default("toml"),
                    )
                    .col(
                        ColumnDef::new(SysConfigSnapshot::Content)
                            .text()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(SysConfigSnapshot::Checksum)
                            .string()
                            .not_null(),
                    )
                    .col(ColumnDef::new(SysConfigSnapshot::ReleasedBy).string())
                    .col(
                        ColumnDef::new(SysConfigSnapshot::ReleasedAt)
                            .date_time()
                            .not_null(),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ux_sys_config_snapshot_ns_env_version")
                    .table(SysConfigSnapshot::Table)
                    .col(SysConfigSnapshot::Namespace)
                    .col(SysConfigSnapshot::Env)
                    .col(SysConfigSnapshot::Version)
                    .unique()
                    .to_owned(),
            )
            .await
    }

    async fn down(manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(SysConfigSnapshot::Table).to_owned())
            .await
    }
}
