//! 框架自身的迁移，随框架版本发布。
//!
//! 每条迁移放在单独的文件里，文件名以 `m<日期>_<序号>_` 开头，版本号取自文件名。

pub mod m20261125_000001_create_sb_migration_log;
pub mod m20261126_000001_create_sys_tables;
pub mod m20261210_000001_create_config_snapshot;
