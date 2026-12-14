//! 约定配置：`config/app.toml` 加 `APP__` 前缀的环境变量，见 `docs/design.md` §3。
//!
//! 加载顺序（后面的覆盖前面的）：
//!
//! 1. 内置默认值；
//! 2. `config/app.toml`；
//! 3. `config/app.<env>.toml`，环境取自环境变量 `APP_ENV`，没设时取 `app.toml` 里的 `app.env`，再没有就是 `development`；
//! 4. 环境变量：前缀 `APP__`，双下划线分层，例如 `APP__DATABASE__URL`、`APP__DATABASE__MIGRATE__AUTO_APPLY`。
//!
//! 环境变量的值按 TOML 字面量解析：`true` 是布尔，`16` 是整数，`["a","b"]` 是数组，其余按字符串。
//! 不认识的键会报错，拼错的配置不会悄悄失效。

pub mod units;

use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
pub use units::{ByteSize, Duration};

pub use units::ParseUnitError;

/// 配置目录，相对于应用根目录。
pub const CONFIG_DIR: &str = "config";
/// 环境变量前缀。
pub const ENV_PREFIX: &str = "APP__";
/// 指定运行环境的环境变量。
pub const ENV_VAR: &str = "APP_ENV";

/// 运行环境。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Env {
    /// 本机开发：默认环境，Swagger 文档默认开启，日志默认是人读的格式。
    #[default]
    Development,
    /// 自动化测试。
    Test,
    /// 线上：Swagger 文档默认关闭，日志默认输出 JSON。
    Production,
}

impl Env {
    /// 配置文件和日志里用的名字。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Test => "test",
            Self::Production => "production",
        }
    }

    /// 是否是线上环境。
    pub fn is_production(self) -> bool {
        self == Self::Production
    }
}

impl fmt::Display for Env {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 应用启动时是否顺带执行迁移，见 `docs/design.md` §6.7。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutoApply {
    /// 不执行（默认）：结构只由 `migrate up` 改变。
    #[default]
    Never,
    /// 启动时持锁执行一次，适合单实例的小工具。
    Always,
}

/// 日志格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    /// 人读的多行格式。
    #[default]
    Pretty,
    /// 每行一个 JSON 对象，交给日志采集器。
    Json,
}

/// 完整的应用配置。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppConfig {
    /// `[app]`
    pub app: AppSection,
    /// `[log]`
    pub log: LogConfig,
    /// `[server]`
    pub server: ServerConfig,
    /// `[database]`
    pub database: DatabaseConfig,
    /// `[cors]`
    pub cors: CorsConfig,
    /// `[openapi]`
    pub openapi: OpenApiConfig,
    /// `[auth]`。启用 `auth` feature 时生效；没启用时这个段只做配置校验，不装配认证。
    pub auth: AuthConfig,
    /// `[rbac]`。启用 `auth` feature 时生效。
    pub rbac: RbacConfig,
    /// `[config_center]`。启用 `config-center` feature 时生效；没启用时这个段只做配置校验。
    pub config_center: ConfigCenterConfig,
    /// `[scheduler]`。启用 `scheduler` feature 时生效；没启用时这个段只做配置校验。
    pub scheduler: SchedulerConfig,
}

/// `[app]`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppSection {
    /// 应用名，写进日志和 OpenAPI 文档的标题。
    pub name: String,
    /// 运行环境。由 `APP_ENV` 决定，配置文件里也可以写。
    pub env: Env,
    /// 部署在子路径时填写，例如 `"/admin"`；根路径留空。
    pub base_path: String,
}

impl Default for AppSection {
    fn default() -> Self {
        Self {
            name: "app".to_owned(),
            env: Env::Development,
            base_path: String::new(),
        }
    }
}

/// `[log]`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogConfig {
    /// 日志级别或过滤规则，例如 `"info"`、`"debug,sea_orm=warn"`。
    pub level: String,
    /// 输出格式。不写时：线上是 JSON，其余是人读的格式。
    pub format: Option<LogFormat>,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: "info".to_owned(),
            format: None,
        }
    }
}

/// `[server]`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    /// 监听地址。默认只监听本机，容器里改成 `0.0.0.0:8080`。
    pub listen: String,
    /// 收到关停信号后等待在途请求的时间。
    pub graceful_shutdown: Duration,
    /// 单个请求的处理时限。
    pub request_timeout: Duration,
    /// 请求体上限。
    pub max_body_size: ByteSize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            listen: "127.0.0.1:8080".to_owned(),
            graceful_shutdown: Duration::from_secs(30),
            request_timeout: Duration::from_secs(30),
            max_body_size: ByteSize::mib(10),
        }
    }
}

/// `[database]`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DatabaseConfig {
    /// 数据库地址：`sqlite://…`、`mysql://…`、`postgres://…`。
    pub url: String,
    /// 连接池上限。
    pub max_connections: u32,
    /// 连接池保持的最少连接数。
    pub min_connections: u32,
    /// 建立连接的时限。
    pub connect_timeout: Duration,
    /// `[database.migrate]`
    pub migrate: MigrateConfig,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            url: "sqlite://data/app.db".to_owned(),
            max_connections: 16,
            min_connections: 0,
            connect_timeout: Duration::from_secs(8),
            migrate: MigrateConfig::default(),
        }
    }
}

/// `[database.migrate]`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MigrateConfig {
    /// 应用启动时是否执行迁移。
    pub auto_apply: AutoApply,
    /// 等待执行锁的时间。
    pub lock_timeout: Duration,
}

impl Default for MigrateConfig {
    fn default() -> Self {
        Self {
            auto_apply: AutoApply::Never,
            lock_timeout: Duration::from_secs(30),
        }
    }
}

