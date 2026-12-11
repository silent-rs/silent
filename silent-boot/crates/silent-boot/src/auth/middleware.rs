//! 认证中间件：解析令牌（`Authorization: Bearer` 或 HttpOnly Cookie），
//! 加载 [`CurrentUser`] 写进请求扩展。见 `docs/design.md` §7.2。
//!
//! 默认拒绝：`/api/*` 下的请求没有有效令牌直接返回 401 包络。
//! 白名单（不要求登录）：登录、刷新、OIDC 登录/回调、健康检查、OpenAPI、静态资源，
//! 以及配置 `auth.public_paths` 里写的前缀。
//!
//! 中间件按 `rbac.version_poll_interval` 节流比对 `rbac_version`，
//! 版本变化时清本节点缓存，保证角色变更在目标时间内全副本生效（§7.4）。
use super::service::{AuthService, RequestContext};
use super::user::CurrentUser;
use crate::config::AppConfig;
use crate::web::error::AppError;
use silent::header::{AUTHORIZATION, COOKIE};
use silent::{Handler, MiddleWareHandler, Next, Request, Response, Result as SilentResult};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;

/// 认证中间件。挂在根路由上（`AppBuilder` 在启用 auth 时自动挂），对白名单外的 `/api/*` 默认拒绝。
#[derive(Clone)]
pub struct Auth {
    service: Arc<AuthService>,
    /// 不需要登录的路径前缀（已去掉 `base_path`）。
    public_prefixes: Vec<String>,
    /// 上次比对 rbac_version 的时刻。
    last_poll: Arc<RwLock<Option<Instant>>>,
    /// 比对间隔。
    poll_interval: std::time::Duration,
}

impl Auth {
    /// 用认证服务和应用配置建中间件。
    pub fn new(service: Arc<AuthService>, config: &AppConfig) -> Self {
        let mut public_prefixes = vec![
            "/api/auth/login".to_owned(),
            "/api/auth/refresh".to_owned(),
            "/api/auth/oidc/login".to_owned(),
            "/api/auth/oidc/callback".to_owned(),
            "/healthz".to_owned(),
            "/readyz".to_owned(),
        ];
        if config.openapi.is_enabled(config.app.env) {
            public_prefixes.push(config.openapi.path.clone());
        }
        for path in &config.auth.public_paths {
            public_prefixes.push(path.clone());
        }
        Self {
            service,
            public_prefixes,
            last_poll: Arc::new(RwLock::new(None)),
            poll_interval: config.rbac.version_poll_interval.0,
        }
    }

    /// 这个路径是否不需要登录。
    pub fn is_public(&self, path: &str) -> bool {
        self.public_prefixes
            .iter()
            .any(|prefix| path == prefix || path.starts_with(&format!("{prefix}/")))
    }

    async fn maybe_poll_version(&self) {
        let should_poll = {
            let last = self.last_poll.read().await;
            match *last {
                None => true,
                Some(at) => at.elapsed() >= self.poll_interval,
            }
        };
        if !should_poll {
            return;
        }
        {
            let mut last = self.last_poll.write().await;
            *last = Some(Instant::now());
        }
        if let Err(e) = self.service.refresh_version().await {
            tracing::warn!(error = %e, "比对 rbac_version 失败");
        }
    }
}

