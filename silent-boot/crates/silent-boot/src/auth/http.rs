//! 认证 HTTP 接口：登录、刷新、登出、当前用户。挂在 `/api/auth` 下。
//!
//! 令牌同时通过响应体和 HttpOnly Cookie 下发：响应体给非浏览器客户端（移动端、脚本），
//! Cookie 给浏览器（前端不用自己存令牌，页面刷新后靠 Cookie 续上）。
//! 两个 Cookie 的 `Secure`/`SameSite` 按 `[auth]` 配置，生产环境默认 Secure。
use super::middleware::{
    clear_cookie, extract_access_token, extract_refresh_token, request_context,
};
use super::service::AuthService;
use super::user::CurrentUser;
use crate::config::Env;
use crate::web::error::Envelope;
use crate::web::extract::ValidatedJson;
use serde::{Deserialize, Serialize};
use silent::extractor::State;
use silent::header::SET_COOKIE;
use silent::prelude::Route;
use silent::{Request, Response, Result};
use std::sync::Arc;

/// 登录请求。
#[derive(Debug, Deserialize, validator::Validate)]
#[serde(rename_all = "camelCase")]
pub struct LoginDto {
    /// 用户名。
    #[validate(length(min = 1, max = 64))]
    pub username: String,
    /// 密码。
    #[validate(length(min = 1, max = 128))]
    pub password: String,
}

/// 登录/刷新成功返回给客户端的令牌对。明文只在这里出现，服务端只存哈希。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenDto {
    /// 访问令牌。
    pub access_token: String,
    /// 刷新令牌。
    pub refresh_token: String,
    /// 令牌类型，固定 `Bearer`。
    pub token_type: String,
    /// 访问令牌剩余秒数。
    pub expires_in: u64,
}

/// 当前用户信息。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeDto {
    /// 用户 ID。
    pub user_id: String,
    /// 登录名。
    pub username: String,
    /// 显示名。
    pub nickname: Option<String>,
    /// 主组 ID。
    pub group_id: Option<String>,
    /// 角色编码。
    pub roles: Vec<String>,
    /// 权限码。
    pub perms: Vec<String>,
    /// 数据范围。
    pub data_scope: i8,
}

impl From<&CurrentUser> for MeDto {
    fn from(user: &CurrentUser) -> Self {
        Self {
            user_id: user.user_id.clone(),
            username: user.username.clone(),
            nickname: user.nickname.clone(),
            group_id: user.group_id.clone(),
            roles: user.roles.iter().cloned().collect(),
            perms: user.perms.iter().cloned().collect(),
            data_scope: user.data_scope,
        }
    }
}

/// `/api/auth` 路由：登录、刷新、登出、当前用户。
pub fn routes(service: Arc<AuthService>) -> Route {
    // 同一节点同一方法只能挂一个 handler，login/refresh/logout 都是 POST，必须拆子节点。
    Route::new("api")
        .append(
            Route::new("auth")
                .append(Route::new("login").post(login))
                .append(Route::new("refresh").post(refresh))
                .append(Route::new("logout").post(logout))
                .append(Route::new("me").get(me)),
        )
        .with_state(service)
}

/// 登录：`POST /api/auth/login`。成功返回令牌对（响应体 + Cookie）。
async fn login(
    mut req: Request,
    (State(service), ValidatedJson(input)): (State<Arc<AuthService>>, ValidatedJson<LoginDto>),
) -> Result<Response> {
    let ctx = request_context(&service, &req);
    let outcome = service
        .login(&input.username, &input.password, &ctx)
        .await?;
    let version = service.current_rbac_version().await.unwrap_or(0);
    super::session::store_login_session(&mut req, &outcome.user.user_id, &outcome.tokens, version);
    Ok(token_response(&service, &outcome.tokens, &req))
}