/// `[cors]`。`allowed_origins` 为空时不装配 CORS。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CorsConfig {
    /// 允许的来源，例如 `["http://localhost:5173"]`；`["*"]` 表示任意来源。
    pub allowed_origins: Vec<String>,
    /// 是否允许带凭据（Cookie）。与 `*` 不能同时使用。
    pub allow_credentials: bool,
}

/// `[openapi]`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OpenApiConfig {
    /// 是否提供 `/swagger`。不写时：非线上环境开启。
    pub enabled: Option<bool>,
    /// Swagger UI 的挂载路径。
    pub path: String,
}

impl Default for OpenApiConfig {
    fn default() -> Self {
        Self {
            enabled: None,
            path: "/swagger".to_owned(),
        }
    }
}

impl OpenApiConfig {
    /// 当前环境下是否提供文档。
    pub fn is_enabled(&self, env: Env) -> bool {
        self.enabled.unwrap_or(!env.is_production())
    }
}

/// `[auth]`：认证。见 `docs/design.md` §7.2。
///
/// 默认关闭：没写 `[auth]` 时不装配认证中间件，`/api/*` 保持 M1 的行为。
/// 打开后框架挂载登录、刷新、登出、当前用户和 OIDC 路由，并对 `/api/*` 做默认拒绝。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthConfig {
    /// 是否启用认证。默认 `false`。
    pub enabled: bool,
    /// 访问令牌的存活时间，滑动续期。默认 2 小时。
    pub access_ttl: Duration,
    /// 刷新令牌的存活时间，使用即轮换。默认 7 天。
    pub refresh_ttl: Duration,
    /// 连续登录失败多少次后锁定。默认 5。
    pub max_failed_attempts: u32,
    /// 锁定时长。默认 15 分钟。
    pub lock_duration: Duration,
    /// 失败计数窗口：窗口内的失败才累计。默认 15 分钟。
    pub failed_window: Duration,
    /// 令牌 Cookie 的名字。默认 `sb_access_token`。
    pub cookie_name: String,
    /// 刷新令牌 Cookie 的名字。默认 `sb_refresh_token`。
    pub refresh_cookie_name: String,
    /// Cookie 的 `SameSite`：`lax`（默认）、`strict`、`none`。
    pub cookie_same_site: String,
    /// 是否给 Cookie 加 `Secure`。不写时：线上环境为 `true`。
    pub cookie_secure: Option<bool>,
    /// 可信代理的 IP 或 CIDR。只有来自可信代理的 `X-Forwarded-For` / `X-Real-IP` 才被采信，
    /// 用来解析真实客户端 IP（登录日志、限流）。默认空：不采信任何转发头。
    pub trusted_proxies: Vec<String>,
    /// 不需要登录也能访问的路径前缀（相对于 `base_path` 之后）。登录、健康检查、
    /// OpenAPI 和静态资源始终放行，这里写业务上要公开的接口，例如 `["/api/public"]`。
    pub public_paths: Vec<String>,
    /// 首次启动时没有管理员就引导创建。默认 `true`：随机密码只打印一次。
    pub bootstrap_admin: bool,
    /// 引导管理员的用户名。默认 `admin`。
    pub bootstrap_username: String,
    /// `[auth.oidc]`：OIDC client。需要 `oidc` feature。
    pub oidc: OidcConfig,
    /// `[auth.jwt]`：JWT 访问令牌。需要 `jwt` feature。
    pub jwt: JwtConfig,
    /// Session Cookie 签名密钥（至少 32 字节）。建议只通过环境变量
    /// `APP__AUTH__SESSION_SECRET` 注入。不写时：启用了 JWT 就复用 JWT secret，
    /// 否则启动时随机生成并打警告（重启后所有登录态失效）。
    pub session_secret: String,
}
impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            access_ttl: Duration::from_secs(2 * 3600),
            refresh_ttl: Duration::from_secs(7 * 24 * 3600),
            max_failed_attempts: 5,
            lock_duration: Duration::from_secs(15 * 60),
            failed_window: Duration::from_secs(15 * 60),
            cookie_name: "sb_access_token".to_owned(),
            refresh_cookie_name: "sb_refresh_token".to_owned(),
            cookie_same_site: "lax".to_owned(),
            cookie_secure: None,
            trusted_proxies: Vec::new(),
            public_paths: Vec::new(),
            bootstrap_admin: true,
            bootstrap_username: "admin".to_owned(),
            oidc: OidcConfig::default(),
            jwt: JwtConfig::default(),
            session_secret: String::new(),
        }
    }
}
impl AuthConfig {
    /// Cookie 是否加 `Secure`。
    pub fn cookie_secure_for(&self, env: Env) -> bool {
        self.cookie_secure.unwrap_or(env.is_production())
    }

