//! 管理接口：用户、角色、菜单、组、字典、日志、在线用户的 CRUD 与授权。挂在 `/api/system` 下。
//!
//! 权限码沿用 `system:<资源>:<动作>` 风格（见 `docs/design.md` §7.1）：
//! - 用户：`system:user:list/create/update/delete/assign/reset-password/force-logout`
//! - 角色：`system:role:list/create/update/delete/assign`
//! - 菜单：`system:menu:list/create/update/delete`
//! - 组：`system:group:list/create/update/delete`
//! - 字典：`system:dict:list/create/update/delete`
//! - 日志：`system:log:list`（操作日志与登录日志共用）
//! - 参数：`system:config:list/create/update/delete`
//! - 定时任务：`system:job:list/create/update/delete`，执行日志 `system:job:list`（与列表共用）
//! - 配置中心：`system:config-center:list/publish`（仅 config-center + auth 时）
//! - 在线用户：`system:online:list`、`system:online:force-logout`
//!
//! 授权变更（分配角色/菜单/组、改角色）由 service 层递增 `rbac_version`，
//! 其他节点在轮询间隔内感知（§7.4）。
use super::entity::{
    sys_config, sys_dict_data, sys_dict_type, sys_group, sys_login_log, sys_menu,
    sys_operation_log, sys_role, sys_user, sys_user_token,
};
use super::service::{
    AuthService, ConfigPatch, DictDataPatch, DictTypePatch, GroupPatch, JobPatch, MenuPatch,
    NewConfig, NewDictData, NewDictType, NewGroup, NewJob, NewMenu, NewRole, NewUser, RolePatch,
    UserPatch,
};
use super::user::CurrentUser;
use crate::web::Created;
use crate::web::error::Envelope;
use crate::web::extract::{ValidatedJson, ValidatedQuery};
use crate::web::pagination::{Page, PageResult};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use silent::Result;
use silent::extractor::State;
use silent::prelude::Route;
use std::sync::Arc;

/// 用户列表查询参数。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct UserQueryDto {
    /// 关键字（用户名/昵称/邮箱模糊匹配）。
    pub keyword: Option<String>,
}

/// 用户视图（不含密码哈希）。`role_codes` 只在详情接口填充，列表为空数组。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub id: String,
    pub group_id: Option<String>,
    pub username: String,
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub status: i8,
    pub last_login_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub role_codes: Vec<String>,
}
impl From<&sys_user::Model> for UserDto {
    fn from(m: &sys_user::Model) -> Self {
        Self {
            id: m.id.clone(),
            group_id: m.group_id.clone(),
            username: m.username.clone(),
            nickname: m.nickname.clone(),
            email: m.email.clone(),
            phone: m.phone.clone(),
            status: m.status,
            last_login_at: m.last_login_at,
            created_at: m.created_at,
            updated_at: m.updated_at,
            role_codes: Vec::new(),
        }
    }
}

/// 创建用户请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateUserDto {
    #[validate(length(min = 1, max = 64))]
    pub username: String,
    #[validate(length(min = 6, max = 128))]
    pub password: String,
    pub nickname: Option<String>,
    #[validate(email)]
    pub email: Option<String>,
    pub phone: Option<String>,
    pub group_id: Option<String>,
    pub status: Option<i8>,
}

/// 更新用户请求（不含密码和角色）。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateUserDto {
    pub nickname: Option<String>,
    #[validate(email)]
    pub email: Option<String>,
    pub phone: Option<String>,
    pub group_id: Option<String>,
    pub status: Option<i8>,
}

/// 分配角色请求（全量替换）。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct AssignRolesDto {
    pub role_codes: Vec<String>,
}

/// 重置密码请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct ResetPasswordDto {
    #[validate(length(min = 6, max = 128))]
    pub password: String,
}

/// 角色视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleDto {
    pub id: String,
    pub name: String,
    pub code: String,
    pub sort: i32,
    pub status: i8,
    pub data_scope: i8,
    pub remark: Option<String>,
}
impl From<&sys_role::Model> for RoleDto {
    fn from(m: &sys_role::Model) -> Self {
        Self {
            id: m.id.clone(),
            name: m.name.clone(),
            code: m.code.clone(),
            sort: m.sort,
            status: m.status,
            data_scope: m.data_scope,
            remark: m.remark.clone(),
        }
    }
}

/// 角色详情视图（含已分配的菜单 ID 和组 ID，供分配弹窗回显）。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleDetailDto {
    #[serde(flatten)]
    pub role: RoleDto,
    pub menu_ids: Vec<String>,
    pub group_ids: Vec<String>,
}