/// 刷新：`POST /api/auth/refresh`。用 refresh 令牌换一对新令牌（旧 refresh 立即撤销）。
async fn refresh(mut req: Request, State(service): State<Arc<AuthService>>) -> Result<Response> {
    let cookie_name = service.config().refresh_cookie_name.clone();
    let plain = super::session::refresh_token_from_session(&req)
        .or_else(|| extract_refresh_token(&req, &cookie_name));
    let Some(plain) = plain else {
        return Ok(unauthorized());
    };
    let ctx = request_context(&service, &req);
    match service.refresh(&plain, &ctx).await? {
        Some(outcome) => {
            let version = service.current_rbac_version().await.unwrap_or(0);
            super::session::store_login_session(
                &mut req,
                &outcome.user.user_id,
                &outcome.tokens,
                version,
            );
            Ok(token_response(&service, &outcome.tokens, &req))
        }
        None => Ok(unauthorized()),
    }
}

/// 登出：`POST /api/auth/logout`。撤销两个令牌并清 Cookie。需要登录（中间件已拦）。
async fn logout(
    mut req: Request,
    (State(service), user): (State<Arc<AuthService>>, CurrentUser),
) -> Result<Response> {
    let access_cookie = service.config().cookie_name.clone();
    let refresh_cookie = service.config().refresh_cookie_name.clone();
    let access_plain = super::session::access_token_from_session(&req)
        .or_else(|| extract_access_token(&req, &access_cookie));
    let refresh_plain = super::session::refresh_token_from_session(&req)
        .or_else(|| extract_refresh_token(&req, &refresh_cookie));
    super::session::destroy_session(&mut req);
    service
        .logout(access_plain.as_deref(), refresh_plain.as_deref())
        .await?;
    let _ = user;
    let mut res = Response::json(&Envelope::ok(serde_json::Value::Null));
    let (secure, same_site) = cookie_attrs(&service, &req);
    res.headers_mut().append(
        SET_COOKIE,
        clear_cookie(&access_cookie, secure, &same_site)
            .parse()
            .unwrap(),
    );
    res.headers_mut().append(
        SET_COOKIE,
        clear_cookie(&refresh_cookie, secure, &same_site)
            .parse()
            .unwrap(),
    );
    Ok(res)
}

/// 当前用户：`GET /api/auth/me`。
async fn me(user: CurrentUser) -> Result<Envelope<MeDto>> {
    Ok(Envelope::ok(MeDto::from(&user)))
}

fn unauthorized() -> Response {
    let envelope = crate::web::error::AppError::Unauthorized.to_envelope();
    Response::json(&envelope).with_status(silent::StatusCode::UNAUTHORIZED)
}

/// 令牌对的响应：包络 + 两个 HttpOnly Cookie。
fn token_response(
    service: &AuthService,
    tokens: &super::token::TokenPair,
    req: &Request,
) -> Response {
    let expires_in = (tokens.access_expires_at - chrono::Local::now().naive_local())
        .num_seconds()
        .max(0) as u64;
    let dto = TokenDto {
        access_token: tokens.access_token.clone(),
        refresh_token: tokens.refresh_token.clone(),
        token_type: "Bearer".to_owned(),
        expires_in,
    };
    let mut res = Response::json(&Envelope::ok(dto));
    let (secure, same_site) = cookie_attrs(service, req);
    let access_max_age = (tokens.access_expires_at - chrono::Local::now().naive_local())
        .num_seconds()
        .max(0) as u64;
    let refresh_max_age = (tokens.refresh_expires_at - chrono::Local::now().naive_local())
        .num_seconds()
        .max(0) as u64;
    res.headers_mut().append(
        SET_COOKIE,
        super::middleware::build_cookie(
            &service.config().cookie_name,
            &tokens.access_token,
            access_max_age,
            secure,
            &same_site,
            true,
        )
        .parse()
        .unwrap(),
    );
    res.headers_mut().append(
        SET_COOKIE,
        super::middleware::build_cookie(
            &service.config().refresh_cookie_name,
            &tokens.refresh_token,
            refresh_max_age,
            secure,
            &same_site,
            true,
        )
        .parse()
        .unwrap(),
    );
    res
}

fn cookie_attrs(service: &AuthService, req: &Request) -> (bool, String) {
    // 环境从请求状态里取不到配置时按生产处理（更安全的一侧）。
    let env = req
        .get_state::<crate::app::AppState>()
        .map(|state| state.env)
        .unwrap_or(Env::Production);
    (
        service.config().cookie_secure_for(env),
        service.config().cookie_same_site.clone(),
    )
}