    /// Session Cookie 签名密钥：优先 `session_secret`，其次 JWT secret，
    /// 都没有时随机生成（重启后登录态失效，调用方应打警告）。
    pub fn session_secret(&self) -> String {
        if !self.session_secret.is_empty() {
            return self.session_secret.clone();
        }
        if self.jwt.enabled && !self.jwt.secret.is_empty() {
            return self.jwt.secret.clone();
        }
        // 用 scru128 的随机源（无条件依赖），避免 config 模块依赖 auth feature 的 getrandom。
        let mut out = String::with_capacity(64);
        for _ in 0..3 {
            out.push_str(&scru128::new_string());
        }
        out
    }
    /// 校验认证段的取值。`validate` 里调用。
    fn validate(&self) -> Result<(), ConfigError> {
        check_non_zero("auth.access_ttl", self.access_ttl)?;
        check_non_zero("auth.refresh_ttl", self.refresh_ttl)?;
        check_non_zero("auth.lock_duration", self.lock_duration)?;
        check_non_zero("auth.failed_window", self.failed_window)?;
        if self.max_failed_attempts == 0 {
            return Err(ConfigError::Invalid(
                "auth.max_failed_attempts 必须大于 0".to_owned(),
            ));
        }
        if self.cookie_name.is_empty() || self.refresh_cookie_name.is_empty() {
            return Err(ConfigError::Invalid(
                "auth.cookie_name 和 auth.refresh_cookie_name 不能为空".to_owned(),
            ));
        }
        if self.cookie_name == self.refresh_cookie_name {
            return Err(ConfigError::Invalid(
                "auth.cookie_name 和 auth.refresh_cookie_name 不能相同".to_owned(),
            ));
        }
        match self.cookie_same_site.to_ascii_lowercase().as_str() {
            "lax" | "strict" | "none" => {}
            other => {
                return Err(ConfigError::Invalid(format!(
                    "auth.cookie_same_site 只支持 lax、strict、none，收到 {other:?}"
                )));
            }
        }
        if self.cookie_same_site.eq_ignore_ascii_case("none") && self.cookie_secure == Some(false) {
            return Err(ConfigError::Invalid(
                "auth.cookie_same_site = \"none\" 时 Cookie 必须带 Secure".to_owned(),
            ));
        }
        for proxy in &self.trusted_proxies {
            if parse_ip_or_cidr(proxy).is_none() {
                return Err(ConfigError::Invalid(format!(
                    "auth.trusted_proxies 里的 {proxy:?} 不是有效的 IP 或 CIDR"
                )));
            }
        }
        for path in &self.public_paths {
            if !path.starts_with('/') {
                return Err(ConfigError::Invalid(format!(
                    "auth.public_paths 里的 {path:?} 必须以 / 开头，例如 \"/api/public\""
                )));
            }
        }
        if self.bootstrap_admin && self.bootstrap_username.is_empty() {
            return Err(ConfigError::Invalid(
                "auth.bootstrap_username 不能为空".to_owned(),
            ));
        }
        self.oidc.validate()?;
        self.jwt.validate()?;
        if !self.session_secret.is_empty() && self.session_secret.len() < 32 {
            return Err(ConfigError::Invalid(
                "auth.session_secret 至少 32 字节".to_owned(),
            ));
        }
        Ok(())
    }
}

/// `[auth.oidc]`：OIDC client（授权码流程 + PKCE）。见 `docs/design.md` §7.5。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OidcConfig {
    /// 是否启用 OIDC 登录。默认 `false`。需要 `oidc` feature，缺了会在启动时报错。
    pub enabled: bool,
    /// 发行方地址，例如 `https://accounts.example.com`。发现文档在
    /// `<issuer>/.well-known/openid-configuration`。
    pub issuer: String,
    /// 客户端 ID。
    pub client_id: String,
    /// 客户端密钥。建议只通过环境变量 `APP__AUTH__OIDC__CLIENT_SECRET` 或 `_FILE` 注入，
    /// 不要写进仓库里的 `app.toml`。
    pub client_secret: String,
    /// 回调地址，必须和 IdP 里登记的一致，例如 `https://app.example.com/api/auth/oidc/callback`。
    pub redirect_uri: String,
    /// 申请的 scope。不写时是 `openid profile email`。
    pub scopes: Vec<String>,
    /// IdP 里没有这个用户时是否自动建本地用户。默认 `true`。
    pub auto_provision: bool,
    /// 自动建用户时默认分配的角色编码。不写时不分配角色（登录后没有任何权限，
    /// 由管理员在后台授权）。角色不存在时忽略并记日志。
    pub default_role: String,
    /// 登录成功后跳回的前端地址。不写时跳到 `base_path` 根路径。
    pub post_login_redirect: String,
}
impl Default for OidcConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            issuer: String::new(),
            client_id: String::new(),
            client_secret: String::new(),
            redirect_uri: String::new(),
            scopes: vec![
                "openid".to_owned(),
                "profile".to_owned(),
                "email".to_owned(),
            ],
            auto_provision: true,
            default_role: String::new(),
            post_login_redirect: String::new(),
        }
    }
}
impl OidcConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        if !self.enabled {
            return Ok(());
        }
        for (name, value) in [
            ("auth.oidc.issuer", &self.issuer),
            ("auth.oidc.client_id", &self.client_id),
            ("auth.oidc.client_secret", &self.client_secret),
            ("auth.oidc.redirect_uri", &self.redirect_uri),
        ] {
            if value.is_empty() {
                return Err(ConfigError::Invalid(format!(
                    "{name} 不能为空（auth.oidc.enabled = true 时必填）"
                )));
            }
        }
        if !self.issuer.starts_with("https://") && !self.issuer.starts_with("http://") {
            return Err(ConfigError::Invalid(format!(
                "auth.oidc.issuer 应写成 \"https://accounts.example.com\"，收到 {:?}",
                self.issuer
            )));
        }
        if !self.redirect_uri.starts_with("https://") && !self.redirect_uri.starts_with("http://") {
            return Err(ConfigError::Invalid(format!(
                "auth.oidc.redirect_uri 应写成完整的回调地址，收到 {:?}",
                self.redirect_uri
            )));
        }
        if self.scopes.iter().all(|scope| scope != "openid") {
            return Err(ConfigError::Invalid(
                "auth.oidc.scopes 必须包含 openid".to_owned(),
            ));
        }
        Ok(())
    }
}
/// `[auth.jwt]`：JWT 访问令牌（`jwt` feature）。启用后 access token 改签 JWT，
/// refresh 仍用不透明令牌存库轮换。适合 App 等没有 Cookie 的客户端：
/// Bearer JWT 本地验签，不查库；代价是登出/强制下线后 JWT 在 TTL 内仍有效，
/// 需要立即失效时缩短 `access_ttl`，或靠 refresh 撤销后无法续期兜底。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct JwtConfig {
    /// 是否启用 JWT 访问令牌。默认 `false`（不透明令牌）。
    pub enabled: bool,
    /// 签名密钥（HS256）。建议只通过环境变量 `APP__AUTH__JWT__SECRET` 注入，不要写进仓库。
    pub secret: String,
    /// JWT 的 `iss` 声明。不写时用应用名。
    pub issuer: String,
    /// JWT 的 `aud` 声明。不写时不校验受众。
    pub audience: String,
}
impl JwtConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        if !self.enabled {
            return Ok(());
        }
        if self.secret.is_empty() {
            return Err(ConfigError::Invalid(
                "auth.jwt.secret 不能为空（auth.jwt.enabled = true 时必填，建议用环境变量 APP__AUTH__JWT__SECRET 注入）"
                    .to_owned(),
            ));
        }
        if self.secret.len() < 32 {
            return Err(ConfigError::Invalid(
                "auth.jwt.secret 至少 32 字节（HS256 密钥强度要求）".to_owned(),
            ));
        }
        Ok(())
    }
}

