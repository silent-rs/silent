//! 认证服务：登录、刷新、登出、当前用户、权限快照、引导管理员、真实 IP。
//!
//! 登录失败处理：用户名不存在和密码错误返回同一个 401（不暴露用户名是否存在）；
//! 连续失败达到 `auth.max_failed_attempts` 后锁定 `auth.lock_duration`，
//! 锁定期间直接返回 401 并记登录日志。失败计数在窗口（`auth.failed_window`）内累计，
//! 窗口外的失败重新计数。
use super::entity::{
    rbac_version, sys_config, sys_dict_data, sys_dict_type, sys_group, sys_login_log, sys_menu,
    sys_operation_log, sys_role, sys_role_group, sys_role_menu, sys_user, sys_user_group,
    sys_user_role, sys_user_token,
};
use super::token::{TokenPair, TokenService};
use super::user::CurrentUser;
use crate::config::{AuthConfig, RbacConfig, ip_in_cidr, parse_ip_or_cidr};
use crate::web::error::{AppError, AppResult};
use chrono::NaiveDateTime;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, ExprTrait, ModelTrait,
    PaginatorTrait, QueryFilter, QueryOrder, Set,
};
use std::collections::{BTreeSet, HashMap};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;

/// 登录成功的结果：令牌对 + 当前用户快照。
#[derive(Debug, Clone)]
pub struct LoginOutcome {
    /// 令牌对（明文只在这里出现一次，之后只存哈希）。
    pub tokens: TokenPair,
    /// 当前用户。
    pub user: CurrentUser,
}

/// 请求上下文里和登录有关的信息：IP、UA、trace_id。
#[derive(Debug, Clone, Default)]
pub struct RequestContext {
    /// 真实客户端 IP（已按可信代理解析）。
    pub ip: Option<String>,
    /// User-Agent。
    pub user_agent: Option<String>,
    /// 追踪号。
    pub trace_id: Option<String>,
}

/// 一条操作日志的参数（`record_operation` 用）。
#[derive(Debug, Clone)]
pub struct OperationLogEntry {
    pub user_id: Option<String>,
    pub username: Option<String>,
    pub module: Option<String>,
    pub operation: Option<String>,
    pub method: String,
    pub path: String,
    pub ctx: RequestContext,
    pub result: String,
    pub error_message: Option<String>,
    pub duration_ms: i64,
}

/// 认证服务。进程内持有一份用户权限快照缓存，靠 `rbac_version` 失效（§7.4）。
#[derive(Clone)]
pub struct AuthService {
    db: DatabaseConnection,
    tokens: TokenService,
    auth: AuthConfig,
    /// 应用名（配置中心命名空间用）。
    app_name: String,
    /// 运行环境（配置中心 env 用）。
    app_env: String,
    rbac: RbacConfig,
    /// 可信代理：解析后的 (网络地址, 前缀)。
    trusted_proxies: Vec<(IpAddr, u32)>,
    /// 用户权限快照缓存：user_id -> (快照, 写入时刻)。
    user_cache: Arc<RwLock<HashMap<String, (CurrentUser, Instant)>>>,
    /// 本节点已知的 rbac_version。
    known_version: Arc<RwLock<Option<i64>>>,
}

impl std::fmt::Debug for AuthService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthService").finish_non_exhaustive()
    }
}

/// 创建用户参数。
#[derive(Debug, Clone)]
pub struct NewUser {
    pub username: String,
    pub password: String,
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub group_id: Option<String>,
    pub status: i8,
}
/// 更新用户参数（None 表示不改）。
#[derive(Debug, Clone, Default)]
pub struct UserPatch {
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub group_id: Option<String>,
    pub status: Option<i8>,
}
/// 创建角色参数。
#[derive(Debug, Clone)]
pub struct NewRole {
    pub name: String,
    pub code: String,
    pub sort: i32,
    pub status: i8,
    pub data_scope: i8,
    pub remark: Option<String>,
}
/// 更新角色参数（None 表示不改）。
#[derive(Debug, Clone, Default)]
pub struct RolePatch {
    pub name: Option<String>,
    pub sort: Option<i32>,
    pub status: Option<i8>,
    pub data_scope: Option<i8>,
    pub remark: Option<String>,
}
/// 创建菜单参数。
#[derive(Debug, Clone)]
pub struct NewMenu {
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
/// 更新菜单参数（None 表示不改）。
#[derive(Debug, Clone, Default)]
pub struct MenuPatch {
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
/// 创建组参数。
#[derive(Debug, Clone)]
pub struct NewGroup {
    pub parent_id: Option<String>,
    pub name: String,
    pub sort: i32,
    pub status: i8,
}
/// 更新组参数（None 表示不改）。
#[derive(Debug, Clone, Default)]
pub struct GroupPatch {
    pub parent_id: Option<String>,
    pub name: Option<String>,
    pub sort: Option<i32>,
    pub status: Option<i8>,
}
/// 创建字典类型参数。
#[derive(Debug, Clone)]
pub struct NewDictType {
    pub name: String,
    pub dict_type: String,
    pub status: i8,
    pub remark: Option<String>,
}
/// 更新字典类型参数（None 表示不改；类型编码不允许改）。
#[derive(Debug, Clone, Default)]
pub struct DictTypePatch {
    pub name: Option<String>,
    pub status: Option<i8>,
    pub remark: Option<String>,
}
/// 创建字典数据参数。
#[derive(Debug, Clone)]
pub struct NewDictData {
    pub dict_type: String,
    pub label: String,
    pub value: String,
    pub sort: i32,
    pub status: i8,
    pub remark: Option<String>,
}
/// 更新字典数据参数（None 表示不改；所属类型不允许改）。
#[derive(Debug, Clone, Default)]
pub struct DictDataPatch {
    pub label: Option<String>,
    pub value: Option<String>,
    pub sort: Option<i32>,
    pub status: Option<i8>,
    pub remark: Option<String>,
}
/// 创建参数参数。
#[derive(Debug, Clone)]
pub struct NewConfig {
    pub config_key: String,
    pub config_value: String,
    pub is_builtin: i8,
    pub remark: Option<String>,
}
/// 更新参数参数（None 表示不改；参数键不允许改）。
#[derive(Debug, Clone, Default)]
pub struct ConfigPatch {
    pub config_value: Option<String>,
    pub remark: Option<String>,
}
/// 创建定时任务参数。
#[derive(Debug, Clone)]
pub struct NewJob {
    pub name: String,
    pub cron: String,
    pub handler: String,
    /// 1 全集群一次，2 每节点一次。
    pub mutex: i8,
    /// 1 启用，0 停用。
    pub status: i8,
    pub remark: Option<String>,
}
/// 更新定时任务参数（None 表示不改）。
#[derive(Debug, Clone, Default)]
pub struct JobPatch {
    pub name: Option<String>,
    pub cron: Option<String>,
    pub handler: Option<String>,
    pub mutex: Option<i8>,
    pub status: Option<i8>,
    pub remark: Option<String>,
}
/// 校验 cron 表达式（6 段：秒 分 时 日 月 周）。解析不了返回 400。
/// 没启用 `scheduler` feature 时 cron crate 不在依赖里，只做段数粗检。
fn validate_cron(cron: &str) -> AppResult<()> {
    #[cfg(feature = "scheduler")]
    {
        use std::str::FromStr;
        cron::Schedule::from_str(cron)
            .map_err(|e| AppError::bad_request(format!("cron 表达式不合法：{e}")))?;
    }
    #[cfg(not(feature = "scheduler"))]
    {
        if cron.split_whitespace().count() != 6 {
            return Err(AppError::bad_request(
                "cron 表达式应为 6 段（秒 分 时 日 月 周），例如 \"0 0 2 * * *\"",
            ));
        }
    }
    Ok(())
}

impl AuthService {
    /// 用配置建服务。`db` 是默认连接。
    pub fn new(db: DatabaseConnection, auth: &AuthConfig, rbac: &RbacConfig) -> Self {
        Self::with_app(db, auth, rbac, "app".to_owned(), "development".to_owned())
    }

