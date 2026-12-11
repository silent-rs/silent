//! `sys_user_token` 系统表实体。由框架迁移创建，字段与迁移保持一致；不要用 `generate entity` 覆盖。
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "sys_user_token")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub token_hash: String,
    pub user_id: String,
    pub kind: String,
    pub expires_at: DateTime,
    pub revoked_at: Option<DateTime>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime,
}
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}
impl ActiveModelBehavior for ActiveModel {}