/// `[rbac]`：权限与多节点缓存。见 `docs/design.md` §7.3、§7.4。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RbacConfig {
    /// 节点比对 `rbac_version` 的间隔。默认 2 秒，变更后目标 5 秒内全副本生效。
    pub version_poll_interval: Duration,
    /// 令牌到用户的缓存存活时间。默认 30 秒；登出和强制下线会立即失效本节点，
    /// 其他节点靠版本号在轮询间隔内失效。
    pub token_cache_ttl: Duration,
    /// 用户权限快照的缓存存活时间。默认 30 秒。
    pub user_cache_ttl: Duration,
}
impl Default for RbacConfig {
    fn default() -> Self {
        Self {
            version_poll_interval: Duration::from_secs(2),
            token_cache_ttl: Duration::from_secs(30),
            user_cache_ttl: Duration::from_secs(30),
        }
    }
}
impl RbacConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        check_non_zero("rbac.version_poll_interval", self.version_poll_interval)?;
        check_non_zero("rbac.token_cache_ttl", self.token_cache_ttl)?;
        check_non_zero("rbac.user_cache_ttl", self.user_cache_ttl)?;
        Ok(())
    }
}

/// `[config_center]`：配置中心。见 `docs/design.md` §8。
///
/// 配置不落库：文件和环境变量本身就是配置源，改完用 `bin reload`
/// （发 SIGHUP）触发进程内重读。Provider 只决定重读时是否再叠加远端配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigCenterConfig {
    /// 是否启用配置中心。默认 `false`：只用文件与环境变量，`bin reload` 仍可重读文件。
    pub enabled: bool,
    /// Provider 类型：`none`（默认，只重读文件）、`file`（重读指定文件）、`http`（HTTP 拉取）。
    pub provider: String,
    /// Provider 的命名空间。不写时用应用名。
    pub namespace: String,
    /// `http` Provider 的配置接口地址，例如 `http://config-center:8080/config`。
    /// 接口约定：`GET <url>?namespace=<ns>&env=<env>` 返回快照 JSON，
    /// `GET <url>/version?namespace=<ns>&env=<env>` 返回 `{"version": N}`。
    pub http_url: String,
    /// `http` Provider 的请求超时。默认 5 秒。
    pub http_timeout: Duration,
    /// `file` Provider 要读的配置文件（相对于应用根目录）。不写时用 `config/app.toml`。
    pub file_path: String,
    /// 自愈重试间隔：重读失败（配置写错）后，每隔这个时间自动重试一次，
    /// 配置改对后自动生效，不用再手动 reload。默认 5 秒。
    pub retry_interval: Duration,
}

impl Default for ConfigCenterConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: "none".to_owned(),
            namespace: String::new(),
            http_url: String::new(),
            http_timeout: Duration::from_secs(5),
            file_path: String::new(),
            retry_interval: Duration::from_secs(5),
        }
    }
}

impl ConfigCenterConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        check_non_zero("config_center.http_timeout", self.http_timeout)?;
        check_non_zero("config_center.retry_interval", self.retry_interval)?;
        match self.provider.as_str() {
            "none" | "file" | "http" => {}
            other => {
                return Err(ConfigError::Invalid(format!(
                    "config_center.provider {other:?} 不认识，可选 none、file、http"
                )));
            }
        }
        if self.enabled && self.provider == "http" && self.http_url.is_empty() {
            return Err(ConfigError::Invalid(
                "config_center.http_url 不能为空（provider = \"http\" 时必填）".to_owned(),
            ));
        }
        Ok(())
    }

    /// 命名空间：没写时用应用名。
    pub fn namespace_or(&self, app_name: &str) -> String {
        if self.namespace.is_empty() {
            app_name.to_owned()
        } else {
            self.namespace.clone()
        }
    }
}

