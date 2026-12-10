//! 当前登录用户：认证中间件解析令牌后写进请求扩展，handler 用 [`CurrentUser`] 提取器取。
//!
//! 权限判断在 handler 里显式写：`user.require("article:delete")?`。
//! 超级管理员（角色编码 `admin` 或权限含 `*:*:*`）放行一切。
use crate::web::error::AppError;
use silent::Request;
use silent::extractor::FromRequest;
use std::collections::BTreeSet;

/// 超级管理员的通配权限码。
pub const SUPER_PERMISSION: &str = "*:*:*";

/// 当前登录用户。由认证中间件写入请求扩展，业务代码不要自己构造（测试里可以用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentUser {
    /// 用户 ID（scru128）。
    pub user_id: String,
    /// 登录名。
    pub username: String,
    /// 显示名。
    pub nickname: Option<String>,
    /// 主组 ID（`sys_user.group_id`）。
    pub group_id: Option<String>,
    /// 角色编码集合。
    pub roles: BTreeSet<String>,
    /// 权限码集合，例如 `system:user:list`。
    pub perms: BTreeSet<String>,
    /// 数据范围：1 全部、2 自定义组、3 本组、4 本组及以下、5 仅本人。
    /// 多个角色取最宽的（数值最小）。
    pub data_scope: i8,
    /// 自定义数据范围的组集合（`data_scope = 2` 时用，来自 `sys_role_group`）。
    pub group_ids: BTreeSet<String>,
    /// 本次请求用的访问令牌明文（登出时撤销它）。不写日志。
    pub access_token: Option<String>,
}

impl CurrentUser {
    /// 是否是超级管理员。
    pub fn is_super_admin(&self) -> bool {
        self.roles.contains("admin") || self.perms.contains(SUPER_PERMISSION)
    }

    /// 是否有某个权限码。超级管理员放行一切。
    pub fn has(&self, permission: &str) -> bool {
        self.is_super_admin() || self.perms.contains(permission)
    }

    /// 要求某个权限码，没有就返回 403。handler 里写 `user.require("article:delete")?`。
    pub fn require(&self, permission: &str) -> Result<(), AppError> {
        if self.has(permission) {
            Ok(())
        } else {
            Err(AppError::Forbidden(permission.to_owned()))
        }
    }

    /// 数据范围换算成组集合：`None` 表示全部（不加过滤），
    /// `Some(集合)` 表示只看这些组，`Some(空集)` 表示仅本人（由 service 再按 `created_by` 过滤）。
    ///
    /// `data_scope = 4`（本组及以下）的子树在快照构建时已展开进 `group_ids`
    /// （见 `AuthService::build_snapshot`），这里和自定义组（2）走同一分支。
    pub fn group_filter(&self) -> Option<BTreeSet<String>> {
        match self.data_scope {
            1 => None,
            2 | 4 => Some(self.group_ids.clone()),
            3 => match &self.group_id {
                Some(group) => Some(BTreeSet::from([group.clone()])),
                None => Some(BTreeSet::new()),
            },
            // 5 仅本人。
            _ => Some(BTreeSet::new()),
        }
    }

    /// 用展开后的组集合覆盖数据范围集合（service 层展开组子树后调用）。
    pub fn with_group_ids(mut self, group_ids: BTreeSet<String>) -> Self {
        self.group_ids = group_ids;
        self
    }
}

/// 从请求扩展里取当前用户。没登录时是 401——正常情况下认证中间件已经拦在前面，
/// 走到这里说明这个 handler 没挂在需要认证的路由下，仍然按未登录处理。
#[async_trait::async_trait]
impl FromRequest for CurrentUser {
    type Rejection = AppError;

    async fn from_request(req: &mut Request) -> Result<Self, Self::Rejection> {
        req.extensions()
            .get::<CurrentUser>()
            .cloned()
            .ok_or(AppError::Unauthorized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(perms: &[&str], roles: &[&str]) -> CurrentUser {
        CurrentUser {
            user_id: "u1".to_owned(),
            username: "alice".to_owned(),
            nickname: None,
            group_id: Some("g1".to_owned()),
            roles: roles.iter().map(|s| s.to_string()).collect(),
            perms: perms.iter().map(|s| s.to_string()).collect(),
            data_scope: 5,
            group_ids: BTreeSet::new(),
            access_token: None,
        }
    }

    #[test]
    fn require_checks_permissions() {
        let u = user(&["article:list"], &[]);
        assert!(u.require("article:list").is_ok());
        let err = u.require("article:delete").unwrap_err();
        assert_eq!(err.http_status(), silent::StatusCode::FORBIDDEN);
        assert_eq!(err.business_code(), 40_301);
    }

    #[test]
    fn super_admin_passes_everything() {
        let by_perm = user(&["*:*:*"], &[]);
        assert!(by_perm.require("anything:at:all").is_ok());
        let by_role = user(&[], &["admin"]);
        assert!(by_role.require("anything:at:all").is_ok());
        assert!(by_role.is_super_admin());
    }

    #[test]
    fn group_filter_by_scope() {
        let mut u = user(&[], &[]);
        u.data_scope = 1;
        assert_eq!(u.group_filter(), None);
        u.data_scope = 3;
        assert_eq!(u.group_filter(), Some(BTreeSet::from(["g1".to_owned()])));
        u.data_scope = 5;
        assert_eq!(u.group_filter(), Some(BTreeSet::new()));
        u.data_scope = 2;
        u.group_ids = BTreeSet::from(["g2".to_owned()]);
        assert_eq!(u.group_filter(), Some(BTreeSet::from(["g2".to_owned()])));
        // 4 本组及以下：子树已在快照构建时展开进 group_ids，走同一分支。
        u.data_scope = 4;
        assert_eq!(u.group_filter(), Some(BTreeSet::from(["g2".to_owned()])));
        // with_group_ids 覆盖集合。
        let u2 = u.clone().with_group_ids(BTreeSet::from(["g3".to_owned()]));
        assert_eq!(u2.group_filter(), Some(BTreeSet::from(["g3".to_owned()])));
    }
}
