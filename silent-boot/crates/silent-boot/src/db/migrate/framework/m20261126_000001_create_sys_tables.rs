//! 框架迁移：认证与 RBAC 的系统表（`sys_*` 前缀），见 `docs/design.md` §7.1。
//!
//! ID 一律是 scru128 字符串；审计字段按 §6.11：`created_at`/`updated_at` 不给数据库默认值，
//! 由 service 写入；`deleted_at` 可空，软删除按 `deleted_at IS NULL` 过滤。
//! 业务表不与系统表建外键，关联完整性由 service 层保证。
use crate::db::migrate::*;

/// 审计列：每张业务表都带这组列，`up` 里逐个加。
macro_rules! audit_cols {
    ($table:expr) => {
        $table
            .col(ColumnDef::new(Audit::CreatedBy).string())
            .col(ColumnDef::new(Audit::UpdatedBy).string())
            .col(ColumnDef::new(Audit::CreatedAt).date_time().not_null())
            .col(ColumnDef::new(Audit::UpdatedAt).date_time().not_null())
            .col(ColumnDef::new(Audit::DeletedAt).date_time())
    };
}

#[derive(DeriveIden)]
enum Audit {
    CreatedBy,
    UpdatedBy,
    CreatedAt,
    UpdatedAt,
    DeletedAt,
}

#[derive(DeriveIden)]
enum SysUser {
    Table,
    Id,
    GroupId,
    Username,
    Nickname,
    Email,
    Phone,
    PasswordHash,
    Status,
    LastLoginAt,
    FailedAttempts,
    LockedUntil,
    LastFailedAt,
}

#[derive(DeriveIden)]
enum SysRole {
    Table,
    Id,
    Name,
    Code,
    Sort,
    Status,
    DataScope,
    Remark,
}

#[derive(DeriveIden)]
enum SysMenu {
    Table,
    Id,
    ParentId,
    Name,
    MenuType,
    Path,
    Component,
    Permission,
    Icon,
    Sort,
    Visible,
    Status,
}

#[derive(DeriveIden)]
enum SysGroup {
    Table,
    Id,
    ParentId,
    Name,
    Sort,
    Status,
}

#[derive(DeriveIden)]
enum SysUserRole {
    Table,
    UserId,
    RoleId,
}

#[derive(DeriveIden)]
enum SysRoleMenu {
    Table,
    RoleId,
    MenuId,
}

#[derive(DeriveIden)]
enum SysRoleGroup {
    Table,
    RoleId,
    GroupId,
}
#[derive(DeriveIden)]
enum SysUserGroup {
    Table,
    UserId,
    GroupId,
}

#[derive(DeriveIden)]
enum SysDictType {
    Table,
    Id,
    Name,
    Type,
    Status,
    Remark,
}

#[derive(DeriveIden)]
enum SysDictData {
    Table,
    Id,
    DictType,
    Label,
    Value,
    Sort,
    Status,
    Remark,
}

#[derive(DeriveIden)]
enum SysConfig {
    Table,
    Id,
    ConfigKey,
    ConfigValue,
    IsBuiltin,
    Remark,
}

#[derive(DeriveIden)]
enum SysOperationLog {
    Table,
    Id,
    UserId,
    Username,
    Module,
    Operation,
    Method,
    Path,
    Ip,
    UserAgent,
    TraceId,
    Result,
    ErrorMessage,
    DurationMs,
}

#[derive(DeriveIden)]
enum SysLoginLog {
    Table,
    Id,
    UserId,
    Username,
    Ip,
    UserAgent,
    TraceId,
    Result,
    ErrorMessage,
}

#[derive(DeriveIden)]
enum SysJob {
    Table,
    Id,
    Name,
    Cron,
    Handler,
    Mutex,
    Status,
    Remark,
}

#[derive(DeriveIden)]
enum SysJobLog {
    Table,
    Id,
    JobId,
    JobName,
    Handler,
    Status,
    ErrorMessage,
    StartedAt,
    FinishedAt,
}

#[derive(DeriveIden)]
enum SysUserToken {
    Table,
    Id,
    TokenHash,
    UserId,
    Kind,
    ExpiresAt,
    RevokedAt,
    Ip,
    UserAgent,
}

#[derive(DeriveIden)]
enum SysUserIdentity {
    Table,
    Id,
    UserId,
    Provider,
    Subject,
    Email,
    Nickname,
}

#[derive(DeriveIden)]
enum RbacVersion {
    Table,
    Id,
    Version,
    UpdatedAt,
}