/// `[scheduler]`：定时任务调度。见 `docs/design.md` §9.2。
///
/// 任务定义在 `sys_job` 表里（`cron` + `handler` 名字），处理函数由应用在启动时
/// 注册（`AppBuilder::jobs`）。没注册处理函数、或没启用 `scheduler` feature 时不调度。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SchedulerConfig {
    /// 是否启用调度。默认 `false`。
    pub enabled: bool,
    /// 本实例标识。留空时取 `INSTANCE_ID` 环境变量，再缺省用主机名或 `pid-<pid>`。
    pub instance: String,
    /// 每轮扫描 `sys_job` 的间隔。默认 5 秒。
    pub scan_interval: Duration,
    /// 抢锁等待：到点后最多等多久拿锁。默认 0（拿不到立刻跳过本轮）。
    pub lock_timeout: Duration,
    /// 租约时长：执行期间每隔租约的三分之一续租一次。默认 60 秒。
    pub lease: Duration,
}
impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            instance: String::new(),
            scan_interval: Duration::from_secs(5),
            lock_timeout: Duration::from_secs(0),
            lease: Duration::from_secs(60),
        }
    }
}
impl SchedulerConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        check_non_zero("scheduler.scan_interval", self.scan_interval)?;
        check_non_zero("scheduler.lease", self.lease)?;
        Ok(())
    }
    /// 本实例标识：配置里写了就用配置的，没写时取环境变量/主机名/pid。
    pub fn instance_or_default(&self) -> String {
        let configured = self.instance.trim();
        if !configured.is_empty() {
            return configured.to_owned();
        }
        if let Ok(value) = std::env::var("INSTANCE_ID") {
            let value = value.trim().to_owned();
            if !value.is_empty() {
                return value;
            }
        }
        if let Ok(value) = std::env::var("HOSTNAME") {
            let value = value.trim().to_owned();
            if !value.is_empty() {
                return value;
            }
        }
        std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| format!("pid-{}", std::process::id()))
    }
}

/// 解析 `trusted_proxies` 的一项：单个 IP 或 CIDR（`10.0.0.0/8`）。返回规范化后的
/// `(网络地址, 前缀长度)`，IP 不合法时是 `None`。IPv6 只支持单个地址和 `/128` 形式的前缀。
pub fn parse_ip_or_cidr(text: &str) -> Option<(std::net::IpAddr, u32)> {
    use std::net::IpAddr;
    let (ip_text, prefix) = match text.split_once('/') {
        Some((ip, prefix)) => {
            let prefix: u32 = prefix.trim().parse().ok()?;
            (ip.trim(), Some(prefix))
        }
        None => (text.trim(), None),
    };
    let ip: IpAddr = ip_text.parse().ok()?;
    let max = match ip {
        IpAddr::V4(_) => 32,
        IpAddr::V6(_) => 128,
    };
    let prefix = prefix.unwrap_or(max);
    if prefix > max {
        return None;
    }
    Some((ip, prefix))
}

/// `ip` 是否落在 `network/prefix` 里。
pub fn ip_in_cidr(ip: std::net::IpAddr, network: std::net::IpAddr, prefix: u32) -> bool {
    match (ip, network) {
        (std::net::IpAddr::V4(ip), std::net::IpAddr::V4(network)) => {
            let shift = 32u32.saturating_sub(prefix);
            (u32::from(ip) >> shift) == (u32::from(network) >> shift)
        }
        (std::net::IpAddr::V6(ip), std::net::IpAddr::V6(network)) => {
            let shift = 128u32.saturating_sub(prefix);
            (u128::from(ip) >> shift) == (u128::from(network) >> shift)
        }
        _ => false,
    }
}

impl AppConfig {
    /// 从当前目录加载配置，环境变量取自进程环境。
    pub fn load() -> Result<Self, ConfigError> {
        let vars = std::env::vars_os()
            .filter_map(|(key, value)| {
                let (key, value) = (key.into_string().ok()?, value.into_string().ok()?);
                Some((key, value))
            })
            .collect::<Vec<_>>();
        let root = std::env::current_dir().map_err(|source| ConfigError::Read {
            path: PathBuf::from("."),
            source,
        })?;
        Self::load_from(&root, vars)
    }

    /// 从 `root/config` 加载配置，环境变量由 `vars` 给出（名称在前，值在后）。
    pub fn load_from<I>(root: &Path, vars: I) -> Result<Self, ConfigError>
    where
        I: IntoIterator<Item = (String, String)>,
    {
        let vars: Vec<(String, String)> = vars.into_iter().collect();
        let dir = root.join(CONFIG_DIR);

        let mut value = read_optional(&dir.join("app.toml"))?.unwrap_or_else(empty_table);
        let env = match find(&vars, ENV_VAR) {
            Some(raw) => Some(Env::parse(raw).map_err(|value| ConfigError::InvalidEnv {
                name: ENV_VAR.to_owned(),
                value,
            })?),
            None => value
                .get("app")
                .and_then(|app| app.get("env"))
                .and_then(|env| env.as_str())
                .and_then(|env| Env::parse(env).ok()),
        };
        let env = env.unwrap_or_default();
        merge(
            &mut value,
            read_optional(&dir.join(format!("app.{env}.toml")))?,
        );
        apply_env(&mut value, &vars)?;
        let mut config: AppConfig = value
            .try_into()
            .map_err(|source| ConfigError::Parse { source })?;
        // 环境以 APP_ENV 为准，其次是 app.toml 里的 app.env；环境专属文件改不了它。
        config.app.env = env;
        config.validate()?;
        Ok(config)
    }

    /// 检查取值是否可用。
    pub fn validate(&self) -> Result<(), ConfigError> {
        let name = &self.app.name;
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(ConfigError::Invalid(
                "app.name 不能为空，只能包含字母、数字、下划线和连字符".to_owned(),
            ));
        }
        check_base_path(&self.app.base_path)?;

        self.server.listen.parse::<SocketAddr>().map_err(|_| {
            ConfigError::Invalid(format!(
                "server.listen 不是有效的地址：{:?}，应写成 \"127.0.0.1:8080\"",
                self.server.listen
            ))
        })?;
        check_non_zero("server.graceful_shutdown", self.server.graceful_shutdown)?;
        check_non_zero("server.request_timeout", self.server.request_timeout)?;
        if self.server.max_body_size.0 == 0 {
            return Err(ConfigError::Invalid(
                "server.max_body_size 必须大于 0".to_owned(),
            ));
        }

