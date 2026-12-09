//! 管理接口：用户、角色、菜单、部门的 CRUD 与授权。挂在 `/api/system` 下。
//!
//! 权限码沿用 `system:<资源>:<动作>` 风格（见 `docs/design.md` §7.1）：
//! - 用户：`system:user:list/create/update/delete/assign/reset-password/force-logout`
//! - 角色：`system:role:list/create/update/delete/assign`
//! - 菜单：`system:menu:list/create/update/delete`
//! - 组：`system:group:list/create/update/delete`
//!
//! 授权变更（分配角色/菜单/部门、改角色）由 service 层递增 `rbac_version`，
//! 其他节点在轮询间隔内感知（§7.4）。
use super::entity::{sys_group, sys_menu, sys_role, sys_user};
use super::service::{
    AuthService, GroupPatch, MenuPatch, NewGroup, NewMenu, NewRole, NewUser, RolePatch, UserPatch,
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

/// 用户视图（不含密码哈希）。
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

/// `/api/system` 路由：用户、角色、菜单、部门管理。
pub fn routes(service: Arc<AuthService>) -> Route {
    Route::new("api")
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
                ),
        )
        .with_state(service)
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
    let (model, _roles) = service.get_user(&id).await?;
    Ok(Envelope::ok(UserDto::from(&model)))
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