crate::migration! {
    /// 创建认证与 RBAC 的系统表：用户、角色、菜单、部门、字典、参数、日志、任务、令牌、外部身份。
    pub struct Migration;
    async fn up(manager: &SchemaManager) -> Result<(), DbErr> {
        // ---- sys_user ----
        manager.create_table(audit_cols!(
            Table::create()
                .table(SysUser::Table)
                .col(ColumnDef::new(SysUser::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysUser::GroupId).string())
                .col(ColumnDef::new(SysUser::Username).string().not_null())
                .col(ColumnDef::new(SysUser::Nickname).string())
                .col(ColumnDef::new(SysUser::Email).string())
                .col(ColumnDef::new(SysUser::Phone).string())
                .col(ColumnDef::new(SysUser::PasswordHash).string().not_null())
                .col(ColumnDef::new(SysUser::Status).tiny_integer().not_null().default(1))
                .col(ColumnDef::new(SysUser::LastLoginAt).date_time())
                .col(ColumnDef::new(SysUser::FailedAttempts).integer().not_null().default(0))
                .col(ColumnDef::new(SysUser::LockedUntil).date_time())
                .col(ColumnDef::new(SysUser::LastFailedAt).date_time())
        ).to_owned()).await?;
        manager.create_index(
            Index::create()
                .name("ux_sys_user_username")
                .table(SysUser::Table)
                .col(SysUser::Username)
                .unique()
                .to_owned(),
        ).await?;

        // ---- sys_role ----
        manager.create_table(audit_cols!(
            Table::create()
                .table(SysRole::Table)
                .col(ColumnDef::new(SysRole::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysRole::Name).string().not_null())
                .col(ColumnDef::new(SysRole::Code).string().not_null())
                .col(ColumnDef::new(SysRole::Sort).integer().not_null().default(0))
                .col(ColumnDef::new(SysRole::Status).tiny_integer().not_null().default(1))
                .col(ColumnDef::new(SysRole::DataScope).tiny_integer().not_null().default(5))
                .col(ColumnDef::new(SysRole::Remark).string())
        ).to_owned()).await?;
        manager.create_index(
            Index::create()
                .name("ux_sys_role_code")
                .table(SysRole::Table)
                .col(SysRole::Code)
                .unique()
                .to_owned(),
        ).await?;

        // ---- sys_menu ----
        manager.create_table(audit_cols!(
            Table::create()
                .table(SysMenu::Table)
                .col(ColumnDef::new(SysMenu::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysMenu::ParentId).string())
                .col(ColumnDef::new(SysMenu::Name).string().not_null())
                .col(ColumnDef::new(SysMenu::MenuType).string().not_null())
                .col(ColumnDef::new(SysMenu::Path).string())
                .col(ColumnDef::new(SysMenu::Component).string())
                .col(ColumnDef::new(SysMenu::Permission).string())
                .col(ColumnDef::new(SysMenu::Icon).string())
                .col(ColumnDef::new(SysMenu::Sort).integer().not_null().default(0))
                .col(ColumnDef::new(SysMenu::Visible).tiny_integer().not_null().default(1))
                .col(ColumnDef::new(SysMenu::Status).tiny_integer().not_null().default(1))
        ).to_owned()).await?;

        // ---- sys_group（通用用户组：部门/团队/项目组都是它） ----
        manager.create_table(audit_cols!(
            Table::create()
                .table(SysGroup::Table)
                .col(ColumnDef::new(SysGroup::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysGroup::ParentId).string())
                .col(ColumnDef::new(SysGroup::Name).string().not_null())
                .col(ColumnDef::new(SysGroup::Sort).integer().not_null().default(0))
                .col(ColumnDef::new(SysGroup::Status).tiny_integer().not_null().default(1))
        ).to_owned()).await?;

        // ---- 关联表（无审计列，纯关系） ----
        manager.create_table(
            Table::create()
                .table(SysUserRole::Table)
                .col(ColumnDef::new(SysUserRole::UserId).string().not_null())
                .col(ColumnDef::new(SysUserRole::RoleId).string().not_null())
                .primary_key(
                    Index::create()
                        .col(SysUserRole::UserId)
                        .col(SysUserRole::RoleId),
                )
                .to_owned(),
        ).await?;
        manager.create_table(
            Table::create()
                .table(SysRoleMenu::Table)
                .col(ColumnDef::new(SysRoleMenu::RoleId).string().not_null())
                .col(ColumnDef::new(SysRoleMenu::MenuId).string().not_null())
                .primary_key(
                    Index::create()
                        .col(SysRoleMenu::RoleId)
                        .col(SysRoleMenu::MenuId),
                )
                .to_owned(),
        ).await?;
        manager.create_table(
            Table::create()
                .table(SysRoleGroup::Table)
                .col(ColumnDef::new(SysRoleGroup::RoleId).string().not_null())
                .col(ColumnDef::new(SysRoleGroup::GroupId).string().not_null())
                .primary_key(
                    Index::create()
                        .col(SysRoleGroup::RoleId)
                        .col(SysRoleGroup::GroupId),
                )
                .to_owned(),
        ).await?;
        manager.create_table(
            Table::create()
                .table(SysUserGroup::Table)
                .col(ColumnDef::new(SysUserGroup::UserId).string().not_null())
                .col(ColumnDef::new(SysUserGroup::GroupId).string().not_null())
                .primary_key(
                    Index::create()
                        .col(SysUserGroup::UserId)
                        .col(SysUserGroup::GroupId),
                )
                .to_owned(),
        ).await?;

        // ---- sys_dict_type / sys_dict_data ----
        manager.create_table(audit_cols!(
            Table::create()
                .table(SysDictType::Table)
                .col(ColumnDef::new(SysDictType::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysDictType::Name).string().not_null())
                .col(ColumnDef::new(SysDictType::Type).string().not_null())
                .col(ColumnDef::new(SysDictType::Status).tiny_integer().not_null().default(1))
                .col(ColumnDef::new(SysDictType::Remark).string())
        ).to_owned()).await?;
        manager.create_index(
            Index::create()
                .name("ux_sys_dict_type_type")
                .table(SysDictType::Table)
                .col(SysDictType::Type)
                .unique()
                .to_owned(),
        ).await?;
        manager.create_table(audit_cols!(
            Table::create()
                .table(SysDictData::Table)
                .col(ColumnDef::new(SysDictData::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysDictData::DictType).string().not_null())
                .col(ColumnDef::new(SysDictData::Label).string().not_null())
                .col(ColumnDef::new(SysDictData::Value).string().not_null())
                .col(ColumnDef::new(SysDictData::Sort).integer().not_null().default(0))
                .col(ColumnDef::new(SysDictData::Status).tiny_integer().not_null().default(1))
                .col(ColumnDef::new(SysDictData::Remark).string())
        ).to_owned()).await?;

        // ---- sys_config ----
        manager.create_table(audit_cols!(
            Table::create()
                .table(SysConfig::Table)
                .col(ColumnDef::new(SysConfig::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysConfig::ConfigKey).string().not_null())
                .col(ColumnDef::new(SysConfig::ConfigValue).text().not_null())
                .col(ColumnDef::new(SysConfig::IsBuiltin).tiny_integer().not_null().default(0))
                .col(ColumnDef::new(SysConfig::Remark).string())
        ).to_owned()).await?;
        manager.create_index(
            Index::create()
                .name("ux_sys_config_key")
                .table(SysConfig::Table)
                .col(SysConfig::ConfigKey)
                .unique()
                .to_owned(),
        ).await?;

        // ---- sys_operation_log / sys_login_log（只追加，不带软删除） ----
        manager.create_table(
            Table::create()
                .table(SysOperationLog::Table)
                .col(ColumnDef::new(SysOperationLog::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysOperationLog::UserId).string())
                .col(ColumnDef::new(SysOperationLog::Username).string())
                .col(ColumnDef::new(SysOperationLog::Module).string())
                .col(ColumnDef::new(SysOperationLog::Operation).string())
                .col(ColumnDef::new(SysOperationLog::Method).string())
                .col(ColumnDef::new(SysOperationLog::Path).string())
                .col(ColumnDef::new(SysOperationLog::Ip).string())
                .col(ColumnDef::new(SysOperationLog::UserAgent).string())
                .col(ColumnDef::new(SysOperationLog::TraceId).string())
                .col(ColumnDef::new(SysOperationLog::Result).string().not_null())
                .col(ColumnDef::new(SysOperationLog::ErrorMessage).text())
                .col(ColumnDef::new(SysOperationLog::DurationMs).big_integer())
                .col(ColumnDef::new(Audit::CreatedAt).date_time().not_null())
                .to_owned(),
        ).await?;
        manager.create_table(
            Table::create()
                .table(SysLoginLog::Table)
                .col(ColumnDef::new(SysLoginLog::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysLoginLog::UserId).string())
                .col(ColumnDef::new(SysLoginLog::Username).string())
                .col(ColumnDef::new(SysLoginLog::Ip).string())
                .col(ColumnDef::new(SysLoginLog::UserAgent).string())
                .col(ColumnDef::new(SysLoginLog::TraceId).string())
                .col(ColumnDef::new(SysLoginLog::Result).string().not_null())
                .col(ColumnDef::new(SysLoginLog::ErrorMessage).text())
                .col(ColumnDef::new(Audit::CreatedAt).date_time().not_null())
                .to_owned(),
        ).await?;

        // ---- sys_job / sys_job_log ----
        manager.create_table(audit_cols!(
            Table::create()
                .table(SysJob::Table)
                .col(ColumnDef::new(SysJob::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysJob::Name).string().not_null())
                .col(ColumnDef::new(SysJob::Cron).string().not_null())
                .col(ColumnDef::new(SysJob::Handler).string().not_null())
                .col(ColumnDef::new(SysJob::Mutex).tiny_integer().not_null().default(1))
                .col(ColumnDef::new(SysJob::Status).tiny_integer().not_null().default(1))
                .col(ColumnDef::new(SysJob::Remark).string())
        ).to_owned()).await?;
        manager.create_table(
            Table::create()
                .table(SysJobLog::Table)
                .col(ColumnDef::new(SysJobLog::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysJobLog::JobId).string())
                .col(ColumnDef::new(SysJobLog::JobName).string())
                .col(ColumnDef::new(SysJobLog::Handler).string())
                .col(ColumnDef::new(SysJobLog::Status).string().not_null())
                .col(ColumnDef::new(SysJobLog::ErrorMessage).text())
                .col(ColumnDef::new(SysJobLog::StartedAt).date_time().not_null())
                .col(ColumnDef::new(SysJobLog::FinishedAt).date_time())
                .to_owned(),
        ).await?;

        // ---- sys_user_token：不透明令牌，只存哈希 ----
        manager.create_table(
            Table::create()
                .table(SysUserToken::Table)
                .col(ColumnDef::new(SysUserToken::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysUserToken::TokenHash).string().not_null())
                .col(ColumnDef::new(SysUserToken::UserId).string().not_null())
                .col(ColumnDef::new(SysUserToken::Kind).string().not_null())
                .col(ColumnDef::new(SysUserToken::ExpiresAt).date_time().not_null())
                .col(ColumnDef::new(SysUserToken::RevokedAt).date_time())
                .col(ColumnDef::new(SysUserToken::Ip).string())
                .col(ColumnDef::new(SysUserToken::UserAgent).string())
                .col(ColumnDef::new(Audit::CreatedAt).date_time().not_null())
                .to_owned(),
        ).await?;
        manager.create_index(
            Index::create()
                .name("ux_sys_user_token_hash")
                .table(SysUserToken::Table)
                .col(SysUserToken::TokenHash)
                .unique()
                .to_owned(),
        ).await?;

        // ---- sys_user_identity：外部身份（OIDC 等）到本地用户的映射 ----
        manager.create_table(audit_cols!(
            Table::create()
                .table(SysUserIdentity::Table)
                .col(ColumnDef::new(SysUserIdentity::Id).string().not_null().primary_key())
                .col(ColumnDef::new(SysUserIdentity::UserId).string().not_null())
                .col(ColumnDef::new(SysUserIdentity::Provider).string().not_null())
                .col(ColumnDef::new(SysUserIdentity::Subject).string().not_null())
                .col(ColumnDef::new(SysUserIdentity::Email).string())
                .col(ColumnDef::new(SysUserIdentity::Nickname).string())
        ).to_owned()).await?;
        manager.create_index(
            Index::create()
                .name("ux_sys_user_identity_provider_subject")
                .table(SysUserIdentity::Table)
                .col(SysUserIdentity::Provider)
                .col(SysUserIdentity::Subject)
                .unique()
                .to_owned(),
        ).await?;

        // ---- rbac_version：单行版本号，多节点靠它失效缓存（§7.4） ----
        manager.create_table(
            Table::create()
                .table(RbacVersion::Table)
                .col(ColumnDef::new(RbacVersion::Id).string().not_null().primary_key())
                .col(ColumnDef::new(RbacVersion::Version).big_integer().not_null().default(0))
                .col(ColumnDef::new(RbacVersion::UpdatedAt).date_time().not_null())
                .to_owned(),
        ).await?;
        manager.get_connection().execute_unprepared(
            "INSERT INTO rbac_version (id, version, updated_at) VALUES ('rbac', 0, '1970-01-01 00:00:00')",
        ).await?;
        Ok(())
    }
    async fn down(manager: &SchemaManager) -> Result<(), DbErr> {
        // 每张表单独 drop：各枚举的 Table 变体类型不同，不能放进同一个数组。
        manager.drop_table(Table::drop().table(RbacVersion::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysUserIdentity::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysUserToken::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysJobLog::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysJob::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysLoginLog::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysOperationLog::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysConfig::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysDictData::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysDictType::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysRoleGroup::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysRoleMenu::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysUserGroup::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysUserRole::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysGroup::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysMenu::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysRole::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(SysUser::Table).to_owned()).await?;
        Ok(())
    }
}