        let url = &self.database.url;
        if url.is_empty() {
            return Err(ConfigError::Invalid(
                "database.url 不能为空，例如 \"sqlite://data/app.db\"".to_owned(),
            ));
        }
        check_database_scheme(url)?;
        if self.database.max_connections == 0 {
            return Err(ConfigError::Invalid(
                "database.max_connections 必须大于 0".to_owned(),
            ));
        }
        check_non_zero("database.connect_timeout", self.database.connect_timeout)?;
        check_non_zero(
            "database.migrate.lock_timeout",
            self.database.migrate.lock_timeout,
        )?;

        for origin in &self.cors.allowed_origins {
            if origin != "*" && !(origin.starts_with("http://") || origin.starts_with("https://")) {
                return Err(ConfigError::Invalid(format!(
                    "cors.allowed_origins 里的 {origin:?} 不是有效的来源，应写成 \"https://example.com\" 或 \"*\""
                )));
            }
        }
        if self.cors.allow_credentials && self.cors.allowed_origins.iter().any(|o| o == "*") {
            return Err(ConfigError::Invalid(
                "cors.allow_credentials 不能和 \"*\" 同时使用，请列出具体的来源".to_owned(),
            ));
        }

        check_base_path(&self.openapi.path)?;
        if self.openapi.path.is_empty() {
            return Err(ConfigError::Invalid(
                "openapi.path 不能为空，例如 \"/swagger\"".to_owned(),
            ));
        }
        self.auth.validate()?;
        self.rbac.validate()?;
        self.config_center.validate()?;
        self.scheduler.validate()?;
        Ok(())
    }

    /// 当前环境下的日志设置：过滤规则和格式。
    pub fn log_settings(&self) -> (String, LogFormat) {
        let format = self.log.format.unwrap_or(match self.app.env {
            Env::Production => LogFormat::Json,
            _ => LogFormat::Pretty,
        });
        (self.log.level.clone(), format)
    }
}

impl Env {
    fn parse(text: &str) -> Result<Self, InvalidEnv> {
        match text.trim() {
            "development" => Ok(Self::Development),
            "test" => Ok(Self::Test),
            "production" => Ok(Self::Production),
            _ => Err(InvalidEnv(text.to_owned())),
        }
    }
}

fn find<'a>(vars: &'a [(String, String)], name: &str) -> Option<&'a str> {
    vars.iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn check_base_path(path: &str) -> Result<(), ConfigError> {
    let valid = path.is_empty()
        || (path.starts_with('/') && (path == "/" || !path.ends_with('/')) && !path.contains("//"));
    if valid {
        return Ok(());
    }
    Err(ConfigError::Invalid(format!(
        "路径 {path:?} 必须以 / 开头、不以 / 结尾，例如 \"/admin\""
    )))
}

fn check_non_zero(name: &str, value: Duration) -> Result<(), ConfigError> {
    if value.0.is_zero() {
        return Err(ConfigError::Invalid(format!("{name} 必须大于 0")));
    }
    Ok(())
}

/// 数据库地址的协议要和编译时启用的 feature 对得上。
fn check_database_scheme(url: &str) -> Result<(), ConfigError> {
    let known = [
        ("sqlite:", cfg!(feature = "sqlite"), "sqlite"),
        ("mysql:", cfg!(feature = "mysql"), "mysql"),
        ("postgres:", cfg!(feature = "postgres"), "postgres"),
    ];
    for (scheme, enabled, feature) in known {
        if url.starts_with(scheme) {
            if enabled {
                return Ok(());
            }
            return Err(ConfigError::Invalid(format!(
                "database.url 用的是 {scheme}，但当前构建没有启用 {feature} feature"
            )));
        }
    }
    Err(ConfigError::Invalid(format!(
        "不认识的数据库地址 {url:?}，支持 sqlite://、mysql:// 和 postgres://"
    )))
}