/// 创建角色请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateRoleDto {
    #[validate(length(min = 1, max = 64))]
    pub name: String,
    #[validate(length(min = 1, max = 64))]
    pub code: String,
    pub sort: Option<i32>,
    pub status: Option<i8>,
    #[validate(range(min = 1, max = 5))]
    pub data_scope: Option<i8>,
    pub remark: Option<String>,
}

/// 更新角色请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRoleDto {
    pub name: Option<String>,
    pub sort: Option<i32>,
    pub status: Option<i8>,
    #[validate(range(min = 1, max = 5))]
    pub data_scope: Option<i8>,
    pub remark: Option<String>,
}

/// 分配菜单请求（全量替换）。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct AssignMenusDto {
    pub menu_ids: Vec<String>,
}

/// 分配部门请求（全量替换，数据范围=自定义时用）。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct AssignGroupsDto {
    pub group_ids: Vec<String>,
}

/// 菜单视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuDto {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub menu_type: String,
    pub path: Option<String>,
    pub component: Option<String>,
    pub permission: Option<String>,
    pub icon: Option<String>,
    pub sort: i32,
    pub visible: i8,
    pub status: i8,
}
impl From<&sys_menu::Model> for MenuDto {
    fn from(m: &sys_menu::Model) -> Self {
        Self {
            id: m.id.clone(),
            parent_id: m.parent_id.clone(),
            name: m.name.clone(),
            menu_type: m.menu_type.clone(),
            path: m.path.clone(),
            component: m.component.clone(),
            permission: m.permission.clone(),
            icon: m.icon.clone(),
            sort: m.sort,
            visible: m.visible,
            status: m.status,
        }
    }
}

/// 创建菜单请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateMenuDto {
    pub parent_id: Option<String>,
    #[validate(length(min = 1, max = 64))]
    pub name: String,
    #[validate(length(min = 1, max = 1))]
    pub menu_type: String,
    pub path: Option<String>,
    pub component: Option<String>,
    pub permission: Option<String>,
    pub icon: Option<String>,
    pub sort: Option<i32>,
    pub visible: Option<i8>,
    pub status: Option<i8>,
}

/// 更新菜单请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMenuDto {
    pub parent_id: Option<String>,
    pub name: Option<String>,
    pub menu_type: Option<String>,
    pub path: Option<String>,
    pub component: Option<String>,
    pub permission: Option<String>,
    pub icon: Option<String>,
    pub sort: Option<i32>,
    pub visible: Option<i8>,
    pub status: Option<i8>,
}

/// 部门视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupDto {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub sort: i32,
    pub status: i8,
}
impl From<&sys_group::Model> for GroupDto {
    fn from(m: &sys_group::Model) -> Self {
        Self {
            id: m.id.clone(),
            parent_id: m.parent_id.clone(),
            name: m.name.clone(),
            sort: m.sort,
            status: m.status,
        }
    }
}

/// 创建部门请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateGroupDto {
    pub parent_id: Option<String>,
    #[validate(length(min = 1, max = 64))]
    pub name: String,
    pub sort: Option<i32>,
    pub status: Option<i8>,
}

/// 更新部门请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateGroupDto {
    pub parent_id: Option<String>,
    pub name: Option<String>,
    pub sort: Option<i32>,
    pub status: Option<i8>,
}

/// 字典类型视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictTypeDto {
    pub id: String,
    pub name: String,
    pub dict_type: String,
    pub status: i8,
    pub remark: Option<String>,
}
impl From<&sys_dict_type::Model> for DictTypeDto {
    fn from(m: &sys_dict_type::Model) -> Self {
        Self {
            id: m.id.clone(),
            name: m.name.clone(),
            dict_type: m.dict_type.clone(),
            status: m.status,
            remark: m.remark.clone(),
        }
    }
}

/// 创建字典类型请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateDictTypeDto {
    #[validate(length(min = 1, max = 64))]
    pub name: String,
    #[validate(length(min = 1, max = 64))]
    pub dict_type: String,
    pub status: Option<i8>,
    pub remark: Option<String>,
}

/// 更新字典类型请求（类型编码不允许改）。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDictTypeDto {
    pub name: Option<String>,
    pub status: Option<i8>,
    pub remark: Option<String>,
}

/// 字典数据视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictDataDto {
    pub id: String,
    pub dict_type: String,
    pub label: String,
    pub value: String,
    pub sort: i32,
    pub status: i8,
    pub remark: Option<String>,
}
impl From<&sys_dict_data::Model> for DictDataDto {
    fn from(m: &sys_dict_data::Model) -> Self {
        Self {
            id: m.id.clone(),
            dict_type: m.dict_type.clone(),
            label: m.label.clone(),
            value: m.value.clone(),
            sort: m.sort,
            status: m.status,
            remark: m.remark.clone(),
        }
    }
}

