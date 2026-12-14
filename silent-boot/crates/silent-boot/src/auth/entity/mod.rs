//! `sys_*` 系统表实体。由框架迁移创建，字段与迁移保持一致；不要用 `generate entity` 覆盖。
pub mod rbac_version;
pub mod sys_config;
pub mod sys_dict_data;
pub mod sys_dict_type;
pub mod sys_group;
/// 定时任务表实体已移到 [`crate::db::entity`]（不依赖 `auth` feature），这里重导出保持旧路径可用。
pub use crate::db::entity::{sys_job, sys_job_log};
pub mod sys_login_log;
pub mod sys_menu;
pub mod sys_operation_log;
pub mod sys_role;
pub mod sys_role_group;
pub mod sys_role_menu;
pub mod sys_user;
pub mod sys_user_group;
pub mod sys_user_identity;
pub mod sys_user_role;
pub mod sys_user_token;