fn read_optional(path: &Path) -> Result<Option<toml::Value>, ConfigError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(ConfigError::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let value: toml::Value = toml::from_str(&text).map_err(|source| ConfigError::ParseToml {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(Some(value))
}

/// 把 `from` 并进 `into`：表逐层合并，数组和标量整体替换。
fn merge(into: &mut toml::Value, from: Option<toml::Value>) {
    let Some(from) = from else {
        return;
    };
    match (into, from) {
        (toml::Value::Table(into), toml::Value::Table(from)) => {
            for (key, value) in from {
                match into.get_mut(&key) {
                    Some(slot) => merge(slot, Some(value)),
                    None => {
                        into.insert(key, value);
                    }
                }
            }
        }
        (into, from) => *into = from,
    }
}

/// 一张空表。
fn empty_table() -> toml::Value {
    toml::Value::Table(Default::default())
}

/// 环境变量的值按 TOML 字面量解析：能写成 `v = <值>` 的按 TOML 的类型来（布尔、整数、数组……），
/// 其余按字符串。地址、密码这类值直接原样使用。
fn parse_env_value(raw: &str) -> toml::Value {
    let parsed = toml::from_str::<toml::Value>(&format!("v = {raw}"))
        .ok()
        .and_then(|value| value.get("v").cloned());
    parsed.unwrap_or_else(|| toml::Value::String(raw.to_owned()))
}

/// 把 `APP__` 前缀的环境变量写进配置树。
fn apply_env(value: &mut toml::Value, vars: &[(String, String)]) -> Result<(), ConfigError> {
    let mut sorted: Vec<&(String, String)> = vars
        .iter()
        .filter(|(k, _)| k.starts_with(ENV_PREFIX))
        .collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, raw) in sorted {
        let path: Vec<String> = name[ENV_PREFIX.len()..]
            .split("__")
            .map(|segment| segment.to_ascii_lowercase())
            .collect();
        if path.iter().any(String::is_empty) {
            return Err(ConfigError::Invalid(format!(
                "环境变量 {name} 的层数不完整，应写成 APP__DATABASE__URL 这样"
            )));
        }
        insert(value, &path, parse_env_value(raw), name)?;
    }
    Ok(())
}

fn insert(
    root: &mut toml::Value,
    path: &[String],
    value: toml::Value,
    name: &str,
) -> Result<(), ConfigError> {
    let mut current = root;
    for segment in &path[..path.len() - 1] {
        if !current.is_table() {
            return Err(ConfigError::Invalid(format!(
                "环境变量 {name} 对应的配置路径 {:?} 的中间一段不是表",
                path.join(".")
            )));
        }
        let table = current.as_table_mut().expect("checked above");
        current = table.entry(segment).or_insert_with(empty_table);
    }
    if !current.is_table() {
        return Err(ConfigError::Invalid(format!(
            "环境变量 {name} 对应的配置路径 {:?} 的中间一段不是表",
            path.join(".")
        )));
    }
    current
        .as_table_mut()
        .expect("checked above")
        .insert(path[path.len() - 1].clone(), value);
    Ok(())
}

/// 配置加载失败的原因。
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// 读不了配置文件。
    #[error("读取配置文件 {path} 失败：{source}")]
    Read {
        /// 读不了的文件。
        path: PathBuf,
        /// 文件系统的错误。
        source: std::io::Error,
    },
    /// `config/app.toml` 不是合法的 TOML。
    #[error("解析 {path} 失败：{source}")]
    ParseToml {
        /// 出错的文件。
        path: PathBuf,
        /// TOML 解析器给出的错误。
        source: toml::de::Error,
    },
    /// 合并之后的配置和约定的结构对不上：字段名拼错、类型不对，或者有这里不认识的键。
    #[error("配置的取值不对：{source}")]
    Parse {
        /// 反序列化给出的错误，里面有出问题的字段名。
        source: toml::de::Error,
    },
    /// `APP_ENV` 的取值不对。
    #[error("{name} 的取值 {value:?} 不认识，可选 development、test、production")]
    InvalidEnv {
        /// 环境变量的名字。
        name: String,
        /// 不认识的取值。
        value: InvalidEnv,
    },
    /// 取值通过了结构检查，但内容不可用。
    #[error("{0}")]
    Invalid(String),
}