#[async_trait::async_trait]
impl MiddleWareHandler for Auth {
    async fn handle(&self, mut req: Request, next: &Next) -> SilentResult<Response> {
        let path = req.uri().path().to_owned();
        // base_path 在路由层处理，中间件看到的是完整路径；白名单按去掉 base_path 后的路径比对。
        // 这里直接按完整路径比对后缀：公开前缀都是以 /api 或 /healthz 等开头，
        // 带 base_path 时完整路径是 /admin/api/...，用 ends_with 风格的包含判断兜底。
        if self.is_public_path(&path) {
            return next.call(req).await;
        }
        // 非 /api 路径（静态资源、页面）不拦：前端页面本身不含敏感数据，接口才需要登录。
        if !is_api_path(&path) {
            return next.call(req).await;
        }
        self.maybe_poll_version().await;
        // 统一认证路径：三条来源都汇聚到 user_id，再走同一份权限快照。
        // 1) Session（签名 Cookie，浏览器登录态）：验签通过直接信任 user_id，不查令牌表；
        // 2) Bearer JWT（App 等无 Cookie 客户端）：本地验签拿 sub，不查令牌表；
        // 3) 不透明 Bearer / 令牌 Cookie：查库校验（兼容旧客户端）。
        let user = match super::session::user_id_from_session(&req) {
            Some(user_id) => {
                // Session 版本比对：登录时的 rbac_version 与当前不一致说明已被强制失效。
                let session_version = super::session::rbac_version_from_session(&req);
                let current_version = self.service.current_rbac_version().await.unwrap_or(0);
                if session_version.is_some_and(|v| v != current_version) {
                    Ok(None)
                } else {
                    self.service.current_user_by_id(&user_id).await
                }
            }
            None => {
                let plain = extract_access_token(&req, &self.service.config().cookie_name);
                match plain {
                    Some(plain) => {
                        #[cfg(feature = "jwt")]
                        let jwt_user = self.service.tokens().jwt_user_id_checked(&plain).await;
                        #[cfg(not(feature = "jwt"))]
                        let jwt_user: Option<String> = None;
                        match jwt_user {
                            Some(user_id) => {
                                let mut u = self.service.current_user_by_id(&user_id).await?;
                                if let Some(user) = &mut u {
                                    user.access_token = Some(plain);
                                }
                                Ok(u)
                            }
                            None => self.service.current_user(&plain).await,
                        }
                    }
                    None => Ok(None),
                }
            }
        };
        let Some(mut user) = user? else {
            return Ok(unauthorized_response());
        };
        {
            user.access_token = user
                .access_token
                .or_else(|| super::session::access_token_from_session(&req));
            req.extensions_mut().insert(user.clone());
            // 写操作记操作日志：计时 + 结果。读操作（GET/HEAD/OPTIONS）不记，避免日志爆炸。
            let method = req.method().as_str().to_owned();
            let is_write = !matches!(method.as_str(), "GET" | "HEAD" | "OPTIONS");
            let started = std::time::Instant::now();
            let ctx = request_context(&self.service, &req);
            let module = module_of_path(&path);
            let operation = format!("{method} {path}");
            let res = next.call(req).await;
            if is_write {
                let duration_ms = started.elapsed().as_millis() as i64;
                let (result, error_message_owned) = match &res {
                    Ok(resp) if resp.status().is_success() => ("success", None),
                    Ok(resp) => ("failure", Some(resp.status().as_str().to_owned())),
                    Err(e) => ("failure", Some(e.message().to_owned())),
                };
                let error_message = error_message_owned.as_deref();
                self.service
                    .record_operation(&super::service::OperationLogEntry {
                        user_id: Some(user.user_id.clone()),
                        username: Some(user.username.clone()),
                        module,
                        operation: Some(operation),
                        method,
                        path,
                        ctx,
                        result: result.to_owned(),
                        error_message: error_message.map(str::to_owned),
                        duration_ms,
                    })
                    .await;
            }
            res
        }
    }
}

impl Auth {
    fn is_public_path(&self, path: &str) -> bool {
        if self.is_public(path) {
            return true;
        }
        // 带 base_path 时完整路径带前缀，例如 /admin/api/auth/login。
        // 把每个公开前缀当后缀试一次。
        self.public_prefixes.iter().any(|prefix| {
            path.ends_with(prefix.as_str())
                || path
                    .split('/')
                    .collect::<Vec<_>>()
                    .join("/")
                    .ends_with(prefix.as_str())
        })
    }
}

/// 从路径里取模块名：`/api/<module>/...` 的第二段（带 base_path 时找 `api` 后的第一段）。
fn module_of_path(path: &str) -> Option<String> {
    let mut segments = path.split('/').filter(|s| !s.is_empty());
    // 跳到 api 段之后的第一段即模块名。
    for seg in segments.by_ref() {
        if seg == "api" {
            return segments.next().map(str::to_owned);
        }
    }
    None
}