/// 创建字典数据请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateDictDataDto {
    #[validate(length(min = 1, max = 64))]
    pub dict_type: String,
    #[validate(length(min = 1, max = 128))]
    pub label: String,
    #[validate(length(min = 1, max = 128))]
    pub value: String,
    pub sort: Option<i32>,
    pub status: Option<i8>,
    pub remark: Option<String>,
}

/// 更新字典数据请求（所属类型不允许改）。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDictDataDto {
    pub label: Option<String>,
    pub value: Option<String>,
    pub sort: Option<i32>,
    pub status: Option<i8>,
    pub remark: Option<String>,
}

/// 操作日志视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationLogDto {
    pub id: String,
    pub user_id: Option<String>,
    pub username: Option<String>,
    pub module: Option<String>,
    pub operation: Option<String>,
    pub method: Option<String>,
    pub path: Option<String>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub trace_id: Option<String>,
    pub result: String,
    pub error_message: Option<String>,
    pub duration_ms: Option<i64>,
    pub created_at: NaiveDateTime,
}
impl From<&sys_operation_log::Model> for OperationLogDto {
    fn from(m: &sys_operation_log::Model) -> Self {
        Self {
            id: m.id.clone(),
            user_id: m.user_id.clone(),
            username: m.username.clone(),
            module: m.module.clone(),
            operation: m.operation.clone(),
            method: m.method.clone(),
            path: m.path.clone(),
            ip: m.ip.clone(),
            user_agent: m.user_agent.clone(),
            trace_id: m.trace_id.clone(),
            result: m.result.clone(),
            error_message: m.error_message.clone(),
            duration_ms: m.duration_ms,
            created_at: m.created_at,
        }
    }
}

/// 登录日志视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginLogDto {
    pub id: String,
    pub user_id: Option<String>,
    pub username: Option<String>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub trace_id: Option<String>,
    pub result: String,
    pub error_message: Option<String>,
    pub created_at: NaiveDateTime,
}
impl From<&sys_login_log::Model> for LoginLogDto {
    fn from(m: &sys_login_log::Model) -> Self {
        Self {
            id: m.id.clone(),
            user_id: m.user_id.clone(),
            username: m.username.clone(),
            ip: m.ip.clone(),
            user_agent: m.user_agent.clone(),
            trace_id: m.trace_id.clone(),
            result: m.result.clone(),
            error_message: m.error_message.clone(),
            created_at: m.created_at,
        }
    }
}

/// 日志列表查询参数。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct LogQueryDto {
    /// 关键字（操作日志匹配用户名/模块/路径，登录日志匹配用户名）。
    pub keyword: Option<String>,
}

/// 字典数据列表查询参数。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct DictDataQueryDto {
    /// 字典类型编码。
    #[validate(length(min = 1, max = 64))]
    pub dict_type: String,
}

/// 在线用户视图（按用户聚合，取最近一次登录的令牌行）。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineUserDto {
    pub user_id: String,
    pub username: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub login_at: NaiveDateTime,
    pub expires_at: NaiveDateTime,
}
impl From<&(sys_user_token::Model, String)> for OnlineUserDto {
    fn from((row, username): &(sys_user_token::Model, String)) -> Self {
        Self {
            user_id: row.user_id.clone(),
            username: username.clone(),
            ip: row.ip.clone(),
            user_agent: row.user_agent.clone(),
            login_at: row.created_at,
            expires_at: row.expires_at,
        }
    }
}

/// 参数视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigDto {
    pub id: String,
    pub config_key: String,
    pub config_value: String,
    pub is_builtin: i8,
    pub remark: Option<String>,
}
impl From<&sys_config::Model> for ConfigDto {
    fn from(m: &sys_config::Model) -> Self {
        Self {
            id: m.id.clone(),
            config_key: m.config_key.clone(),
            config_value: m.config_value.clone(),
            is_builtin: m.is_builtin,
            remark: m.remark.clone(),
        }
    }
}
/// 创建参数请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateConfigDto {
    #[validate(length(min = 1, max = 128))]
    pub config_key: String,
    #[validate(length(min = 1, max = 8192))]
    pub config_value: String,
    pub is_builtin: Option<i8>,
    pub remark: Option<String>,
}
/// 更新参数请求（参数键不允许改）。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConfigDto {
    pub config_value: Option<String>,
    pub remark: Option<String>,
}
/// 定时任务视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobDto {
    pub id: String,
    pub name: String,
    pub cron: String,
    pub handler: String,
    /// 1 全集群一次，2 每节点一次。
    pub mutex: i8,
    /// 1 启用，0 停用。
    pub status: i8,
    pub remark: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}