/// `APP_ENV` 的取值不对。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidEnv(pub String);

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> AppConfig {
        let value: toml::Value = toml::from_str(text).unwrap();
        value.try_into().unwrap()
    }

    fn temp_root() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::create_dir_all(root.join(CONFIG_DIR)).unwrap();
        (dir, root)
    }

    #[test]
    fn defaults_are_valid() {
        AppConfig::default().validate().unwrap();
        let (level, format) = AppConfig::default().log_settings();
        assert_eq!(level, "info");
        assert_eq!(format, LogFormat::Pretty);
    }

    #[test]
    fn base_file_is_overlaid_by_env_file_and_env_vars() {
        let (dir, root) = temp_root();
        std::fs::write(
            root.join(CONFIG_DIR).join("app.toml"),
            r#"
[app]
name = "demo"

[server]
listen = "0.0.0.0:9000"
request_timeout = "45s"

[database]
url = "sqlite://data/base.db"
max_connections = 16
"#,
        )
        .unwrap();
        std::fs::write(
            root.join(CONFIG_DIR).join("app.test.toml"),
            r#"
[app]
name = "demo-test"

[database]
max_connections = 4
"#,
        )
        .unwrap();

        let config =
            AppConfig::load_from(&root, [(ENV_VAR.to_owned(), "test".to_owned())]).unwrap();
        assert_eq!(config.app.name, "demo-test");
        assert_eq!(config.server.listen, "0.0.0.0:9000");
        assert_eq!(config.server.request_timeout, Duration::from_secs(45));
        assert_eq!(config.database.url, "sqlite://data/base.db");
        assert_eq!(config.database.max_connections, 4);
        assert_eq!(config.app.env, Env::Test);

        let config = AppConfig::load_from(&root, Vec::<(String, String)>::new()).unwrap();
        // 没设 APP_ENV：按 development 加载，不读 app.test.toml。
        assert_eq!(config.app.name, "demo");
        assert_eq!(config.app.env, Env::Development);
        assert_eq!(config.database.max_connections, 16);

        let config = AppConfig::load_from(
            &root,
            [
                (ENV_VAR.to_owned(), "test".to_owned()),
                (
                    "APP__DATABASE__URL".to_owned(),
                    "sqlite::memory:".to_owned(),
                ),
                ("APP__DATABASE__MAX_CONNECTIONS".to_owned(), "2".to_owned()),
                (
                    "APP__DATABASE__MIGRATE__AUTO_APPLY".to_owned(),
                    "always".to_owned(),
                ),
                ("APP__OPENAPI__ENABLED".to_owned(), "false".to_owned()),
            ],
        )
        .unwrap();
        assert_eq!(config.database.url, "sqlite::memory:");
        assert_eq!(config.database.max_connections, 2);
        assert_eq!(config.database.migrate.auto_apply, AutoApply::Always);
        assert_eq!(config.openapi.enabled, Some(false));
        assert!(!config.openapi.is_enabled(Env::Test));

        let _ = dir;
    }

    #[test]
    fn env_var_takes_precedence_over_file_env() {
        let (dir, root) = temp_root();
        std::fs::write(
            root.join(CONFIG_DIR).join("app.toml"),
            "[app]\nname = \"a\"\nenv = \"production\"\n",
        )
        .unwrap();
        let config = AppConfig::load_from(&root, Vec::<(String, String)>::new()).unwrap();
        assert_eq!(config.app.env, Env::Production);
        assert_eq!(config.log_settings().1, LogFormat::Json);

        let config =
            AppConfig::load_from(&root, [(ENV_VAR.to_owned(), "development".to_owned())]).unwrap();
        assert_eq!(config.app.env, Env::Development);
        let _ = dir;
    }

    #[test]
    fn without_any_file_the_defaults_apply() {
        let (dir, root) = temp_root();
        let config = AppConfig::load_from(&root, Vec::<(String, String)>::new()).unwrap();
        assert_eq!(config, AppConfig::default());
        let _ = dir;
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let (dir, root) = temp_root();
        std::fs::write(
            root.join(CONFIG_DIR).join("app.toml"),
            "[server]\nlisten = \"127.0.0.1:8080\"\ngraceful_shutdow = \"1s\"\n",
        )
        .unwrap();
        let err = AppConfig::load_from(&root, Vec::<(String, String)>::new()).unwrap_err();
        assert!(matches!(err, ConfigError::Parse { .. }), "{err}");
        assert!(err.to_string().contains("graceful_shutdow"), "{err}");

        let err = AppConfig::load_from(
            &root,
            [("APP__DATBASE__URL".to_owned(), "sqlite://x.db".to_owned())],
        )
        .unwrap_err();
        assert!(matches!(err, ConfigError::Parse { .. }), "{err}");
        let _ = dir;
    }

    #[test]
    fn values_are_checked() {
        let err = parse("[app]\nbase_path = \"admin\"\n")
            .validate()
            .unwrap_err();
        assert!(
            err.to_string().contains("base_path") || err.to_string().contains("admin"),
            "{err}"
        );

        let err = parse("[server]\nlisten = \"8080\"\n")
            .validate()
            .unwrap_err();
        assert!(err.to_string().contains("server.listen"), "{err}");

        let err = parse("[database]\nurl = \"\"\n").validate().unwrap_err();
        assert!(err.to_string().contains("database.url"), "{err}");

        let err = parse("[database]\nurl = \"oracle://h/db\"\n")
            .validate()
            .unwrap_err();
        assert!(err.to_string().contains("oracle"), "{err}");

        // 协议认识，但编译时没有启用对应的 feature。
        if !cfg!(feature = "mysql") {
            let err = parse("[database]\nurl = \"mysql://u@h/db\"\n")
                .validate()
                .unwrap_err();
            assert!(err.to_string().contains("mysql"), "{err}");
        }
        if !cfg!(feature = "postgres") {
            let err = parse("[database]\nurl = \"postgres://u@h/db\"\n")
                .validate()
                .unwrap_err();
            assert!(err.to_string().contains("postgres"), "{err}");
        }

        let err = parse("[cors]\nallowed_origins = [\"*\"]\nallow_credentials = true\n")
            .validate()
            .unwrap_err();
        assert!(err.to_string().contains("allow_credentials"), "{err}");

        let err = parse("[cors]\nallowed_origins = [\"localhost:5173\"]\n")
            .validate()
            .unwrap_err();
        assert!(err.to_string().contains("allowed_origins"), "{err}");

        parse("[cors]\nallowed_origins = [\"https://a.example\", \"*\"]\n")
            .validate()
            .unwrap();
        parse("[openapi]\npath = \"/docs\"\n").validate().unwrap();
    }

    #[test]
    fn duration_and_size_accept_units() {
        let config = parse(
            "[server]\nlisten = \"127.0.0.1:8080\"\ngraceful_shutdown = \"1m 30s\"\nmax_body_size = \"2MiB\"\n",
        );
        assert_eq!(config.server.graceful_shutdown, Duration::from_secs(90));
        assert_eq!(config.server.max_body_size, ByteSize::mib(2));
    }

    #[test]
    fn env_values_parse_as_toml_literals() {
        let (dir, root) = temp_root();
        let config = AppConfig::load_from(
            &root,
            [
                (
                    "APP__CORS__ALLOWED_ORIGINS".to_owned(),
                    "[\"https://a.example\", \"https://b.example\"]".to_owned(),
                ),
                ("APP__CORS__ALLOW_CREDENTIALS".to_owned(), "true".to_owned()),
                ("APP__SERVER__LISTEN".to_owned(), "127.0.0.1:0".to_owned()),
            ],
        )
        .unwrap();
        assert_eq!(
            config.cors.allowed_origins,
            vec![
                "https://a.example".to_owned(),
                "https://b.example".to_owned()
            ]
        );
        assert!(config.cors.allow_credentials);
        assert_eq!(config.server.listen, "127.0.0.1:0");
        let _ = dir;
    }

    #[test]
    fn invalid_env_value_is_reported() {
        let (dir, root) = temp_root();
        let err =
            AppConfig::load_from(&root, [(ENV_VAR.to_owned(), "staging".to_owned())]).unwrap_err();
        assert!(matches!(err, ConfigError::InvalidEnv { .. }), "{err}");

        let err = AppConfig::load_from(
            &root,
            [(
                "APP__SERVER__GRACEFUL_SHUTDOWN".to_owned(),
                "soon".to_owned(),
            )],
        )
        .unwrap_err();
        assert!(matches!(err, ConfigError::Parse { .. }), "{err}");
        let _ = dir;
    }
}