/// 是否是 `/api/*` 路径（带 base_path 时是 `.../api/...`）。
pub fn is_api_path(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/") || path.contains("/api/")
}

/// 从请求里取 access 令牌：优先 `Authorization: Bearer`，其次 Cookie。
pub fn extract_access_token(req: &Request, cookie_name: &str) -> Option<String> {
    if let Some(value) = req.headers().get(AUTHORIZATION)
        && let Ok(text) = value.to_str()
    {
        let text = text.trim();
        if let Some(token) = text
            .strip_prefix("Bearer ")
            .or_else(|| text.strip_prefix("bearer "))
        {
            let token = token.trim();
            if !token.is_empty() {
                return Some(token.to_owned());
            }
        }
    }
    cookie_value(req, cookie_name)
}

/// 从请求里取 refresh 令牌（Cookie 或 `X-Refresh-Token` 头）。
pub fn extract_refresh_token(req: &Request, cookie_name: &str) -> Option<String> {
    if let Some(value) = req.headers().get("x-refresh-token")
        && let Ok(text) = value.to_str()
    {
        let text = text.trim();
        if !text.is_empty() {
            return Some(text.to_owned());
        }
    }
    cookie_value(req, cookie_name)
}

/// 从 `Cookie` 头里取一个值。手写解析，不依赖 silent 的 cookie feature：
/// 框架只需要读自己写的两个 Cookie，解析规则按 RFC 6265 的常见子集。
pub fn cookie_value(req: &Request, name: &str) -> Option<String> {
    let header = req.headers().get(COOKIE)?.to_str().ok()?;
    for part in header.split(';') {
        let part = part.trim();
        if let Some((key, value)) = part.split_once('=')
            && key.trim() == name
        {
            let value = value.trim().trim_matches('"');
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

/// 拼一个 `Set-Cookie` 头的值。
pub fn build_cookie(
    name: &str,
    value: &str,
    max_age_secs: u64,
    secure: bool,
    same_site: &str,
    http_only: bool,
) -> String {
    let mut cookie = format!("{name}={value}; Path=/; Max-Age={max_age_secs}");
    if http_only {
        cookie.push_str("; HttpOnly");
    }
    if secure {
        cookie.push_str("; Secure");
    }
    cookie.push_str(&format!("; SameSite={}", same_site));
    cookie
}

/// 清除 Cookie 的 `Set-Cookie` 值（登出时用）。
pub fn clear_cookie(name: &str, secure: bool, same_site: &str) -> String {
    build_cookie(name, "", 0, secure, same_site, true)
}

/// 从请求里组装登录上下文：真实 IP（按可信代理解析）、UA、trace_id。
///
/// 直连对端从 `x-real-ip` 头取——Silent 的服务端在建请求时已经把 TCP 对端写进这个头
/// （`set_remote`），TestClient 也写了 `127.0.0.1:0`。这里不调 `req.remote()`（解析失败会 panic），
/// 自己解析，解析不了就当没有对端。
pub fn request_context(service: &AuthService, req: &Request) -> RequestContext {
    let peer = req
        .headers()
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.parse::<std::net::SocketAddr>().ok())
        .map(|addr| addr.ip())
        .or_else(|| {
            req.headers()
                .get("x-real-ip")
                .and_then(|value| value.to_str().ok())
                .and_then(|text| text.trim().parse::<std::net::IpAddr>().ok())
        });
    let forwarded_for = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let real_ip = req
        .headers()
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let ip = service
        .client_ip(peer, forwarded_for.as_deref(), real_ip.as_deref())
        .map(|ip| ip.to_string());
    let user_agent = req
        .headers()
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let trace_id = req
        .headers()
        .get(crate::web::handler::TRACE_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    RequestContext {
        ip,
        user_agent,
        trace_id,
    }
}

fn unauthorized_response() -> Response {
    let envelope = AppError::Unauthorized.to_envelope();
    Response::json(&envelope).with_status(silent::StatusCode::UNAUTHORIZED)
}

/// 提取器用的当前用户类型别名（从请求扩展取）。
pub type CurrentUserExt = CurrentUser;
