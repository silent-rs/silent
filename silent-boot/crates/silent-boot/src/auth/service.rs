//! 认证服务：登录、刷新、登出、当前用户、权限快照、引导管理员、真实 IP。
//!
//! 登录失败处理：用户名不存在和密码错误返回同一个 401（不暴露用户名是否存在）；
//! 连续失败达到 `auth.max_failed_attempts` 后锁定 `auth.lock_duration`，
//! 锁定期间直接返回 401 并记登录日志。失败计数在窗口（`auth.failed_window`）内累计，
//! 窗口外的失败重新计数。
use super::entity::{
    rbac_version, sys_dept, sys_login_log, sys_menu, sys_role, sys_role_dept, sys_role_menu,
    sys_user, sys_user_role,
};
use super::token::{TokenPair, TokenService};
use super::user::CurrentUser;
use crate::config::{AuthConfig, RbacConfig, ip_in_cidr, parse_ip_or_cidr};
use crate::web::error::{AppError, AppResult};
use chrono::NaiveDateTime;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter,
    Set,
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

/// 认证服务。进程内持有一份用户权限快照缓存，靠 `rbac_version` 失效（§7.4）。
#[derive(Clone)]
pub struct AuthService {
    db: DatabaseConnection,
    tokens: TokenService,
    auth: AuthConfig,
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

impl AuthService {
    /// 用配置建服务。`db` 是默认连接。
    pub fn new(db: DatabaseConnection, auth: &AuthConfig, rbac: &RbacConfig) -> Self {
        let trusted_proxies = auth
            .trusted_proxies
            .iter()
            .filter_map(|text| parse_ip_or_cidr(text))
            .collect();
        Self {
            tokens: TokenService::new(
                db.clone(),
                auth.access_ttl.0,
                auth.refresh_ttl.0,
                rbac.token_cache_ttl.0,
            ),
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
        let mut dept_ids = BTreeSet::new();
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
                let dept_links = sys_role_dept::Entity::find()
                    .filter(sys_role_dept::Column::RoleId.is_in(enabled_role_ids))
                    .all(&self.db)
                    .await?;
                dept_ids = dept_links.into_iter().map(|row| row.dept_id).collect();
            }
        }
        Ok(CurrentUser {
            user_id: user.id,
            username: user.username,
            nickname: user.nickname,
            dept_id: user.dept_id,
            roles,
            perms,
            data_scope,
            dept_ids,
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

    /// 部门子树展开：`data_scope = 4`（本部门及以下）时把部门集合展开成子树。
    /// 返回包含根部门在内的全部后代部门 ID。
    pub async fn expand_dept_tree(&self, root_id: &str) -> AppResult<BTreeSet<String>> {
        let mut result = BTreeSet::from([root_id.to_owned()]);
        let mut frontier = vec![root_id.to_owned()];
        while let Some(parent) = frontier.pop() {
            let children = sys_dept::Entity::find()
                .filter(sys_dept::Column::ParentId.eq(parent))
                .filter(sys_dept::Column::DeletedAt.is_null())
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
            dept_id: Set(None),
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
