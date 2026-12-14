//! 启动器：读配置、连库、装配中间件和系统路由、挂业务路由、优雅关停。见 `docs/design.md` §3。
//!
//! ```no_run
//! use silent_boot::prelude::*;
//!
//! # async fn start() -> Result<(), silent_boot::app::BootError> {
//! let app = App::with_config(AppConfig::load()?)
//!     .migrator(migration::Migrator)
//!     .route(api::routes())
//!     .build()
//!     .await?;
//! app.run().await
//! # }
//! ```
//!
//! 测试里不启动服务，用 [`App::router`] 配合 `TestClient` 直接调路由。
//!
//! 启动顺序固定：
//!
//! 1. 检查配置；
//! 2. 连接数据库；
//! 3. `database.migrate.auto_apply = "always"` 时先执行迁移（默认不执行）；
//! 4. 装配中间件和系统路由（`/healthz`、`/readyz`、Swagger、前端静态资源）；
//! 5. 挂上业务路由，注入 [`AppState`]。

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDateTime;
use silent::middlewares::{Cors, CorsType, Logger, Timeout};
use silent::prelude::Route;
use silent::{ConnectionLimits, Listener, Server, ServerConfig};
use tokio::net::TcpListener;

use crate::config::{AppConfig, AutoApply, Env};
use crate::db::DbRegistry;
use crate::db::connect::{self, ConnectError, ConnectOptions};
use crate::db::migrate::{AnyMigrator, MigrateError, MigrationRunner, NoMigrations};
use crate::web::assets::{self, AssetSource};
use crate::web::handler::{ErrorHandler, TraceId};
use crate::web::health::{self, Readiness};