    /// 带应用名和环境建服务（配置中心命名空间用）。
    pub fn with_app(
        db: DatabaseConnection,
        auth: &AuthConfig,
        rbac: &RbacConfig,
        app_name: String,
        app_env: String,
    ) -> Self {
        let trusted_proxies = auth
            .trusted_proxies
            .iter()
            .filter_map(|text| parse_ip_or_cidr(text))
            .collect();
        let tokens = TokenService::new(
            db.clone(),
            auth.access_ttl.0,
            auth.refresh_ttl.0,
            rbac.token_cache_ttl.0,
        );
        #[cfg(feature = "jwt")]
        let tokens = if auth.jwt.enabled {
            tokens.with_jwt(auth.jwt.clone())
        } else {
            tokens
        };
        Self {
            app_name,
            app_env,
            tokens,
            db,
            auth: auth.clone(),
            rbac: rbac.clone(),
            trusted_proxies,
            user_cache: Arc::new(RwLock::new(HashMap::new())),
            known_version: Arc::new(RwLock::new(None)),
        }
    }

    /// 令牌服务。
    pub fn tokens(&self) -> &TokenService {
        &self.tokens
    }

    /// 默认数据库连接（OIDC 建用户时用）。
    pub fn db_connection(&self) -> DatabaseConnection {
        self.db.clone()
    }

    /// 认证配置。
    pub fn config(&self) -> &AuthConfig {
        &self.auth
    }

    /// 应用名（配置中心命名空间）。
    pub fn app_name(&self) -> &str {
        &self.app_name
    }

    /// 运行环境名（配置中心 env）。
    pub fn app_env(&self) -> &str {
        &self.app_env
    }

    /// 解析真实客户端 IP。
    ///
    /// 只有直连对端（`peer`）在可信代理名单里时才采信 `X-Forwarded-For` / `X-Real-IP`：
    /// 取 XFF 最左边的 IP（原始客户端），逐跳往右走，遇到第一个不在可信名单里的就是真实客户端。
    /// 名单为空时只用直连对端，转发头一律不信——否则任何人都能伪造 IP 绕过限流和审计。
    pub fn client_ip(
        &self,
        peer: Option<IpAddr>,
        forwarded_for: Option<&str>,
        real_ip: Option<&str>,
    ) -> Option<IpAddr> {
        let peer = peer?;
        if !self.is_trusted(peer) {
            return Some(peer);
        }
        if let Some(xff) = forwarded_for {
            let chain: Vec<IpAddr> = xff
                .split(',')
                .filter_map(|part| part.trim().parse::<IpAddr>().ok())
                .collect();
            if !chain.is_empty() {
                // 从最左边（原始客户端）往右：第一个不在可信名单里的就是真实客户端；
                // 全在名单里时最左边那个是真实客户端。
                for ip in &chain {
                    if !self.is_trusted(*ip) {
                        return Some(*ip);
                    }
                }
                return chain.first().copied();
            }
        }
        if let Some(real) = real_ip
            && let Ok(ip) = real.trim().parse::<IpAddr>()
        {
            return Some(ip);
        }
        Some(peer)
    }

    fn is_trusted(&self, ip: IpAddr) -> bool {
        self.trusted_proxies
            .iter()
            .any(|(network, prefix)| ip_in_cidr(ip, *network, *prefix))
    }