impl From<&crate::db::entity::sys_job::Model> for JobDto {
    fn from(m: &crate::db::entity::sys_job::Model) -> Self {
        Self {
            id: m.id.clone(),
            name: m.name.clone(),
            cron: m.cron.clone(),
            handler: m.handler.clone(),
            mutex: m.mutex,
            status: m.status,
            remark: m.remark.clone(),
            created_at: m.created_at,
            updated_at: m.updated_at,
        }
    }
}
/// 创建定时任务请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateJobDto {
    #[validate(length(min = 1, max = 128))]
    pub name: String,
    #[validate(length(min = 1, max = 128))]
    pub cron: String,
    #[validate(length(min = 1, max = 128))]
    pub handler: String,
    /// 1 全集群一次，2 每节点一次。不传默认 1。
    pub mutex: Option<i8>,
    /// 1 启用，0 停用。不传默认 1。
    pub status: Option<i8>,
    pub remark: Option<String>,
}
/// 更新定时任务请求（None 表示不改）。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateJobDto {
    #[validate(length(min = 1, max = 128))]
    pub name: Option<String>,
    #[validate(length(min = 1, max = 128))]
    pub cron: Option<String>,
    #[validate(length(min = 1, max = 128))]
    pub handler: Option<String>,
    pub mutex: Option<i8>,
    pub status: Option<i8>,
    pub remark: Option<String>,
}
/// 任务执行日志视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobLogDto {
    pub id: String,
    pub job_id: Option<String>,
    pub job_name: Option<String>,
    pub handler: Option<String>,
    /// success / failed / skipped。
    pub status: String,
    pub error_message: Option<String>,
    pub started_at: NaiveDateTime,
    pub finished_at: Option<NaiveDateTime>,
}
impl From<&crate::db::entity::sys_job_log::Model> for JobLogDto {
    fn from(m: &crate::db::entity::sys_job_log::Model) -> Self {
        Self {
            id: m.id.clone(),
            job_id: m.job_id.clone(),
            job_name: m.job_name.clone(),
            handler: m.handler.clone(),
            status: m.status.clone(),
            error_message: m.error_message.clone(),
            started_at: m.started_at,
            finished_at: m.finished_at,
        }
    }
}
/// 任务日志列表查询参数。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct JobLogQueryDto {
    /// 按任务 id 过滤。不传查全部。
    pub job_id: Option<String>,
}
/// 配置中心状态视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigCenterStatusDto {
    pub provider: String,
    pub version: u64,
    pub last_error: Option<String>,
    /// 是否处于失败状态（配置写错，自愈循环正在重试）。
    pub failed: bool,
}

/// 配置中心路由节点。没启用 `config-center` 时返回空节点（不挂任何路由）。
fn config_center_node() -> Route {
    #[cfg(feature = "config-center")]
    {
        Route::new("config-center")
            .get(config_center_status)
            .append(Route::new("reload").post(reload_config))
    }
    #[cfg(not(feature = "config-center"))]
    {
        Route::new("config-center")
    }
}

/// `/api/system` 路由：用户、角色、菜单、组、字典、参数、日志、在线用户管理。
pub fn routes(
    service: Arc<AuthService>,
    #[cfg(feature = "config-center")] center: Option<Arc<crate::config_center::ConfigCenter>>,
    #[cfg(not(feature = "config-center"))] _center: Option<()>,
) -> Route {
    let route = Route::new("api")
        .append(
            Route::new("system")
                .append(
                    Route::new("user").get(list_users).post(create_user).append(
                        Route::new("<id>")
                            .get(get_user)
                            .put(update_user)
                            .delete(delete_user)
                            .append(Route::new("roles").put(assign_roles))
                            .append(Route::new("reset-password").post(reset_password))
                            .append(Route::new("force-logout").post(force_logout)),
                    ),
                )
                .append(
                    Route::new("role").get(list_roles).post(create_role).append(
                        Route::new("<id>")
                            .get(get_role)
                            .put(update_role)
                            .delete(delete_role)
                            .append(Route::new("menus").put(assign_menus))
                            .append(Route::new("groups").put(assign_groups)),
                    ),
                )
                .append(
                    Route::new("menu")
                        .get(list_menus)
                        .post(create_menu)
                        .append(Route::new("<id>").put(update_menu).delete(delete_menu)),
                )
                .append(
                    Route::new("group")
                        .get(list_groups)
                        .post(create_group)
                        .append(Route::new("<id>").put(update_group).delete(delete_group)),
                )
                .append(
                    Route::new("dict")
                        .get(list_dict_types)
                        .post(create_dict_type)
                        .append(
                            Route::new("<id>")
                                .put(update_dict_type)
                                .delete(delete_dict_type),
                        )
                        .append(
                            Route::new("data")
                                .get(list_dict_data)
                                .post(create_dict_data)
                                .append(
                                    Route::new("<id>")
                                        .put(update_dict_data)
                                        .delete(delete_dict_data),
                                ),
                        ),
                )
                .append(
                    Route::new("config")
                        .get(list_configs)
                        .post(create_config)
                        .append(Route::new("<id>").put(update_config).delete(delete_config)),
                )
                .append(
                    Route::new("job")
                        .get(list_jobs)
                        .post(create_job)
                        .append(Route::new("<id>").put(update_job).delete(delete_job))
                        .append(Route::new("log").get(list_job_logs)),
                )
                .append(config_center_node())
                .append(
                    Route::new("log")
                        .append(Route::new("operation").get(list_operation_logs))
                        .append(Route::new("login").get(list_login_logs)),
                )
                .append(
                    Route::new("online").get(list_online_users).append(
                        Route::new("<user_id>")
                            .append(Route::new("force-logout").post(force_logout_online)),
                    ),
                ),
        )
        .with_state(service);
    #[cfg(feature = "config-center")]
    let route = route.with_state(center);
    #[cfg(not(feature = "config-center"))]
    let route = route.with_state(_center);
    route
}