/// 启动失败的原因。
#[derive(Debug, thiserror::Error)]
pub enum BootError {
    /// 配置不对。
    #[error(transparent)]
    Config(#[from] crate::config::ConfigError),
    /// 连不上数据库。
    #[error(transparent)]
    Connect(#[from] ConnectError),
    /// 启动时执行迁移失败。
    #[error(transparent)]
    Migrate(#[from] MigrateError),
    /// 端口监听不上。
    #[error("监听 {addr} 失败：{source}")]
    Bind {
        /// 配置里的监听地址。
        addr: String,
        /// 操作系统给出的错误，例如端口被占用。
        source: io::Error,
    },
    /// 日志初始化失败。
    #[error(transparent)]
    Logging(#[from] crate::logging::LogError),
}

/// [`App::run`] 和应用的入口函数的返回类型。
pub type BootResult = std::result::Result<(), BootError>;

/// 应用：配置、共享状态和装配好的路由。
pub struct App {
    config: Arc<AppConfig>,
    state: AppState,
    router: Route,
    /// 就绪检查（与路由里注入的是同一份）：关停时先置排空，`/readyz` 立刻 503。
    readiness: Arc<Readiness>,
    #[cfg(feature = "openapi")]
    openapi_doc: Option<silent_openapi::openapi::OpenApi>,
    #[cfg(feature = "config-center")]
    config_center: Option<Arc<crate::config_center::ConfigCenter>>,
    #[cfg(feature = "scheduler")]
    scheduler: Option<Arc<crate::scheduler::Scheduler>>,
}

/// handler 里用 `State<AppState>` 取到的共享状态。
#[derive(Clone)]
pub struct AppState {
    /// 运行环境。
    pub env: Env,
    /// 完整的配置。启用 `config-center` 时是可热替换的配置中心句柄，
    /// 否则是启动时固定的配置。
    #[cfg(feature = "config-center")]
    pub config_center: Option<Arc<crate::config_center::ConfigCenter>>,
    /// 完整的配置（兼容字段）：启用 `config-center` 时与配置中心同步，
    /// 每次取用前应优先读 `config_center`。
    pub config: Arc<AppConfig>,
    /// 数据库连接。
    pub db: DbRegistry,
    /// 进程启动的时间。
    pub started_at: NaiveDateTime,
    migrators: Arc<Migrators>,
    dev_reload_script: Option<String>,
    #[cfg(feature = "auth")]
    auth_service: Option<Arc<crate::auth::AuthService>>,
    /// 定时任务调度器。启用 `scheduler` feature 且 `[scheduler] enabled = true` 时有值。
    #[cfg(feature = "scheduler")]
    scheduler: Option<Arc<crate::scheduler::Scheduler>>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("env", &self.env)
            .field("config", &self.config)
            .field("db", &self.db)
            .field("started_at", &self.started_at)
            .finish_non_exhaustive()
    }
}

impl AppState {
    /// 当前生效配置。启用 `config-center` 且已装配时返回热更新后的最新值，
    /// 否则返回启动时的配置。
    pub fn current_config(&self) -> Arc<AppConfig> {
        #[cfg(feature = "config-center")]
        if let Some(center) = &self.config_center {
            return center.get();
        }
        self.config.clone()
    }

    /// 两组迁移器：`migrate` 子命令和就绪检查用。
    pub fn migrators(&self) -> &Migrators {
        &self.migrators
    }
    /// 认证服务。启用 auth 时有值，没启用时是 `None`。
    #[cfg(feature = "auth")]
    pub fn auth_service(&self) -> Option<&Arc<crate::auth::AuthService>> {
        self.auth_service.as_ref()
    }
    /// 定时任务调度器。启用 `scheduler` feature 且配置开启时有值，否则是 `None`。
    #[cfg(feature = "scheduler")]
    pub fn scheduler(&self) -> Option<&Arc<crate::scheduler::Scheduler>> {
        self.scheduler.as_ref()
    }
}

/// 框架迁移器和应用迁移器。
#[derive(Debug, Clone)]
pub struct Migrators {
    /// 框架自己的迁移。
    pub framework: AnyMigrator,
    /// 应用的迁移。
    pub app: AnyMigrator,
}

impl Default for Migrators {
    fn default() -> Self {
        Self {
            framework: AnyMigrator::framework(),
            app: AnyMigrator::new(NoMigrations),
        }
    }
}

impl App {
    /// 从当前目录加载配置开始装配。
    pub fn builder() -> Result<AppBuilder, BootError> {
        Ok(AppBuilder::with_config(AppConfig::load()?))
    }

    /// 用给定的配置装配。
    pub fn with_config(config: AppConfig) -> AppBuilder {
        AppBuilder::with_config(config)
    }

    /// 配置。启用 `config-center` 时返回当前生效的热更新配置。
    pub fn config(&self) -> Arc<AppConfig> {
        self.state.current_config()
    }

    /// 导出 OpenAPI 文档 JSON（供 `generate openapi-types` 生成前端类型）。
    /// 没传 `.openapi(doc)` 时返回 `None`。
    #[cfg(feature = "openapi")]
    pub fn openapi_json(&self) -> Option<String> {
        self.openapi_doc
            .as_ref()
            .map(|doc| serde_json::to_string_pretty(doc).unwrap_or_default())
    }

    /// 配置中心句柄。没启用 `config-center` 时是 `None`。
    #[cfg(feature = "config-center")]
    pub fn config_center(&self) -> Option<&Arc<crate::config_center::ConfigCenter>> {
        self.config_center.as_ref()
    }
    /// 定时任务调度器。没启用 `scheduler` feature 或配置关着时是 `None`。
    #[cfg(feature = "scheduler")]
    pub fn scheduler(&self) -> Option<&Arc<crate::scheduler::Scheduler>> {
        self.scheduler.as_ref()
    }

    /// 共享状态。
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// 装配好的路由，可以直接交给 `TestClient`。
    pub fn router(&self) -> &Route {
        &self.router
    }
    /// 就绪检查句柄。关停排空时置位后 `/readyz` 返回 503。
    pub fn readiness(&self) -> &Arc<Readiness> {
        &self.readiness
    }

    /// 按配置里的地址监听。端口写 0 时由系统分配，实际地址见 `TcpListener::local_addr`。
    pub async fn bind(&self) -> Result<TcpListener, BootError> {
        let addr: SocketAddr = self.config.server.listen.parse().map_err(|_| {
            BootError::Config(crate::config::ConfigError::Invalid(format!(
                "server.listen 不是有效的地址：{:?}",
                self.config.server.listen
            )))
        })?;
        TcpListener::bind(addr)
            .await
            .map_err(|source| BootError::Bind {
                addr: self.config.server.listen.clone(),
                source,
            })
    }

    /// 监听并一直运行，直到收到 Ctrl-C 或 SIGTERM：停止接受新连接，
    /// 在 `server.graceful_shutdown` 之内等在途请求做完，超时的连接被断开。
    pub async fn run(self) -> Result<(), BootError> {
        crate::logging::init(&self.config)?;
        let listener = self.bind().await?;
        let addr = listener
            .local_addr()
            .map(|addr| addr.to_string())
            .unwrap_or_else(|_| self.config.server.listen.clone());
        tracing::info!(
            app = %self.config.app.name,
            env = %self.config.app.env,
            "listening on http://{addr}"
        );
        // 配置中心：SIGHUP 重读监听 + 失败自愈重试。
        #[cfg(feature = "config-center")]
        let poll_handle = self.config_center.as_ref().map(|center| {
            let center = center.clone();
            tokio::spawn(async move {
                center
                    .run_reload_listener(std::future::pending::<()>())
                    .await;
            })
        });
        #[cfg(feature = "config-center")]
        let heal_handle = self.config_center.as_ref().map(|center| {
            let center = center.clone();
            tokio::spawn(async move {
                center.run_self_heal(std::future::pending::<()>()).await;
            })
        });
        // 定时任务调度：服务退出时先停调度（不再触发新任务），正在执行的任务靠租约锁自然收尾。
        #[cfg(feature = "scheduler")]
        let scheduler_handle = self.scheduler.as_ref().map(|scheduler| {
            let scheduler = scheduler.clone();
            tokio::spawn(async move {
                scheduler.run(std::future::pending::<()>()).await;
            })
        });
        let result = self.serve(listener, std::future::pending()).await;
        #[cfg(feature = "config-center")]
        if let Some(handle) = poll_handle {
            handle.abort();
        }
        #[cfg(feature = "config-center")]
        if let Some(handle) = heal_handle {
            handle.abort();
        }
        #[cfg(feature = "scheduler")]
        if let Some(handle) = scheduler_handle {
            handle.abort();
        }
        result
    }

    /// 在给定的监听上运行。`shutdown` 完成时停止服务并返回。
    ///
    /// 用 `shutdown` 停止时不等在途请求：想要优雅关停就发 SIGTERM 或 Ctrl-C，由信号触发的那条路
    /// 会等 `server.graceful_shutdown` 这么久。
    pub async fn serve(
        self,
        listener: TcpListener,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> Result<(), BootError> {
        let server = Server::new()
            .listen(Listener::from(listener))
            .with_config(self.server_config())
            .with_shutdown(self.config.server.graceful_shutdown.into())
            // 监听地址由 [`App::run`] 报一次就够了。
            .on_listen(|_addrs| {});
        tokio::select! {
            _ = server.serve(self.router) => {}
            _ = shutdown => {
                // 先置未就绪（负载均衡摘流量），再让 serve 排空在途请求。
                self.readiness.mark_draining();
                tracing::info!("shutdown requested, draining");
            }
        }
        Ok(())
    }

    fn server_config(&self) -> ServerConfig {
        let usize_max = usize::try_from(self.config.server.max_body_size.0).unwrap_or(usize::MAX);
        #[allow(clippy::needless_update)]
        ServerConfig {
            connection_limits: ConnectionLimits {
                max_body_size: Some(usize_max),
                ..ConnectionLimits::default()
            },
            ..ServerConfig::default()
        }
    }
}

/// 装配应用。
pub struct AppBuilder {
    config: AppConfig,
    migrators: Migrators,
    routes: Vec<Route>,
    #[cfg(feature = "scheduler")]
    job_registry: crate::scheduler::JobRegistry,
    #[cfg(feature = "openapi")]
    openapi: Option<silent_openapi::openapi::OpenApi>,
    assets: Option<Arc<dyn AssetSource>>,
}

impl AppBuilder {
    /// 用给定的配置装配。
    pub fn with_config(config: AppConfig) -> Self {
        Self {
            config,
            migrators: Migrators::default(),
            routes: Vec::new(),
            #[cfg(feature = "scheduler")]
            job_registry: crate::scheduler::JobRegistry::new(),
            #[cfg(feature = "openapi")]
            openapi: None,
            assets: None,
        }
    }

    /// 换一份配置，例如测试里改监听地址。
    pub fn config(mut self, config: AppConfig) -> Self {
        self.config = config;
        self
    }

    /// 应用的迁移器。`migrate` 子命令、启动时执行迁移和 `/readyz` 都用它。
    pub fn migrator(mut self, migrator: impl Into<AnyMigrator>) -> Self {
        self.migrators.app = migrator.into();
        self
    }

    /// 挂一组业务路由，可以调用多次。
    pub fn route(mut self, route: Route) -> Self {
        self.routes.push(route);
        self
    }
    /// 注册定时任务处理函数（`scheduler` feature）。`name` 对应 `sys_job.handler`，
    /// 处理函数拿到 [`crate::scheduler::JobContext`] 干活，返回 `Err` 记失败日志。
    /// 只有 `[scheduler] enabled = true` 时才会真正调度。
    #[cfg(feature = "scheduler")]
    pub fn job<F, Fut>(mut self, name: impl Into<String>, handler: F) -> Self
    where
        F: Fn(crate::scheduler::JobContext) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<(), String>> + Send + 'static,
    {
        self.job_registry = self.job_registry.register(name, handler);
        self
    }

    /// 提供 Swagger UI 和 `openapi.json`。挂载路径和开关见 `[openapi]`。
    #[cfg(feature = "openapi")]
    pub fn openapi(mut self, doc: silent_openapi::openapi::OpenApi) -> Self {
        self.openapi = Some(doc);
        self
    }

    /// 前端静态资源：命中不了的路径回退到 `index.html`。
    pub fn assets(mut self, source: impl AssetSource) -> Self {
        self.assets = Some(Arc::new(source));
        self
    }

    /// 连库、装配中间件和路由。不做的事：不监听端口、不初始化日志。
    pub async fn build(self) -> Result<App, BootError> {
        let Self {
            config,
            migrators,
            routes,
            #[cfg(feature = "scheduler")]
            job_registry,
            #[cfg(feature = "openapi")]
            openapi,
            assets,
        } = self;
        config.validate()?;
        let production = config.app.env.is_production();
        let db = DbRegistry::new(
            connect::connect(&ConnectOptions::from_config(&config.database, production)).await?,
        );

        if matches!(config.database.migrate.auto_apply, AutoApply::Always) {
            let report = MigrationRunner::default()
                .lock_timeout(config.database.migrate.lock_timeout.into())
                .up(db.db(), &migrators.framework, &migrators.app, None)
                .await?;
            tracing::info!(
                framework = report.framework.applied.len(),
                app = report.app.applied.len(),
                "migrations applied at startup"
            );
        }

        let readiness = Arc::new(Readiness::new(
            db.clone(),
            migrators.framework.clone(),
            migrators.app.clone(),
        ));
        // 认证：启用时建服务、引导管理员、挂中间件和 /api/auth 路由。
        // 没启用 auth feature 时整段不编译；启用了 feature 但配置关着时也不挂，保持 M1 行为。
        #[cfg(feature = "auth")]
        let auth_service = if config.auth.enabled {
            let service = Arc::new(crate::auth::AuthService::with_app(
                db.db().clone(),
                &config.auth,
                &config.rbac,
                config.app.name.clone(),
                config.app.env.as_str().to_owned(),
            ));
            if let Err(e) = service.bootstrap_admin().await {
                tracing::error!(error = %e, "引导默认管理员失败");
            }
            Some(service)
        } else {
            None
        };
        #[cfg(feature = "oidc")]
        let oidc_client = if config.auth.enabled && config.auth.oidc.enabled {
            match crate::auth::OidcClient::new(&config.auth.oidc) {
                Ok(client) => Some(Arc::new(client)),
                Err(e) => {
                    tracing::error!(error = %e, "OIDC 客户端初始化失败");
                    None
                }
            }
        } else {
            None
        };
        // 配置中心：启用时按 Provider 拉远端配置并起轮询，热更新替换 AppState 里的配置。
        #[cfg(feature = "config-center")]
        let config_center = if config.config_center.enabled {
            match build_config_center(&config, &std::env::current_dir().unwrap_or_default()) {
                Ok(center) => {
                    if let Err(e) = center.init().await {
                        tracing::warn!(error = %e, "配置中心初始化失败，使用基础配置");
                    }
                    Some(center)
                }
                Err(e) => {
                    tracing::error!(error = %e, "配置中心装配失败，使用基础配置");
                    None
                }
            }
        } else {
            None
        };
        // 定时任务调度：启用时按配置建调度器，处理函数来自 AppBuilder::job 注册。
        #[cfg(feature = "scheduler")]
        let scheduler = if config.scheduler.enabled {
            let scheduler_config = crate::scheduler::SchedulerConfig {
                instance: config.scheduler.instance_or_default(),
                scan_interval: config.scheduler.scan_interval.into(),
                lock_timeout: config.scheduler.lock_timeout.into(),
                lease: config.scheduler.lease.into(),
            };
            tracing::info!(
                instance = %scheduler_config.instance,
                handlers = ?job_registry.names(),
                "scheduler enabled"
            );
            Some(Arc::new(crate::scheduler::Scheduler::new(
                db.db().clone(),
                job_registry,
                scheduler_config,
            )))
        } else {
            None
        };
        let state = AppState {
            env: config.app.env,
            #[cfg(feature = "config-center")]
            config_center: config_center.clone(),
            config: Arc::new(config.clone()),
            db,
            started_at: chrono::Local::now().naive_local(),
            migrators: Arc::new(migrators),
            dev_reload_script: dev_reload_script(),
            #[cfg(feature = "auth")]
            auth_service: auth_service.clone(),
            #[cfg(feature = "scheduler")]
            scheduler: scheduler.clone(),
        };
        #[cfg(feature = "openapi")]
        let openapi_doc = openapi.clone();
        let router = assemble(
            &config,
            #[cfg(feature = "openapi")]
            openapi,
            assets,
            routes,
            state.dev_reload_script.clone(),
            #[cfg(feature = "auth")]
            auth_service.clone(),
            #[cfg(feature = "oidc")]
            oidc_client.clone(),
            #[cfg(feature = "config-center")]
            config_center.clone(),
        );
        let router = router
            .with_state(state.clone())
            .with_state(readiness.clone());
        #[cfg(feature = "auth")]
        let router = if let Some(service) = &auth_service {
            router.with_state(service.clone())
        } else {
            router
        };
        #[cfg(feature = "oidc")]
        let router = if let Some(client) = &oidc_client {
            router.with_state(client.clone())
        } else {
            router
        };
        Ok(App {
            config: state.config.clone(),
            state,
            router,
            readiness,
            #[cfg(feature = "openapi")]
            openapi_doc,
            #[cfg(feature = "config-center")]
            config_center,
            #[cfg(feature = "scheduler")]
            scheduler,
        })
    }
}

/// 装配中间件和路由，还没注入状态。
#[allow(clippy::too_many_arguments)]
fn assemble(
    config: &AppConfig,
    #[cfg(feature = "openapi")] openapi: Option<silent_openapi::openapi::OpenApi>,
    assets: Option<Arc<dyn AssetSource>>,
    extra: Vec<Route>,
    dev_reload_script: Option<String>,
    #[cfg(feature = "auth")] auth_service: Option<Arc<crate::auth::AuthService>>,
    #[cfg(feature = "oidc")] oidc_client: Option<Arc<crate::auth::OidcClient>>,
    #[cfg(feature = "config-center")] config_center: Option<
        Arc<crate::config_center::ConfigCenter>,
    >,
) -> Route {
    let mut root = Route::new_root().hook(TraceId).hook(Logger::new());
    if !config.cors.allowed_origins.is_empty() {
        root = root.hook(cors(config));
    }
    // 错误处理在压缩和超时外面：超时、handler 里的错误都经过它。
    let root = root
        .hook(ErrorHandler)
        .hook(Timeout::new(Duration::from(config.server.request_timeout)));
    #[cfg(feature = "compression")]
    let root = root.hook(silent::middlewares::Compression::default());
    // Session 中间件挂在最前面（hook_first）：Auth 中间件要读 Session 里的登录态，
    // 必须在它之前执行。Session 加载失败走 Silent 默认响应（500 级别），可接受。
    #[cfg(feature = "auth")]
    let mut root = root;
    #[cfg(feature = "auth")]
    if auth_service.is_some() {
        // 顺序：CookieMiddleware（填充 CookieJar）→ SessionMiddleware → Auth。
        // 两者都用 hook_first，后调用的在前，所以先挂 Session 再挂 Cookie。
        // 服务端建路由树时也会自动挂 Cookie，但显式挂上后 TestClient 里也能测 Session。
        // Session 存储用签名 Cookie（数据在 Cookie 里、HMAC 签名防篡改）：
        // 中间件验签通过直接信任 user_id，不查令牌表，和 JWT 路径统一。
        let secret = config.auth.session_secret();
        if config.auth.session_secret.is_empty() && config.auth.jwt.secret.is_empty() {
            tracing::warn!(
                "未配置 auth.session_secret（也未启用 JWT），Session 签名密钥随机生成，重启后登录态失效"
            );
        }
        root.set_session_store(crate::auth::session::SignedCookieStore::new(secret));
        root.check_cookie();
    }
    // 认证中间件在错误处理里面：401 响应自己就是包络，不需要再过 ErrorHandler。
    #[cfg(feature = "auth")]
    let root = if let Some(service) = &auth_service {
        root.hook(crate::auth::Auth::new(service.clone(), config))
    } else {
        root
    };

    // 这些前缀不归前端管：没找到文件就 404，不回退到 index.html。文档关掉时路径照样留着。
    let reserved: Vec<String> = ["api"]
        .into_iter()
        .map(str::to_owned)
        .chain(docs_prefix(config))
        .collect();

    let mut nodes = health::routes();
    #[cfg(feature = "auth")]
    if let Some(service) = &auth_service {
        nodes.push(crate::auth::http::routes(service.clone()));
        #[cfg(feature = "config-center")]
        nodes.push(crate::auth::admin::routes(
            service.clone(),
            config_center.clone(),
        ));
        #[cfg(not(feature = "config-center"))]
        nodes.push(crate::auth::admin::routes(service.clone(), None));
    }
    #[cfg(feature = "data-admin")]
    if let Some(service) = &auth_service {
        let data_admin = Arc::new(crate::data_admin::DataAdminService::new(
            service.db_connection(),
            config.database.url.clone(),
        ));
        nodes.push(crate::data_admin::routes(data_admin));
    }
    #[cfg(feature = "oidc")]
    if let (Some(client), Some(service)) = (&oidc_client, &auth_service) {
        nodes.push(crate::auth::oidc_http::routes(
            client.clone(),
            service.clone(),
        ));
    }
    #[cfg(feature = "openapi")]
    if config.openapi.is_enabled(config.app.env)
        && let Some(doc) = openapi
    {
        // 处理器按完整路径认请求，所以带上 `base_path`；节点名只用最后一段。
        let ui_path = format!("{}{}", config.app.base_path, config.openapi.path);
        match silent_openapi::SwaggerUiHandler::new(&ui_path, doc) {
            Ok(handler) => {
                let segment = config.openapi.path.trim_matches('/');
                nodes.push(swagger_node(segment, handler));
            }
            Err(e) => tracing::error!(error = %e, "Swagger UI 挂载失败"),
        }
    }
    nodes.extend(extra);
    if let Some(assets) = assets {
        let reserved: Vec<&str> = reserved.iter().map(String::as_str).collect();
        nodes.push(assets::spa_route(
            assets,
            "index.html",
            dev_reload_script,
            &reserved,
        ));
    }

    // 有 `base_path` 时节点挂在子路径那个节点下，根上只有它一个子节点。
    if config.app.base_path.is_empty() {
        nodes
            .into_iter()
            .fold(root, |route, node| route.append(node))
    } else {
        let base = nodes
            .into_iter()
            .fold(Route::new(&config.app.base_path), |route, node| {
                route.append(node)
            });
        root.append(base)
    }
}

/// 和 `SwaggerUiHandler::into_route` 相同的节点：`<segment>` 本身、`<segment>/openapi.json`、
/// `<segment>/<path:**>`，只是不再套一层空路径。`segment` 是挂载点的最后一段，例如 `swagger`。
#[cfg(feature = "openapi")]
fn swagger_node(segment: &str, handler: silent_openapi::SwaggerUiHandler) -> Route {
    use silent::prelude::{HandlerGetter, Method};
    Route::new(segment)
        .insert_handler(Method::GET, Arc::new(handler.clone()))
        .insert_handler(Method::HEAD, Arc::new(handler.clone()))
        .append(
            Route::new("<path:**>")
                .insert_handler(Method::GET, Arc::new(handler.clone()))
                .insert_handler(Method::HEAD, Arc::new(handler)),
        )
}

/// OpenAPI 的挂载路径，去掉首尾的 `/`。没启用 `openapi` feature 时没有。
#[cfg(feature = "openapi")]
fn docs_prefix(config: &AppConfig) -> Option<String> {
    Some(config.openapi.path.trim_matches('/').to_owned())
}

#[cfg(not(feature = "openapi"))]
fn docs_prefix(_config: &AppConfig) -> Option<String> {
    None
}

/// `[cors]` 配了来源才有这个中间件，见 [`AppBuilder::build`]。
fn cors(config: &AppConfig) -> Cors {
    let origins = config.cors.allowed_origins.clone();
    let mut cors = Cors::new().methods(CorsType::Any).headers(CorsType::Any);
    if origins.len() == 1 && origins[0] == "*" {
        cors = cors.origin(CorsType::Any);
    } else {
        cors = cors.origin(CorsType::AllowSome(origins));
    }
    cors.credentials(config.cors.allow_credentials)
        .max_age(3600)
}

/// `silent-boot dev` 启动应用时用 `SB_DEV_RELOAD_URL` 告诉它事件脚本的地址，只在 debug 构建里生效。
fn dev_reload_script() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("SB_DEV_RELOAD_URL")
        .ok()
        .filter(|url| !url.is_empty())
}
/// 按 `[config_center]` 配置装配配置中心。
#[cfg(feature = "config-center")]
fn build_config_center(
    config: &AppConfig,
    app_root: &std::path::Path,
) -> Result<Arc<crate::config_center::ConfigCenter>, crate::config_center::ConfigCenterError> {
    use crate::config_center::{ConfigCenter, ConfigProvider};
    let cc = &config.config_center;
    let namespace = cc.namespace_or(&config.app.name);
    let env = config.app.env.as_str().to_owned();
    let provider: Arc<dyn ConfigProvider> = match cc.provider.as_str() {
        "file" => {
            let path = if cc.file_path.is_empty() {
                app_root.join("config").join("app.toml")
            } else {
                app_root.join(&cc.file_path)
            };
            Arc::new(crate::config_center::FileProvider::new(
                path, namespace, env,
            ))
        }
        "http" => Arc::new(crate::config_center::HttpProvider::new(
            cc.http_url.clone(),
            namespace,
            env,
            cc.http_timeout.0,
        )),
        _ => Arc::new(crate::config_center::NoneProvider),
    };
    Ok(Arc::new(ConfigCenter::with_retry(
        config.clone(),
        provider,
        app_root.to_path_buf(),
        cc.retry_interval.0,
    )))
}