    /// 用户名密码登录。
    pub async fn login(
        &self,
        username: &str,
        password: &str,
        ctx: &RequestContext,
    ) -> AppResult<LoginOutcome> {
        let now = chrono::Local::now().naive_local();
        let user = sys_user::Entity::find()
            .filter(sys_user::Column::Username.eq(username.to_owned()))
            .filter(sys_user::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?;
        let Some(user) = user else {
            self.record_login(None, username, ctx, "failure", Some("用户名或密码错误"))
                .await;
            return Err(AppError::Unauthorized);
        };
        if user.status != 1 {
            self.record_login(Some(&user.id), username, ctx, "failure", Some("账号已停用"))
                .await;
            return Err(AppError::Unauthorized);
        }
        if let Some(locked_until) = user.locked_until
            && locked_until > now
        {
            self.record_login(Some(&user.id), username, ctx, "failure", Some("账号已锁定"))
                .await;
            return Err(AppError::Unauthorized);
        }
        let password_ok = verify_password(&user.password_hash, password);
        if !password_ok {
            self.record_failed_attempt(&user, now).await?;
            self.record_login(
                Some(&user.id),
                username,
                ctx,
                "failure",
                Some("用户名或密码错误"),
            )
            .await;
            return Err(AppError::Unauthorized);
        }
        // 登录成功：清零失败计数，记最后登录时间。
        let mut active: sys_user::ActiveModel = user.clone().into();
        active.failed_attempts = Set(0);
        active.locked_until = Set(None);
        active.last_failed_at = Set(None);
        active.last_login_at = Set(Some(now));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        self.record_login(Some(&user.id), username, ctx, "success", None)
            .await;
        let tokens = self
            .tokens
            .issue(&user.id, ctx.ip.as_deref(), ctx.user_agent.as_deref())
            .await?;
        let snapshot = self.load_user_snapshot(&user.id).await?;
        Ok(LoginOutcome {
            tokens,
            user: snapshot,
        })
    }

    /// 用 refresh 令牌换一对新令牌（旧 refresh 立即撤销）。
    pub async fn refresh(
        &self,
        refresh_plain: &str,
        ctx: &RequestContext,
    ) -> AppResult<Option<LoginOutcome>> {
        let Some(pair) = self
            .tokens
            .refresh(refresh_plain, ctx.ip.as_deref(), ctx.user_agent.as_deref())
            .await?
        else {
            return Ok(None);
        };
        // 从新 access 令牌反查用户，加载快照。
        let Some(info) = self
            .tokens
            .verify(&pair.access_token, super::token::KIND_ACCESS)
            .await?
        else {
            return Ok(None);
        };
        let user = self.load_user_snapshot(&info.user_id).await?;
        Ok(Some(LoginOutcome { tokens: pair, user }))
    }

    /// 登出：撤销 access 和 refresh 两个令牌，本节点缓存立即失效。
    pub async fn logout(
        &self,
        access_plain: Option<&str>,
        refresh_plain: Option<&str>,
    ) -> AppResult<()> {
        if let Some(plain) = access_plain {
            self.tokens.revoke(plain).await?;
        }
        if let Some(plain) = refresh_plain {
            self.tokens.revoke(plain).await?;
        }
        Ok(())
    }

    /// 按 access 令牌加载当前用户。令牌无效返回 `None`。
    pub async fn current_user(&self, access_plain: &str) -> AppResult<Option<CurrentUser>> {
        let Some(info) = self
            .tokens
            .verify(access_plain, super::token::KIND_ACCESS)
            .await?
        else {
            return Ok(None);
        };
        let mut user = self.load_user_snapshot(&info.user_id).await?;
        user.access_token = Some(access_plain.to_owned());
        Ok(Some(user))
    }

    /// 按已验证的 user_id 加载当前用户（Session 签名 / JWT 验签通过后用，不查令牌表）。
    /// 用户不存在或已停用返回 `None`。
    pub async fn current_user_by_id(&self, user_id: &str) -> AppResult<Option<CurrentUser>> {
        match self.load_user_snapshot(user_id).await {
            Ok(user) => Ok(Some(user)),
            Err(AppError::Unauthorized) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// 加载（或取缓存的）用户权限快照：角色、权限码、数据范围。
    pub async fn load_user_snapshot(&self, user_id: &str) -> AppResult<CurrentUser> {
        {
            let cache = self.user_cache.read().await;
            if let Some((snapshot, inserted_at)) = cache.get(user_id)
                && inserted_at.elapsed() < self.rbac.user_cache_ttl.0
            {
                return Ok(snapshot.clone());
            }
        }
        let snapshot = self.build_snapshot(user_id).await?;
        self.user_cache
            .write()
            .await
            .insert(user_id.to_owned(), (snapshot.clone(), Instant::now()));
        Ok(snapshot)
    }

    async fn build_snapshot(&self, user_id: &str) -> AppResult<CurrentUser> {
        let user = sys_user::Entity::find_by_id(user_id.to_owned())
            .filter(sys_user::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or(AppError::Unauthorized)?;
        if user.status != 1 {
            return Err(AppError::Unauthorized);
        }
        let role_ids: Vec<String> = sys_user_role::Entity::find()
            .filter(sys_user_role::Column::UserId.eq(user_id.to_owned()))
            .all(&self.db)
            .await?
            .into_iter()
            .map(|row| row.role_id)
            .collect();
        let mut roles = BTreeSet::new();
        let mut perms = BTreeSet::new();
        let mut data_scope: i8 = 5;
        let mut group_ids = BTreeSet::new();
        if !role_ids.is_empty() {
            let role_rows = sys_role::Entity::find()
                .filter(sys_role::Column::Id.is_in(role_ids.clone()))
                .filter(sys_role::Column::DeletedAt.is_null())
                .all(&self.db)
                .await?;
            for role in &role_rows {
                if role.status == 1 {
                    roles.insert(role.code.clone());
                    // 多个角色取最宽的数据范围（数值最小）。
                    if role.data_scope < data_scope {
                        data_scope = role.data_scope;
                    }
                }
            }
            let enabled_role_ids: Vec<String> = role_rows
                .iter()
                .filter(|role| role.status == 1)
                .map(|role| role.id.clone())
                .collect();
            if !enabled_role_ids.is_empty() {
                let menu_links = sys_role_menu::Entity::find()
                    .filter(sys_role_menu::Column::RoleId.is_in(enabled_role_ids.clone()))
                    .all(&self.db)
                    .await?;
                let menu_ids: Vec<String> = menu_links.into_iter().map(|row| row.menu_id).collect();
                if !menu_ids.is_empty() {
                    let menus = sys_menu::Entity::find()
                        .filter(sys_menu::Column::Id.is_in(menu_ids))
                        .filter(sys_menu::Column::DeletedAt.is_null())
                        .all(&self.db)
                        .await?;
                    for menu in menus {
                        if menu.status == 1
                            && let Some(permission) = menu.permission
                            && !permission.is_empty()
                        {
                            perms.insert(permission);
                        }
                    }
                }
                let group_links = sys_role_group::Entity::find()
                    .filter(sys_role_group::Column::RoleId.is_in(enabled_role_ids))
                    .all(&self.db)
                    .await?;
                group_ids = group_links.into_iter().map(|row| row.group_id).collect();
            }
        }
        // 用户直接所属的组（多对多）也并入数据范围集合。
        let user_groups = sys_user_group::Entity::find()
            .filter(sys_user_group::Column::UserId.eq(user_id.to_owned()))
            .all(&self.db)
            .await?;
        for link in user_groups {
            group_ids.insert(link.group_id);
        }
        // 数据范围 4（本组及以下）：把主组子树展开进集合，group_filter 直接用。
        if data_scope == 4
            && let Some(main_group) = &user.group_id
        {
            let subtree = self.expand_group_tree(main_group).await?;
            group_ids.extend(subtree);
        }
        Ok(CurrentUser {
            user_id: user.id,
            username: user.username,
            nickname: user.nickname,
            group_id: user.group_id,
            roles,
            perms,
            data_scope,
            group_ids,
            access_token: None,
        })
    }

    /// 失效某个用户的快照缓存（授权变更后本节点立即生效）。
    pub async fn invalidate_user(&self, user_id: &str) {
        self.user_cache.write().await.remove(user_id);
    }

    /// 清空全部快照和令牌缓存。`rbac_version` 变化时调用。
    pub async fn invalidate_all(&self) {
        self.user_cache.write().await.clear();
        self.tokens.clear_cache().await;
    }

    /// 比对数据库里的 `rbac_version`：变了就清缓存并返回 `true`。
    /// 中间件按 `rbac.version_poll_interval` 节流调用，不必每次请求都查库。
    pub async fn refresh_version(&self) -> AppResult<bool> {
        let current = self.current_rbac_version().await?;
        let mut known = self.known_version.write().await;
        match *known {
            None => {
                *known = Some(current);
                Ok(false)
            }
            Some(previous) if previous == current => Ok(false),
            Some(_) => {
                *known = Some(current);
                drop(known);
                self.invalidate_all().await;
                Ok(true)
            }
        }
    }

    /// 当前数据库里的 rbac 版本。表里没有行时是 0。
    pub async fn current_rbac_version(&self) -> AppResult<i64> {
        let row = rbac_version::Entity::find_by_id("rbac".to_owned())
            .one(&self.db)
            .await?;
        Ok(row.map(|row| row.version).unwrap_or(0))
    }

    /// 递增 rbac 版本。角色、菜单、授权变更后调用，其他节点在轮询间隔内感知。
    pub async fn bump_rbac_version(&self) -> AppResult<()> {
        let now = chrono::Local::now().naive_local();
        let Some(row) = rbac_version::Entity::find_by_id("rbac".to_owned())
            .one(&self.db)
            .await?
        else {
            rbac_version::ActiveModel {
                id: Set("rbac".to_owned()),
                version: Set(1),
                updated_at: Set(now),
            }
            .insert(&self.db)
            .await?;
            return Ok(());
        };
        let next = row.version + 1;
        let mut active: rbac_version::ActiveModel = row.into();
        active.version = Set(next);
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        Ok(())
    }

    /// 组子树展开：`data_scope = 4`（本组及以下）时把组集合展开成子树。
    /// 返回包含根组在内的全部后代组 ID。
    pub async fn expand_group_tree(&self, root_id: &str) -> AppResult<BTreeSet<String>> {
        let mut result = BTreeSet::from([root_id.to_owned()]);
        let mut frontier = vec![root_id.to_owned()];
        while let Some(parent) = frontier.pop() {
            let children = sys_group::Entity::find()
                .filter(sys_group::Column::ParentId.eq(parent))
                .filter(sys_group::Column::DeletedAt.is_null())
                .all(&self.db)
                .await?;
            for child in children {
                if result.insert(child.id.clone()) {
                    frontier.push(child.id);
                }
            }
        }
        Ok(result)
    }

    /// 首次启动引导：没有任何用户时创建默认管理员，随机密码只打印一次（日志）。
    ///
    /// 返回是否创建了管理员。已有用户时什么都不做。
    /// 并发下两个节点同时启动可能都看到空表——靠 `username` 唯一索引兜底，
    /// 插入失败时重新查一次，有了就当已引导。
    pub async fn bootstrap_admin(&self) -> AppResult<bool> {
        if !self.auth.bootstrap_admin {
            return Ok(false);
        }
        let existing = sys_user::Entity::find()
            .filter(sys_user::Column::DeletedAt.is_null())
            .paginate(&self.db, 1)
            .num_items()
            .await?;
        if existing > 0 {
            return Ok(false);
        }
        let password = random_password();
        let hash = make_password(password.clone()).map_err(AppError::internal)?;
        let now = chrono::Local::now().naive_local();
        let admin_id = scru128::new_string();
        let inserted = sys_user::ActiveModel {
            id: Set(admin_id.clone()),
            group_id: Set(None),
            username: Set(self.auth.bootstrap_username.clone()),
            nickname: Set(Some("管理员".to_owned())),
            email: Set(None),
            phone: Set(None),
            password_hash: Set(hash),
            status: Set(1),
            last_login_at: Set(None),
            failed_attempts: Set(0),
            locked_until: Set(None),
            last_failed_at: Set(None),
            created_by: Set(None),
            updated_by: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(&self.db)
        .await;
        match inserted {
            Ok(_) => {}
            Err(_) => {
                // 唯一键冲突：另一个节点已经建好了。
                let count = sys_user::Entity::find()
                    .filter(sys_user::Column::DeletedAt.is_null())
                    .paginate(&self.db, 1)
                    .num_items()
                    .await?;
                if count > 0 {
                    return Ok(false);
                }
                return Err(AppError::internal(anyhow::anyhow!(
                    "引导管理员失败：插入后仍无用户"
                )));
            }
        }
        // 给管理员分配 admin 角色（不存在时建一个超级管理员角色并授全部菜单）。
        self.ensure_super_admin_role(&admin_id, now).await?;
        tracing::warn!(
            username = %self.auth.bootstrap_username,
            password = %password,
            "已创建默认管理员，随机密码只打印这一次，请登录后立即修改"
        );
        eprintln!(
            "已创建默认管理员：用户名 {}，随机密码 {}（只打印这一次，请登录后立即修改）",
            self.auth.bootstrap_username, password
        );
        Ok(true)
    }

    async fn ensure_super_admin_role(&self, user_id: &str, now: NaiveDateTime) -> AppResult<()> {
        let role = sys_role::Entity::find()
            .filter(sys_role::Column::Code.eq("admin".to_owned()))
            .filter(sys_role::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?;
        let role_id = match role {
            Some(role) => role.id,
            None => {
                let role_id = scru128::new_string();
                sys_role::ActiveModel {
                    id: Set(role_id.clone()),
                    name: Set("超级管理员".to_owned()),
                    code: Set("admin".to_owned()),
                    sort: Set(0),
                    status: Set(1),
                    data_scope: Set(1),
                    remark: Set(Some("框架引导创建".to_owned())),
                    created_by: Set(None),
                    updated_by: Set(None),
                    created_at: Set(now),
                    updated_at: Set(now),
                    deleted_at: Set(None),
                }
                .insert(&self.db)
                .await?;
                role_id
            }
        };
        let _ = sys_user_role::ActiveModel {
            user_id: Set(user_id.to_owned()),
            role_id: Set(role_id),
        }
        .insert(&self.db)
        .await;
        Ok(())
    }

    async fn record_failed_attempt(
        &self,
        user: &sys_user::Model,
        now: NaiveDateTime,
    ) -> AppResult<()> {
        let window_start = now
            - chrono::Duration::from_std(self.auth.failed_window.0).map_err(AppError::internal)?;
        let attempts = match user.last_failed_at {
            Some(last) if last >= window_start => user.failed_attempts + 1,
            _ => 1,
        };
        let locked_until = if attempts >= self.auth.max_failed_attempts as i32 {
            Some(
                now + chrono::Duration::from_std(self.auth.lock_duration.0)
                    .map_err(AppError::internal)?,
            )
        } else {
            None
        };
        let mut active: sys_user::ActiveModel = user.clone().into();
        active.failed_attempts = Set(attempts);
        active.last_failed_at = Set(Some(now));
        active.locked_until = Set(locked_until);
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        Ok(())
    }

    async fn record_login(
        &self,
        user_id: Option<&str>,
        username: &str,
        ctx: &RequestContext,
        result: &str,
        error: Option<&str>,
    ) {
        let now = chrono::Local::now().naive_local();
        let inserted = sys_login_log::ActiveModel {
            id: Set(scru128::new_string()),
            user_id: Set(user_id.map(str::to_owned)),
            username: Set(Some(username.to_owned())),
            ip: Set(ctx.ip.clone()),
            user_agent: Set(ctx.user_agent.clone()),
            trace_id: Set(ctx.trace_id.clone()),
            result: Set(result.to_owned()),
            error_message: Set(error.map(str::to_owned)),
            created_at: Set(now),
        }
        .insert(&self.db)
        .await;
        if let Err(e) = inserted {
            tracing::warn!(error = %e, "写登录日志失败");
        }
    }

    /// 记录一条操作日志（写操作审计）。失败只记警告，不影响主流程。
    pub async fn record_operation(&self, entry: &OperationLogEntry) {
        let now = chrono::Local::now().naive_local();
        let inserted = sys_operation_log::ActiveModel {
            id: Set(scru128::new_string()),
            user_id: Set(entry.user_id.clone()),
            username: Set(entry.username.clone()),
            module: Set(entry.module.clone()),
            operation: Set(entry.operation.clone()),
            method: Set(Some(entry.method.clone())),
            path: Set(Some(entry.path.clone())),
            ip: Set(entry.ctx.ip.clone()),
            user_agent: Set(entry.ctx.user_agent.clone()),
            trace_id: Set(entry.ctx.trace_id.clone()),
            result: Set(entry.result.clone()),
            error_message: Set(entry.error_message.clone()),
            duration_ms: Set(Some(entry.duration_ms)),
            created_at: Set(now),
        }
        .insert(&self.db)
        .await;
        if let Err(e) = inserted {
            tracing::warn!(error = %e, "写操作日志失败");
        }
    }

    // ---------- 管理 API（用户 / 角色 / 菜单 / 部门） ----------
    //
    // 授权变更（分配角色、分配菜单、改数据范围）后统一递增 rbac_version，
    // 其他节点在轮询间隔内感知并清缓存（§7.4）。本节点立即失效相关用户快照。

    /// 用户列表（分页 + 关键字搜索）。返回 (总数, 当前页用户, 每人的角色编码)。
    pub async fn list_users(
        &self,
        keyword: Option<&str>,
        page: &crate::web::pagination::PageQuery,
    ) -> AppResult<crate::web::pagination::PageResult<sys_user::Model>> {
        let mut select = sys_user::Entity::find().filter(sys_user::Column::DeletedAt.is_null());
        if let Some(kw) = keyword.filter(|s| !s.is_empty()) {
            select = select.filter(
                sys_user::Column::Username
                    .contains(kw)
                    .or(sys_user::Column::Nickname.contains(kw))
                    .or(sys_user::Column::Email.contains(kw)),
            );
        }
        let select = select.order_by_desc(sys_user::Column::CreatedAt);
        crate::web::pagination::paginate(&self.db, select, page, |m| m)
            .await
            .map_err(AppError::from)
    }

    /// 用户详情（含角色编码列表）。
    pub async fn get_user(&self, user_id: &str) -> AppResult<(sys_user::Model, Vec<String>)> {
        let user = sys_user::Entity::find_by_id(user_id.to_owned())
            .filter(sys_user::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("用户"))?;
        let roles = self.role_codes_of_user(&user.id).await?;
        Ok((user, roles))
    }

    async fn role_codes_of_user(&self, user_id: &str) -> AppResult<Vec<String>> {
        let links = sys_user_role::Entity::find()
            .filter(sys_user_role::Column::UserId.eq(user_id.to_owned()))
            .all(&self.db)
            .await?;
        if links.is_empty() {
            return Ok(Vec::new());
        }
        let role_ids: Vec<String> = links.into_iter().map(|l| l.role_id).collect();
        let roles = sys_role::Entity::find()
            .filter(sys_role::Column::Id.is_in(role_ids))
            .filter(sys_role::Column::DeletedAt.is_null())
            .all(&self.db)
            .await?;
        Ok(roles.into_iter().map(|r| r.code).collect())
    }

    /// 创建用户。用户名重复返回 409。密码用 argon2 哈希。
    pub async fn create_user(&self, input: &NewUser, operator: &str) -> AppResult<sys_user::Model> {
        let username = &input.username;
        let existing = sys_user::Entity::find()
            .filter(sys_user::Column::Username.eq(username.to_owned()))
            .filter(sys_user::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?;
        if existing.is_some() {
            return Err(AppError::conflict("用户名已存在"));
        }
        let hash = make_password(input.password.clone()).map_err(AppError::internal)?;
        let now = chrono::Local::now().naive_local();
        let model = sys_user::ActiveModel {
            id: Set(scru128::new_string()),
            group_id: Set(input.group_id.clone()),
            username: Set(username.clone()),
            nickname: Set(input.nickname.clone()),
            email: Set(input.email.clone()),
            phone: Set(input.phone.clone()),
            password_hash: Set(hash),
            status: Set(input.status),
            last_login_at: Set(None),
            failed_attempts: Set(0),
            locked_until: Set(None),
            last_failed_at: Set(None),
            created_by: Set(Some(operator.to_owned())),
            updated_by: Set(Some(operator.to_owned())),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(&self.db)
        .await?;
        Ok(model)
    }

    /// 更新用户资料（不含密码和角色）。用户名不允许改。
    pub async fn update_user(
        &self,
        user_id: &str,
        patch: &UserPatch,
        operator: &str,
    ) -> AppResult<sys_user::Model> {
        let user = sys_user::Entity::find_by_id(user_id.to_owned())
            .filter(sys_user::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("用户"))?;
        let mut active: sys_user::ActiveModel = user.into();
        if let Some(v) = &patch.nickname {
            active.nickname = Set(Some(v.clone()));
        }
        if let Some(v) = &patch.email {
            active.email = Set(Some(v.clone()));
        }
        if let Some(v) = &patch.phone {
            active.phone = Set(Some(v.clone()));
        }
        if let Some(v) = &patch.group_id {
            active.group_id = Set(Some(v.clone()));
        }
        if let Some(v) = patch.status {
            active.status = Set(v);
        }
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(chrono::Local::now().naive_local());
        let updated = active.update(&self.db).await?;
        self.invalidate_user(user_id).await;
        Ok(updated)
    }

    /// 软删除用户，并撤销其全部令牌。
    pub async fn delete_user(&self, user_id: &str, operator: &str) -> AppResult<()> {
        let user = sys_user::Entity::find_by_id(user_id.to_owned())
            .filter(sys_user::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("用户"))?;
        let mut active: sys_user::ActiveModel = user.into();
        let now = chrono::Local::now().naive_local();
        active.deleted_at = Set(Some(now));
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        self.tokens.revoke_all_for_user(user_id).await?;
        self.invalidate_user(user_id).await;
        Ok(())
    }

    /// 给用户分配角色（全量替换）。授权变更，递增 rbac_version。
    pub async fn assign_roles_to_user(
        &self,
        user_id: &str,
        role_codes: &[String],
    ) -> AppResult<()> {
        let user = sys_user::Entity::find_by_id(user_id.to_owned())
            .filter(sys_user::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("用户"))?;
        let _ = user;
        // 校验角色编码都存在。
        let mut role_ids = Vec::new();
        if !role_codes.is_empty() {
            let roles = sys_role::Entity::find()
                .filter(sys_role::Column::Code.is_in(role_codes.iter().cloned()))
                .filter(sys_role::Column::DeletedAt.is_null())
                .all(&self.db)
                .await?;
            if roles.len() != role_codes.len() {
                return Err(AppError::bad_request("存在不存在的角色编码"));
            }
            role_ids = roles.into_iter().map(|r| r.id).collect();
        }
        // 全量替换：先删旧关联，再插新关联。
        let old = sys_user_role::Entity::find()
            .filter(sys_user_role::Column::UserId.eq(user_id.to_owned()))
            .all(&self.db)
            .await?;
        for link in old {
            link.delete(&self.db).await?;
        }
        for role_id in role_ids {
            sys_user_role::ActiveModel {
                user_id: Set(user_id.to_owned()),
                role_id: Set(role_id),
            }
            .insert(&self.db)
            .await?;
        }
        self.invalidate_user(user_id).await;
        self.bump_rbac_version().await?;
        Ok(())
    }

    /// 重置用户密码，并撤销其全部令牌（强制重新登录）。
    pub async fn reset_password(&self, user_id: &str, new_password: &str) -> AppResult<()> {
        let user = sys_user::Entity::find_by_id(user_id.to_owned())
            .filter(sys_user::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("用户"))?;
        let hash = make_password(new_password.to_owned()).map_err(AppError::internal)?;
        let mut active: sys_user::ActiveModel = user.into();
        active.password_hash = Set(hash);
        active.failed_attempts = Set(0);
        active.locked_until = Set(None);
        active.updated_at = Set(chrono::Local::now().naive_local());
        active.update(&self.db).await?;
        self.tokens.revoke_all_for_user(user_id).await?;
        self.bump_rbac_version().await?;
        Ok(())
    }

    /// 强制下线：撤销用户全部令牌，并递增 rbac_version（让已签发的 Session/JWT 立即失效）。
    pub async fn force_logout(&self, user_id: &str) -> AppResult<()> {
        let exists = sys_user::Entity::find_by_id(user_id.to_owned())
            .filter(sys_user::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?;
        if exists.is_none() {
            return Err(AppError::not_found("用户"));
        }
        self.tokens.revoke_all_for_user(user_id).await?;
        self.bump_rbac_version().await?;
        Ok(())
    }

    /// 角色列表（全部，未删除，按 sort 升序）。
    pub async fn list_roles(&self) -> AppResult<Vec<sys_role::Model>> {
        use sea_orm::QueryOrder;
        let roles = sys_role::Entity::find()
            .filter(sys_role::Column::DeletedAt.is_null())
            .order_by_asc(sys_role::Column::Sort)
            .all(&self.db)
            .await?;
        Ok(roles)
    }

    /// 角色详情（含已分配的菜单 ID 和组 ID，供分配弹窗回显）。
    pub async fn get_role(
        &self,
        role_id: &str,
    ) -> AppResult<(sys_role::Model, Vec<String>, Vec<String>)> {
        let role = sys_role::Entity::find_by_id(role_id.to_owned())
            .filter(sys_role::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("角色"))?;
        let menu_links = sys_role_menu::Entity::find()
            .filter(sys_role_menu::Column::RoleId.eq(role_id.to_owned()))
            .all(&self.db)
            .await?;
        let menu_ids: Vec<String> = menu_links.into_iter().map(|l| l.menu_id).collect();
        let group_links = sys_role_group::Entity::find()
            .filter(sys_role_group::Column::RoleId.eq(role_id.to_owned()))
            .all(&self.db)
            .await?;
        let group_ids: Vec<String> = group_links.into_iter().map(|l| l.group_id).collect();
        Ok((role, menu_ids, group_ids))
    }

    /// 创建角色。编码重复返回 409。
    pub async fn create_role(&self, input: &NewRole, operator: &str) -> AppResult<sys_role::Model> {
        let existing = sys_role::Entity::find()
            .filter(sys_role::Column::Code.eq(input.code.clone()))
            .filter(sys_role::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?;
        if existing.is_some() {
            return Err(AppError::conflict("角色编码已存在"));
        }
        let now = chrono::Local::now().naive_local();
        let model = sys_role::ActiveModel {
            id: Set(scru128::new_string()),
            name: Set(input.name.clone()),
            code: Set(input.code.clone()),
            sort: Set(input.sort),
            status: Set(input.status),
            data_scope: Set(input.data_scope),
            remark: Set(input.remark.clone()),
            created_by: Set(Some(operator.to_owned())),
            updated_by: Set(Some(operator.to_owned())),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(&self.db)
        .await?;
        Ok(model)
    }

    /// 更新角色。编码不允许改。
    pub async fn update_role(
        &self,
        role_id: &str,
        patch: &RolePatch,
        operator: &str,
    ) -> AppResult<sys_role::Model> {
        let role = sys_role::Entity::find_by_id(role_id.to_owned())
            .filter(sys_role::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("角色"))?;
        let mut active: sys_role::ActiveModel = role.into();
        if let Some(v) = &patch.name {
            active.name = Set(v.clone());
        }
        if let Some(v) = patch.sort {
            active.sort = Set(v);
        }
        if let Some(v) = patch.status {
            active.status = Set(v);
        }
        if let Some(v) = patch.data_scope {
            active.data_scope = Set(v);
        }
        if let Some(v) = &patch.remark {
            active.remark = Set(Some(v.clone()));
        }
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(chrono::Local::now().naive_local());
        let updated = active.update(&self.db).await?;
        self.bump_rbac_version().await?;
        Ok(updated)
    }

    /// 软删除角色，并清理其用户关联。
    pub async fn delete_role(&self, role_id: &str, operator: &str) -> AppResult<()> {
        let role = sys_role::Entity::find_by_id(role_id.to_owned())
            .filter(sys_role::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("角色"))?;
        let mut active: sys_role::ActiveModel = role.into();
        let now = chrono::Local::now().naive_local();
        active.deleted_at = Set(Some(now));
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        let links = sys_user_role::Entity::find()
            .filter(sys_user_role::Column::RoleId.eq(role_id.to_owned()))
            .all(&self.db)
            .await?;
        for link in links {
            link.delete(&self.db).await?;
        }
        self.bump_rbac_version().await?;
        Ok(())
    }

    /// 给角色分配菜单（全量替换，含权限码来源）。递增 rbac_version。
    pub async fn assign_menus_to_role(&self, role_id: &str, menu_ids: &[String]) -> AppResult<()> {
        let role = sys_role::Entity::find_by_id(role_id.to_owned())
            .filter(sys_role::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("角色"))?;
        let _ = role;
        let old = sys_role_menu::Entity::find()
            .filter(sys_role_menu::Column::RoleId.eq(role_id.to_owned()))
            .all(&self.db)
            .await?;
        for link in old {
            link.delete(&self.db).await?;
        }
        for menu_id in menu_ids {
            sys_role_menu::ActiveModel {
                role_id: Set(role_id.to_owned()),
                menu_id: Set(menu_id.clone()),
            }
            .insert(&self.db)
            .await?;
        }
        self.bump_rbac_version().await?;
        Ok(())
    }

    /// 给角色分配自定义数据范围组（全量替换）。递增 rbac_version。
    pub async fn assign_groups_to_role(
        &self,
        role_id: &str,
        group_ids: &[String],
    ) -> AppResult<()> {
        let role = sys_role::Entity::find_by_id(role_id.to_owned())
            .filter(sys_role::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("角色"))?;
        let _ = role;
        let old = sys_role_group::Entity::find()
            .filter(sys_role_group::Column::RoleId.eq(role_id.to_owned()))
            .all(&self.db)
            .await?;
        for link in old {
            link.delete(&self.db).await?;
        }
        for group_id in group_ids {
            sys_role_group::ActiveModel {
                role_id: Set(role_id.to_owned()),
                group_id: Set(group_id.clone()),
            }
            .insert(&self.db)
            .await?;
        }
        self.bump_rbac_version().await?;
        Ok(())
    }

    /// 菜单列表（全部，未删除，按 sort 升序；前端自行组树）。
    pub async fn list_menus(&self) -> AppResult<Vec<sys_menu::Model>> {
        use sea_orm::QueryOrder;
        let menus = sys_menu::Entity::find()
            .filter(sys_menu::Column::DeletedAt.is_null())
            .order_by_asc(sys_menu::Column::Sort)
            .all(&self.db)
            .await?;
        Ok(menus)
    }

    /// 创建菜单。
    pub async fn create_menu(&self, input: &NewMenu, operator: &str) -> AppResult<sys_menu::Model> {
        let now = chrono::Local::now().naive_local();
        let model = sys_menu::ActiveModel {
            id: Set(scru128::new_string()),
            parent_id: Set(input.parent_id.clone()),
            name: Set(input.name.clone()),
            menu_type: Set(input.menu_type.clone()),
            path: Set(input.path.clone()),
            component: Set(input.component.clone()),
            permission: Set(input.permission.clone()),
            icon: Set(input.icon.clone()),
            sort: Set(input.sort),
            visible: Set(input.visible),
            status: Set(input.status),
            created_by: Set(Some(operator.to_owned())),
            updated_by: Set(Some(operator.to_owned())),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(&self.db)
        .await?;
        self.bump_rbac_version().await?;
        Ok(model)
    }

    /// 更新菜单。
    pub async fn update_menu(
        &self,
        menu_id: &str,
        patch: &MenuPatch,
        operator: &str,
    ) -> AppResult<sys_menu::Model> {
        let menu = sys_menu::Entity::find_by_id(menu_id.to_owned())
            .filter(sys_menu::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("菜单"))?;
        let mut active: sys_menu::ActiveModel = menu.into();
        if let Some(v) = &patch.parent_id {
            active.parent_id = Set(Some(v.clone()));
        }
        if let Some(v) = &patch.name {
            active.name = Set(v.clone());
        }
        if let Some(v) = &patch.menu_type {
            active.menu_type = Set(v.clone());
        }
        if let Some(v) = &patch.path {
            active.path = Set(Some(v.clone()));
        }
        if let Some(v) = &patch.component {
            active.component = Set(Some(v.clone()));
        }
        if let Some(v) = &patch.permission {
            active.permission = Set(Some(v.clone()));
        }
        if let Some(v) = &patch.icon {
            active.icon = Set(Some(v.clone()));
        }
        if let Some(v) = patch.sort {
            active.sort = Set(v);
        }
        if let Some(v) = patch.visible {
            active.visible = Set(v);
        }
        if let Some(v) = patch.status {
            active.status = Set(v);
        }
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(chrono::Local::now().naive_local());
        let updated = active.update(&self.db).await?;
        self.bump_rbac_version().await?;
        Ok(updated)
    }

    /// 软删除菜单。
    pub async fn delete_menu(&self, menu_id: &str, operator: &str) -> AppResult<()> {
        let menu = sys_menu::Entity::find_by_id(menu_id.to_owned())
            .filter(sys_menu::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("菜单"))?;
        let mut active: sys_menu::ActiveModel = menu.into();
        let now = chrono::Local::now().naive_local();
        active.deleted_at = Set(Some(now));
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        self.bump_rbac_version().await?;
        Ok(())
    }

    /// 组列表（全部，未删除，按 sort 升序；前端自行组树）。
    pub async fn list_groups(&self) -> AppResult<Vec<sys_group::Model>> {
        use sea_orm::QueryOrder;
        let groups = sys_group::Entity::find()
            .filter(sys_group::Column::DeletedAt.is_null())
            .order_by_asc(sys_group::Column::Sort)
            .all(&self.db)
            .await?;
        Ok(groups)
    }

    /// 创建组。
    pub async fn create_group(
        &self,
        input: &NewGroup,
        operator: &str,
    ) -> AppResult<sys_group::Model> {
        let now = chrono::Local::now().naive_local();
        let model = sys_group::ActiveModel {
            id: Set(scru128::new_string()),
            parent_id: Set(input.parent_id.clone()),
            name: Set(input.name.clone()),
            sort: Set(input.sort),
            status: Set(input.status),
            created_by: Set(Some(operator.to_owned())),
            updated_by: Set(Some(operator.to_owned())),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(&self.db)
        .await?;
        Ok(model)
    }

    /// 更新组。
    pub async fn update_group(
        &self,
        group_id: &str,
        patch: &GroupPatch,
        operator: &str,
    ) -> AppResult<sys_group::Model> {
        let group = sys_group::Entity::find_by_id(group_id.to_owned())
            .filter(sys_group::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("组"))?;
        let mut active: sys_group::ActiveModel = group.into();
        if let Some(v) = &patch.parent_id {
            active.parent_id = Set(Some(v.clone()));
        }
        if let Some(v) = &patch.name {
            active.name = Set(v.clone());
        }
        if let Some(v) = patch.sort {
            active.sort = Set(v);
        }
        if let Some(v) = patch.status {
            active.status = Set(v);
        }
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(chrono::Local::now().naive_local());
        Ok(active.update(&self.db).await?)
    }

    /// 软删除组。
    pub async fn delete_group(&self, group_id: &str, operator: &str) -> AppResult<()> {
        let group = sys_group::Entity::find_by_id(group_id.to_owned())
            .filter(sys_group::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("组"))?;
        let mut active: sys_group::ActiveModel = group.into();
        let now = chrono::Local::now().naive_local();
        active.deleted_at = Set(Some(now));
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        Ok(())
    }

    // ---------- 字典 ----------

    /// 字典类型列表（全部，未删除，按创建时间升序）。
    pub async fn list_dict_types(&self) -> AppResult<Vec<sys_dict_type::Model>> {
        use sea_orm::QueryOrder;
        let types = sys_dict_type::Entity::find()
            .filter(sys_dict_type::Column::DeletedAt.is_null())
            .order_by_asc(sys_dict_type::Column::CreatedAt)
            .all(&self.db)
            .await?;
        Ok(types)
    }

    /// 创建字典类型。类型编码重复返回 409。
    pub async fn create_dict_type(
        &self,
        input: &NewDictType,
        operator: &str,
    ) -> AppResult<sys_dict_type::Model> {
        let existing = sys_dict_type::Entity::find()
            .filter(sys_dict_type::Column::DictType.eq(input.dict_type.clone()))
            .filter(sys_dict_type::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?;
        if existing.is_some() {
            return Err(AppError::conflict("字典类型编码已存在"));
        }
        let now = chrono::Local::now().naive_local();
        let model = sys_dict_type::ActiveModel {
            id: Set(scru128::new_string()),
            name: Set(input.name.clone()),
            dict_type: Set(input.dict_type.clone()),
            status: Set(input.status),
            remark: Set(input.remark.clone()),
            created_by: Set(Some(operator.to_owned())),
            updated_by: Set(Some(operator.to_owned())),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(&self.db)
        .await?;
        Ok(model)
    }

    /// 更新字典类型。类型编码不允许改。
    pub async fn update_dict_type(
        &self,
        dict_type_id: &str,
        patch: &DictTypePatch,
        operator: &str,
    ) -> AppResult<sys_dict_type::Model> {
        let row = sys_dict_type::Entity::find_by_id(dict_type_id.to_owned())
            .filter(sys_dict_type::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("字典类型"))?;
        let mut active: sys_dict_type::ActiveModel = row.into();
        if let Some(v) = &patch.name {
            active.name = Set(v.clone());
        }
        if let Some(v) = patch.status {
            active.status = Set(v);
        }
        if let Some(v) = &patch.remark {
            active.remark = Set(Some(v.clone()));
        }
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(chrono::Local::now().naive_local());
        Ok(active.update(&self.db).await?)
    }

    /// 软删除字典类型，并清理其字典数据。
    pub async fn delete_dict_type(&self, dict_type_id: &str, operator: &str) -> AppResult<()> {
        let row = sys_dict_type::Entity::find_by_id(dict_type_id.to_owned())
            .filter(sys_dict_type::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("字典类型"))?;
        let dict_type = row.dict_type.clone();
        let mut active: sys_dict_type::ActiveModel = row.into();
        let now = chrono::Local::now().naive_local();
        active.deleted_at = Set(Some(now));
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        let data_rows = sys_dict_data::Entity::find()
            .filter(sys_dict_data::Column::DictType.eq(dict_type))
            .filter(sys_dict_data::Column::DeletedAt.is_null())
            .all(&self.db)
            .await?;
        for data in data_rows {
            let mut data_active: sys_dict_data::ActiveModel = data.into();
            data_active.deleted_at = Set(Some(now));
            data_active.updated_by = Set(Some(operator.to_owned()));
            data_active.updated_at = Set(now);
            data_active.update(&self.db).await?;
        }
        Ok(())
    }

    /// 某个字典类型下的数据项（按 sort 升序）。
    pub async fn list_dict_data(&self, dict_type: &str) -> AppResult<Vec<sys_dict_data::Model>> {
        use sea_orm::QueryOrder;
        let rows = sys_dict_data::Entity::find()
            .filter(sys_dict_data::Column::DictType.eq(dict_type.to_owned()))
            .filter(sys_dict_data::Column::DeletedAt.is_null())
            .order_by_asc(sys_dict_data::Column::Sort)
            .all(&self.db)
            .await?;
        Ok(rows)
    }

    /// 创建字典数据。所属字典类型不存在时返回 400。
    pub async fn create_dict_data(
        &self,
        input: &NewDictData,
        operator: &str,
    ) -> AppResult<sys_dict_data::Model> {
        let parent = sys_dict_type::Entity::find()
            .filter(sys_dict_type::Column::DictType.eq(input.dict_type.clone()))
            .filter(sys_dict_type::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?;
        if parent.is_none() {
            return Err(AppError::bad_request("字典类型不存在"));
        }
        let now = chrono::Local::now().naive_local();
        let model = sys_dict_data::ActiveModel {
            id: Set(scru128::new_string()),
            dict_type: Set(input.dict_type.clone()),
            label: Set(input.label.clone()),
            value: Set(input.value.clone()),
            sort: Set(input.sort),
            status: Set(input.status),
            remark: Set(input.remark.clone()),
            created_by: Set(Some(operator.to_owned())),
            updated_by: Set(Some(operator.to_owned())),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(&self.db)
        .await?;
        Ok(model)
    }

    /// 更新字典数据。所属类型不允许改。
    pub async fn update_dict_data(
        &self,
        dict_data_id: &str,
        patch: &DictDataPatch,
        operator: &str,
    ) -> AppResult<sys_dict_data::Model> {
        let row = sys_dict_data::Entity::find_by_id(dict_data_id.to_owned())
            .filter(sys_dict_data::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("字典数据"))?;
        let mut active: sys_dict_data::ActiveModel = row.into();
        if let Some(v) = &patch.label {
            active.label = Set(v.clone());
        }
        if let Some(v) = &patch.value {
            active.value = Set(v.clone());
        }
        if let Some(v) = patch.sort {
            active.sort = Set(v);
        }
        if let Some(v) = patch.status {
            active.status = Set(v);
        }
        if let Some(v) = &patch.remark {
            active.remark = Set(Some(v.clone()));
        }
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(chrono::Local::now().naive_local());
        Ok(active.update(&self.db).await?)
    }

    /// 软删除字典数据。
    pub async fn delete_dict_data(&self, dict_data_id: &str, operator: &str) -> AppResult<()> {
        let row = sys_dict_data::Entity::find_by_id(dict_data_id.to_owned())
            .filter(sys_dict_data::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("字典数据"))?;
        let mut active: sys_dict_data::ActiveModel = row.into();
        let now = chrono::Local::now().naive_local();
        active.deleted_at = Set(Some(now));
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        Ok(())
    }

    // ---------- 参数 ----------

    /// 参数列表（全部，未删除，按创建时间升序）。
    pub async fn list_configs(&self) -> AppResult<Vec<sys_config::Model>> {
        use sea_orm::QueryOrder;
        let rows = sys_config::Entity::find()
            .filter(sys_config::Column::DeletedAt.is_null())
            .order_by_asc(sys_config::Column::CreatedAt)
            .all(&self.db)
            .await?;
        Ok(rows)
    }

    /// 创建参数。参数键重复返回 409。
    pub async fn create_config(
        &self,
        input: &NewConfig,
        operator: &str,
    ) -> AppResult<sys_config::Model> {
        let existing = sys_config::Entity::find()
            .filter(sys_config::Column::ConfigKey.eq(input.config_key.clone()))
            .filter(sys_config::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?;
        if existing.is_some() {
            return Err(AppError::conflict("参数键已存在"));
        }
        let now = chrono::Local::now().naive_local();
        let model = sys_config::ActiveModel {
            id: Set(scru128::new_string()),
            config_key: Set(input.config_key.clone()),
            config_value: Set(input.config_value.clone()),
            is_builtin: Set(input.is_builtin),
            remark: Set(input.remark.clone()),
            created_by: Set(Some(operator.to_owned())),
            updated_by: Set(Some(operator.to_owned())),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(&self.db)
        .await?;
        Ok(model)
    }

    /// 更新参数。参数键不允许改。
    pub async fn update_config(
        &self,
        config_id: &str,
        patch: &ConfigPatch,
        operator: &str,
    ) -> AppResult<sys_config::Model> {
        let row = sys_config::Entity::find_by_id(config_id.to_owned())
            .filter(sys_config::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("参数"))?;
        let mut active: sys_config::ActiveModel = row.into();
        if let Some(v) = &patch.config_value {
            active.config_value = Set(v.clone());
        }
        if let Some(v) = &patch.remark {
            active.remark = Set(Some(v.clone()));
        }
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(chrono::Local::now().naive_local());
        Ok(active.update(&self.db).await?)
    }

    /// 软删除参数。
    pub async fn delete_config(&self, config_id: &str, operator: &str) -> AppResult<()> {
        let row = sys_config::Entity::find_by_id(config_id.to_owned())
            .filter(sys_config::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("参数"))?;
        let mut active: sys_config::ActiveModel = row.into();
        let now = chrono::Local::now().naive_local();
        active.deleted_at = Set(Some(now));
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        Ok(())
    }

    // ---------- 日志查询（只读） ----------

    /// 操作日志列表（分页，按时间倒序；关键字匹配用户名/模块/路径）。
    pub async fn list_operation_logs(
        &self,
        keyword: Option<&str>,
        page: &crate::web::pagination::PageQuery,
    ) -> AppResult<crate::web::pagination::PageResult<sys_operation_log::Model>> {
        let mut select = sys_operation_log::Entity::find();
        if let Some(kw) = keyword.filter(|s| !s.is_empty()) {
            select = select.filter(
                sys_operation_log::Column::Username
                    .contains(kw)
                    .or(sys_operation_log::Column::Module.contains(kw))
                    .or(sys_operation_log::Column::Path.contains(kw)),
            );
        }
        let select = select.order_by_desc(sys_operation_log::Column::CreatedAt);
        crate::web::pagination::paginate(&self.db, select, page, |m| m)
            .await
            .map_err(AppError::from)
    }

    /// 登录日志列表（分页，按时间倒序；关键字匹配用户名）。
    pub async fn list_login_logs(
        &self,
        keyword: Option<&str>,
        page: &crate::web::pagination::PageQuery,
    ) -> AppResult<crate::web::pagination::PageResult<sys_login_log::Model>> {
        let mut select = sys_login_log::Entity::find();
        if let Some(kw) = keyword.filter(|s| !s.is_empty()) {
            select = select.filter(sys_login_log::Column::Username.contains(kw));
        }
        let select = select.order_by_desc(sys_login_log::Column::CreatedAt);
        crate::web::pagination::paginate(&self.db, select, page, |m| m)
            .await
            .map_err(AppError::from)
    }

    // ---------- 在线用户 ----------

    /// 在线用户列表：未撤销、未过期的 access 令牌，按用户聚合（取最近一次登录的 IP/UA）。
    /// 返回 (令牌行, 用户名)；用户名查不到时为空串。
    pub async fn list_online_users(&self) -> AppResult<Vec<(sys_user_token::Model, String)>> {
        let now = chrono::Local::now().naive_local();
        let rows = sys_user_token::Entity::find()
            .filter(sys_user_token::Column::Kind.eq("access"))
            .filter(sys_user_token::Column::RevokedAt.is_null())
            .filter(sys_user_token::Column::ExpiresAt.gt(now))
            .order_by_desc(sys_user_token::Column::CreatedAt)
            .all(&self.db)
            .await?;
        let mut seen = std::collections::HashSet::new();
        let mut latest: Vec<sys_user_token::Model> = Vec::new();
        for row in rows {
            if seen.insert(row.user_id.clone()) {
                latest.push(row);
            }
        }
        if latest.is_empty() {
            return Ok(Vec::new());
        }
        let user_ids: Vec<String> = latest.iter().map(|r| r.user_id.clone()).collect();
        let users = sys_user::Entity::find()
            .filter(sys_user::Column::Id.is_in(user_ids))
            .all(&self.db)
            .await?;
        let names: HashMap<String, String> =
            users.into_iter().map(|u| (u.id, u.username)).collect();
        Ok(latest
            .into_iter()
            .map(|row| {
                let name = names.get(&row.user_id).cloned().unwrap_or_default();
                (row, name)
            })
            .collect())
    }

    /// 强制某个用户下线（撤销其全部令牌）。在线用户页用。
    pub async fn force_logout_user(&self, user_id: &str) -> AppResult<()> {
        self.force_logout(user_id).await
    }
    // ---------- 定时任务 ----------
    /// 定时任务列表（未软删，按创建时间正序）。
    pub async fn list_jobs(&self) -> AppResult<Vec<crate::db::entity::sys_job::Model>> {
        use crate::db::entity::sys_job;
        let rows = sys_job::Entity::find()
            .filter(sys_job::Column::DeletedAt.is_null())
            .order_by_asc(sys_job::Column::CreatedAt)
            .all(&self.db)
            .await?;
        Ok(rows)
    }
    /// 创建定时任务。cron 解析不了返回 400。
    pub async fn create_job(
        &self,
        input: &NewJob,
        operator: &str,
    ) -> AppResult<crate::db::entity::sys_job::Model> {
        use crate::db::entity::sys_job;
        validate_cron(&input.cron)?;
        let now = chrono::Local::now().naive_local();
        let model = sys_job::ActiveModel {
            id: Set(scru128::new_string()),
            name: Set(input.name.clone()),
            cron: Set(input.cron.clone()),
            handler: Set(input.handler.clone()),
            mutex: Set(input.mutex),
            status: Set(input.status),
            remark: Set(input.remark.clone()),
            created_by: Set(Some(operator.to_owned())),
            updated_by: Set(Some(operator.to_owned())),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(&self.db)
        .await?;
        Ok(model)
    }
    /// 更新定时任务（None 表示不改）。
    pub async fn update_job(
        &self,
        job_id: &str,
        patch: &JobPatch,
        operator: &str,
    ) -> AppResult<crate::db::entity::sys_job::Model> {
        use crate::db::entity::sys_job;
        if let Some(cron) = &patch.cron {
            validate_cron(cron)?;
        }
        let row = sys_job::Entity::find_by_id(job_id.to_owned())
            .filter(sys_job::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("定时任务"))?;
        let mut active: sys_job::ActiveModel = row.into();
        if let Some(v) = &patch.name {
            active.name = Set(v.clone());
        }
        if let Some(v) = &patch.cron {
            active.cron = Set(v.clone());
        }
        if let Some(v) = &patch.handler {
            active.handler = Set(v.clone());
        }
        if let Some(v) = patch.mutex {
            active.mutex = Set(v);
        }
        if let Some(v) = patch.status {
            active.status = Set(v);
        }
        if let Some(v) = &patch.remark {
            active.remark = Set(Some(v.clone()));
        }
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(chrono::Local::now().naive_local());
        Ok(active.update(&self.db).await?)
    }
    /// 软删除定时任务。
    pub async fn delete_job(&self, job_id: &str, operator: &str) -> AppResult<()> {
        use crate::db::entity::sys_job;
        let row = sys_job::Entity::find_by_id(job_id.to_owned())
            .filter(sys_job::Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::not_found("定时任务"))?;
        let mut active: sys_job::ActiveModel = row.into();
        let now = chrono::Local::now().naive_local();
        active.deleted_at = Set(Some(now));
        active.updated_by = Set(Some(operator.to_owned()));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        Ok(())
    }
    /// 任务执行日志列表（分页，按开始时间倒序；可按任务过滤）。
    pub async fn list_job_logs(
        &self,
        job_id: Option<&str>,
        page: &crate::web::pagination::PageQuery,
    ) -> AppResult<crate::web::pagination::PageResult<crate::db::entity::sys_job_log::Model>> {
        use crate::db::entity::sys_job_log;
        let mut select = sys_job_log::Entity::find();
        if let Some(id) = job_id.filter(|s| !s.is_empty()) {
            select = select.filter(sys_job_log::Column::JobId.eq(id.to_owned()));
        }
        let select = select.order_by_desc(sys_job_log::Column::StartedAt);
        crate::web::pagination::paginate(&self.db, select, page, |m| m)
            .await
            .map_err(AppError::from)
    }
}

/// argon2 校验。哈希格式不对（脏数据）时按密码错误处理，不返回 500。
fn verify_password(hash: &str, password: &str) -> bool {
    silent::prelude::argon2::verify_password(hash.to_owned(), password.to_owned()).unwrap_or(false)
}

/// 不可用的密码哈希占位：OIDC 自动建的用户没有本地密码，密码登录走不通。
/// 用一个格式合法但永远验不过的 PHC 字符串（随机盐 + 不存在的密码哈希），
/// 这样 `verify_password` 解析成功但比对失败，行为和密码错误一致。
pub fn unusable_password_hash() -> String {
    // 格式：$argon2id$v=19$m=19456,t=2,p=1$<salt>$<hash>，盐和哈希都是合法 base64，
    // 内容是随机字节——没有任何密码能验过（除非撞上 32 字节哈希，概率可忽略）。
    let mut salt = [0u8; 16];
    let mut hash = [0u8; 32];
    getrandom::fill(&mut salt).expect("getrandom failed");
    getrandom::fill(&mut hash).expect("getrandom failed");
    format!(
        "$argon2id$v=19$m=19456,t=2,p=1${}${}",
        base64_no_pad(&salt),
        base64_no_pad(&hash)
    )
}

fn base64_no_pad(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[n as usize & 63] as char);
        }
    }
    out
}

/// argon2 哈希。失败是服务器错误。
fn make_password(password: String) -> Result<String, silent::SilentError> {
    silent::prelude::argon2::make_password(password)
}

/// 生成一个可读的随机密码：16 个字符，字母数字混合。
fn random_password() -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("getrandom failed");
    bytes
        .iter()
        .map(|b| CHARS[*b as usize % CHARS.len()] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_hash_roundtrip() {
        let hash = make_password("s3cret".to_owned()).unwrap();
        assert!(verify_password(&hash, "s3cret"));
        assert!(!verify_password(&hash, "wrong"));
        assert!(!verify_password("not-a-hash", "s3cret"));
    }

    #[test]
    fn random_passwords_differ() {
        assert_ne!(random_password(), random_password());
        assert_eq!(random_password().len(), 16);
    }
}