// ---------- 用户 ----------

async fn list_users(
    (State(service), page, ValidatedQuery(query), user): (
        State<Arc<AuthService>>,
        Page,
        ValidatedQuery<UserQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<UserDto>>> {
    user.require("system:user:list")?;
    let result = service
        .list_users(query.keyword.as_deref(), &page.0)
        .await?;
    Ok(Envelope::ok(PageResult {
        page: result.page,
        page_size: result.page_size,
        total: result.total,
        items: result.items.iter().map(UserDto::from).collect(),
    }))
}

async fn get_user(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<UserDto>> {
    user.require("system:user:list")?;
    let (model, roles) = service.get_user(&id).await?;
    let mut dto = UserDto::from(&model);
    dto.role_codes = roles;
    Ok(Envelope::ok(dto))
}

async fn create_user(
    (State(service), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        ValidatedJson<CreateUserDto>,
        CurrentUser,
    ),
) -> Result<Created<UserDto>> {
    user.require("system:user:create")?;
    let model = service
        .create_user(
            &NewUser {
                username: input.username.clone(),
                password: input.password.clone(),
                nickname: input.nickname.clone(),
                email: input.email.clone(),
                phone: input.phone.clone(),
                group_id: input.group_id.clone(),
                status: input.status.unwrap_or(1),
            },
            &user.user_id,
        )
        .await?;
    Ok(Created(Envelope::created(UserDto::from(&model))))
}

async fn update_user(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<UpdateUserDto>,
        CurrentUser,
    ),
) -> Result<Envelope<UserDto>> {
    user.require("system:user:update")?;
    let model = service
        .update_user(
            &id,
            &UserPatch {
                nickname: input.nickname.clone(),
                email: input.email.clone(),
                phone: input.phone.clone(),
                group_id: input.group_id.clone(),
                status: input.status,
            },
            &user.user_id,
        )
        .await?;
    Ok(Envelope::ok(UserDto::from(&model)))
}

async fn delete_user(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:user:delete")?;
    service.delete_user(&id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

async fn assign_roles(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<AssignRolesDto>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:user:assign")?;
    service.assign_roles_to_user(&id, &input.role_codes).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

async fn reset_password(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<ResetPasswordDto>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:user:reset-password")?;
    service.reset_password(&id, &input.password).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

async fn force_logout(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:user:force-logout")?;
    service.force_logout(&id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

// ---------- 角色 ----------

async fn list_roles(
    (State(service), user): (State<Arc<AuthService>>, CurrentUser),
) -> Result<Envelope<Vec<RoleDto>>> {
    user.require("system:role:list")?;
    let roles = service.list_roles().await?;
    Ok(Envelope::ok(roles.iter().map(RoleDto::from).collect()))
}
async fn get_role(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<RoleDetailDto>> {
    user.require("system:role:list")?;
    let (model, menu_ids, group_ids) = service.get_role(&id).await?;
    Ok(Envelope::ok(RoleDetailDto {
        role: RoleDto::from(&model),
        menu_ids,
        group_ids,
    }))
}

async fn create_role(
    (State(service), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        ValidatedJson<CreateRoleDto>,
        CurrentUser,
    ),
) -> Result<Created<RoleDto>> {
    user.require("system:role:create")?;
    let model = service
        .create_role(
            &NewRole {
                name: input.name.clone(),
                code: input.code.clone(),
                sort: input.sort.unwrap_or(0),
                status: input.status.unwrap_or(1),
                data_scope: input.data_scope.unwrap_or(5),
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Created(Envelope::created(RoleDto::from(&model))))
}

async fn update_role(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<UpdateRoleDto>,
        CurrentUser,
    ),
) -> Result<Envelope<RoleDto>> {
    user.require("system:role:update")?;
    let model = service
        .update_role(
            &id,
            &RolePatch {
                name: input.name.clone(),
                sort: input.sort,
                status: input.status,
                data_scope: input.data_scope,
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Envelope::ok(RoleDto::from(&model)))
}

async fn delete_role(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:role:delete")?;
    service.delete_role(&id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

async fn assign_menus(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<AssignMenusDto>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:role:assign")?;
    service.assign_menus_to_role(&id, &input.menu_ids).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

async fn assign_groups(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<AssignGroupsDto>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:role:assign")?;
    service.assign_groups_to_role(&id, &input.group_ids).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

// ---------- 菜单 ----------

async fn list_menus(
    (State(service), user): (State<Arc<AuthService>>, CurrentUser),
) -> Result<Envelope<Vec<MenuDto>>> {
    user.require("system:menu:list")?;
    let menus = service.list_menus().await?;
    Ok(Envelope::ok(menus.iter().map(MenuDto::from).collect()))
}

async fn create_menu(
    (State(service), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        ValidatedJson<CreateMenuDto>,
        CurrentUser,
    ),
) -> Result<Created<MenuDto>> {
    user.require("system:menu:create")?;
    let model = service
        .create_menu(
            &NewMenu {
                parent_id: input.parent_id.clone(),
                name: input.name.clone(),
                menu_type: input.menu_type.clone(),
                path: input.path.clone(),
                component: input.component.clone(),
                permission: input.permission.clone(),
                icon: input.icon.clone(),
                sort: input.sort.unwrap_or(0),
                visible: input.visible.unwrap_or(1),
                status: input.status.unwrap_or(1),
            },
            &user.user_id,
        )
        .await?;
    Ok(Created(Envelope::created(MenuDto::from(&model))))
}
async fn update_menu(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<UpdateMenuDto>,
        CurrentUser,
    ),
) -> Result<Envelope<MenuDto>> {
    user.require("system:menu:update")?;
    let model = service
        .update_menu(
            &id,
            &MenuPatch {
                parent_id: input.parent_id.clone(),
                name: input.name.clone(),
                menu_type: input.menu_type.clone(),
                path: input.path.clone(),
                component: input.component.clone(),
                permission: input.permission.clone(),
                icon: input.icon.clone(),
                sort: input.sort,
                visible: input.visible,
                status: input.status,
            },
            &user.user_id,
        )
        .await?;
    Ok(Envelope::ok(MenuDto::from(&model)))
}
async fn delete_menu(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:menu:delete")?;
    service.delete_menu(&id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
// ---------- 部门 ----------

async fn list_groups(
    (State(service), user): (State<Arc<AuthService>>, CurrentUser),
) -> Result<Envelope<Vec<GroupDto>>> {
    user.require("system:group:list")?;
    let groups = service.list_groups().await?;
    Ok(Envelope::ok(groups.iter().map(GroupDto::from).collect()))
}

async fn create_group(
    (State(service), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        ValidatedJson<CreateGroupDto>,
        CurrentUser,
    ),
) -> Result<Created<GroupDto>> {
    user.require("system:group:create")?;
    let model = service
        .create_group(
            &NewGroup {
                parent_id: input.parent_id.clone(),
                name: input.name.clone(),
                sort: input.sort.unwrap_or(0),
                status: input.status.unwrap_or(1),
            },
            &user.user_id,
        )
        .await?;
    Ok(Created(Envelope::created(GroupDto::from(&model))))
}

async fn update_group(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<UpdateGroupDto>,
        CurrentUser,
    ),
) -> Result<Envelope<GroupDto>> {
    user.require("system:group:update")?;
    let model = service
        .update_group(
            &id,
            &GroupPatch {
                parent_id: input.parent_id.clone(),
                name: input.name.clone(),
                sort: input.sort,
                status: input.status,
            },
            &user.user_id,
        )
        .await?;
    Ok(Envelope::ok(GroupDto::from(&model)))
}

async fn delete_group(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:group:delete")?;
    service.delete_group(&id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

// ---------- 字典 ----------

async fn list_dict_types(
    (State(service), user): (State<Arc<AuthService>>, CurrentUser),
) -> Result<Envelope<Vec<DictTypeDto>>> {
    user.require("system:dict:list")?;
    let types = service.list_dict_types().await?;
    Ok(Envelope::ok(types.iter().map(DictTypeDto::from).collect()))
}

async fn create_dict_type(
    (State(service), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        ValidatedJson<CreateDictTypeDto>,
        CurrentUser,
    ),
) -> Result<Created<DictTypeDto>> {
    user.require("system:dict:create")?;
    let model = service
        .create_dict_type(
            &NewDictType {
                name: input.name.clone(),
                dict_type: input.dict_type.clone(),
                status: input.status.unwrap_or(1),
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Created(Envelope::created(DictTypeDto::from(&model))))
}

async fn update_dict_type(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<UpdateDictTypeDto>,
        CurrentUser,
    ),
) -> Result<Envelope<DictTypeDto>> {
    user.require("system:dict:update")?;
    let model = service
        .update_dict_type(
            &id,
            &DictTypePatch {
                name: input.name.clone(),
                status: input.status,
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Envelope::ok(DictTypeDto::from(&model)))
}

async fn delete_dict_type(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:dict:delete")?;
    service.delete_dict_type(&id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

async fn list_dict_data(
    (State(service), ValidatedQuery(query), user): (
        State<Arc<AuthService>>,
        ValidatedQuery<DictDataQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<Vec<DictDataDto>>> {
    user.require("system:dict:list")?;
    let rows = service.list_dict_data(&query.dict_type).await?;
    Ok(Envelope::ok(rows.iter().map(DictDataDto::from).collect()))
}

async fn create_dict_data(
    (State(service), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        ValidatedJson<CreateDictDataDto>,
        CurrentUser,
    ),
) -> Result<Created<DictDataDto>> {
    user.require("system:dict:create")?;
    let model = service
        .create_dict_data(
            &NewDictData {
                dict_type: input.dict_type.clone(),
                label: input.label.clone(),
                value: input.value.clone(),
                sort: input.sort.unwrap_or(0),
                status: input.status.unwrap_or(1),
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Created(Envelope::created(DictDataDto::from(&model))))
}

async fn update_dict_data(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<UpdateDictDataDto>,
        CurrentUser,
    ),
) -> Result<Envelope<DictDataDto>> {
    user.require("system:dict:update")?;
    let model = service
        .update_dict_data(
            &id,
            &DictDataPatch {
                label: input.label.clone(),
                value: input.value.clone(),
                sort: input.sort,
                status: input.status,
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Envelope::ok(DictDataDto::from(&model)))
}

async fn delete_dict_data(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:dict:delete")?;
    service.delete_dict_data(&id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

// ---------- 日志（只读） ----------

async fn list_operation_logs(
    (State(service), page, ValidatedQuery(query), user): (
        State<Arc<AuthService>>,
        Page,
        ValidatedQuery<LogQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<OperationLogDto>>> {
    user.require("system:log:list")?;
    let result = service
        .list_operation_logs(query.keyword.as_deref(), &page.0)
        .await?;
    Ok(Envelope::ok(PageResult {
        page: result.page,
        page_size: result.page_size,
        total: result.total,
        items: result.items.iter().map(OperationLogDto::from).collect(),
    }))
}

async fn list_login_logs(
    (State(service), page, ValidatedQuery(query), user): (
        State<Arc<AuthService>>,
        Page,
        ValidatedQuery<LogQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<LoginLogDto>>> {
    user.require("system:log:list")?;
    let result = service
        .list_login_logs(query.keyword.as_deref(), &page.0)
        .await?;
    Ok(Envelope::ok(PageResult {
        page: result.page,
        page_size: result.page_size,
        total: result.total,
        items: result.items.iter().map(LoginLogDto::from).collect(),
    }))
}

// ---------- 在线用户 ----------

async fn list_online_users(
    (State(service), user): (State<Arc<AuthService>>, CurrentUser),
) -> Result<Envelope<Vec<OnlineUserDto>>> {
    user.require("system:online:list")?;
    let rows = service.list_online_users().await?;
    Ok(Envelope::ok(rows.iter().map(OnlineUserDto::from).collect()))
}

async fn force_logout_online(
    (State(service), silent::extractor::Path(user_id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:online:force-logout")?;
    service.force_logout_user(&user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
// ---------- 参数 ----------
async fn list_configs(
    (State(service), user): (State<Arc<AuthService>>, CurrentUser),
) -> Result<Envelope<Vec<ConfigDto>>> {
    user.require("system:config:list")?;
    let rows = service.list_configs().await?;
    Ok(Envelope::ok(rows.iter().map(ConfigDto::from).collect()))
}

async fn create_config(
    (State(service), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        ValidatedJson<CreateConfigDto>,
        CurrentUser,
    ),
) -> Result<Created<ConfigDto>> {
    user.require("system:config:create")?;
    let created = service
        .create_config(
            &NewConfig {
                config_key: input.config_key.clone(),
                config_value: input.config_value.clone(),
                is_builtin: input.is_builtin.unwrap_or(0),
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Created(Envelope::created(ConfigDto::from(&created))))
}

async fn update_config(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<UpdateConfigDto>,
        CurrentUser,
    ),
) -> Result<Envelope<ConfigDto>> {
    user.require("system:config:update")?;
    let updated = service
        .update_config(
            &id,
            &ConfigPatch {
                config_value: input.config_value.clone(),
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Envelope::ok(ConfigDto::from(&updated)))
}

async fn delete_config(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:config:delete")?;
    service.delete_config(&id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
// ---------- 定时任务 ----------
async fn list_jobs(
    (State(service), user): (State<Arc<AuthService>>, CurrentUser),
) -> Result<Envelope<Vec<JobDto>>> {
    user.require("system:job:list")?;
    let rows = service.list_jobs().await?;
    Ok(Envelope::ok(rows.iter().map(JobDto::from).collect()))
}
async fn create_job(
    (State(service), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        ValidatedJson<CreateJobDto>,
        CurrentUser,
    ),
) -> Result<Created<JobDto>> {
    user.require("system:job:create")?;
    let created = service
        .create_job(
            &NewJob {
                name: input.name.clone(),
                cron: input.cron.clone(),
                handler: input.handler.clone(),
                mutex: input.mutex.unwrap_or(1),
                status: input.status.unwrap_or(1),
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Created(Envelope::created(JobDto::from(&created))))
}
async fn update_job(
    (State(service), silent::extractor::Path(id), ValidatedJson(input), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        ValidatedJson<UpdateJobDto>,
        CurrentUser,
    ),
) -> Result<Envelope<JobDto>> {
    user.require("system:job:update")?;
    let updated = service
        .update_job(
            &id,
            &JobPatch {
                name: input.name.clone(),
                cron: input.cron.clone(),
                handler: input.handler.clone(),
                mutex: input.mutex,
                status: input.status,
                remark: input.remark.clone(),
            },
            &user.user_id,
        )
        .await?;
    Ok(Envelope::ok(JobDto::from(&updated)))
}
async fn delete_job(
    (State(service), silent::extractor::Path(id), user): (
        State<Arc<AuthService>>,
        silent::extractor::Path<String>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:job:delete")?;
    service.delete_job(&id, &user.user_id).await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}
async fn list_job_logs(
    (State(service), page, ValidatedQuery(query), user): (
        State<Arc<AuthService>>,
        Page,
        ValidatedQuery<JobLogQueryDto>,
        CurrentUser,
    ),
) -> Result<Envelope<PageResult<JobLogDto>>> {
    user.require("system:job:list")?;
    let result = service
        .list_job_logs(query.job_id.as_deref(), &page.0)
        .await?;
    Ok(Envelope::ok(PageResult {
        page: result.page,
        page_size: result.page_size,
        total: result.total,
        items: result.items.iter().map(JobLogDto::from).collect(),
    }))
}

// ---------- 配置中心 ----------
#[cfg(feature = "config-center")]
type ConfigCenterState = Option<Arc<crate::config_center::ConfigCenter>>;

#[cfg(feature = "config-center")]
async fn config_center_status(
    (State(service), State(center), user): (
        State<Arc<AuthService>>,
        State<ConfigCenterState>,
        CurrentUser,
    ),
) -> Result<Envelope<ConfigCenterStatusDto>> {
    user.require("system:config-center:list")?;
    let _ = service;
    match center {
        Some(center) => Ok(Envelope::ok(ConfigCenterStatusDto {
            provider: center.provider_name().to_owned(),
            version: center.version(),
            last_error: center.last_error(),
            failed: center.is_failed(),
        })),
        None => Ok(Envelope::ok(ConfigCenterStatusDto {
            provider: "none".to_owned(),
            version: 0,
            last_error: None,
            failed: false,
        })),
    }
}

#[cfg(feature = "config-center")]
async fn reload_config(
    (State(service), State(center), user): (
        State<Arc<AuthService>>,
        State<ConfigCenterState>,
        CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    user.require("system:config-center:publish")?;
    let _ = service;
    let Some(center) = center else {
        return Err(
            crate::web::error::AppError::internal(anyhow::anyhow!("配置中心未启用")).into(),
        );
    };
    let outcome = center
        .reload()
        .await
        .map_err(|e| crate::web::error::AppError::internal(anyhow::anyhow!(e.to_string())))?;
    Ok(Envelope::ok(serde_json::json!({
        "outcome": format!("{outcome:?}"),
        "version": center.version(),
    })))
}
