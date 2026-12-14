//! 框架系统表实体（不依赖 `auth` feature）：由框架迁移创建，字段与迁移保持一致；
//! 不要用 `generate entity` 覆盖。
//!
//! 目前只有定时任务的 `sys_job` / `sys_job_log` 放在这里：调度器（`scheduler` feature）
//! 单独启用时也要能读写这两张表，不能被 `auth` feature 门控。其余 `sys_*` 表仍在
//! `crate::auth::entity` 下。
pub mod sys_job;
pub mod sys_job_log;
