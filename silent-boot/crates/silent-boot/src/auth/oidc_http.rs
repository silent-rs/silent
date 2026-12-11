//! OIDC HTTP 接口：`GET /api/auth/oidc/login` 跳转到 IdP，
//! `GET /api/auth/oidc/callback` 处理回调并跳回前端。见 `docs/design.md` §7.5。
//!
//! 流程状态（state、nonce、verifier）只存哈希进短期 HttpOnly Cookie，
//! 回调时比对哈希、校验 state、验签 ID Token，成功后签发本站令牌并跳回前端。
#[cfg(feature = "oidc")]
use serde::Deserialize;
#[cfg(feature = "oidc")]
use silent::extractor::{Query, State};
#[cfg(feature = "oidc")]
use silent::header::SET_COOKIE;
use silent::prelude::Route;
#[cfg(feature = "oidc")]
use silent::{Request, Response, Result};
#[cfg(feature = "oidc")]
use std::sync::Arc;

#[cfg(feature = "oidc")]
use super::middleware::{build_cookie, clear_cookie, cookie_value, request_context};
#[cfg(feature = "oidc")]
use super::oidc::{
    OIDC_FLOW_TTL_SECS, OIDC_NONCE_COOKIE, OIDC_STATE_COOKIE, OIDC_VERIFIER_COOKIE, OidcClient,
    flow_value_matches, hash_flow_value,
};
#[cfg(feature = "oidc")]
use super::service::AuthService;
#[cfg(feature = "oidc")]
use crate::config::Env;

/// 回调查询参数。
#[cfg(feature = "oidc")]
#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    /// 授权码。
    pub code: Option<String>,
    /// CSRF state。
    pub state: Option<String>,
    /// IdP 返回的错误。
    pub error: Option<String>,
}

/// `/api/auth/oidc` 路由。需要 `oidc` feature 且 `[auth.oidc] enabled = true`。
#[cfg(feature = "oidc")]
pub fn routes(oidc: Arc<OidcClient>, auth: Arc<AuthService>) -> Route {
    Route::new("api")
        .append(
            Route::new("auth").append(
                Route::new("oidc")
                    .append(Route::new("login").get(login))
                    .append(Route::new("callback").get(callback)),
            ),
        )
        .with_state(oidc)
        .with_state(auth)
}

/// 发起登录：生成授权 URL，存流程 Cookie，302 跳到 IdP。
///
/// Cookie 策略：state 存哈希（回调比对哈希即可，不需要明文）；
/// nonce 和 PKCE verifier 存明文——回调验签和换码必须用明文，哈希不可逆。
/// 三个都是 HttpOnly、10 分钟过期、只在本浏览器里，泄漏面和直接存明文的 session 流程一致。
#[cfg(feature = "oidc")]
async fn login(
    req: Request,
    (State(oidc), State(auth)): (State<Arc<OidcClient>>, State<Arc<AuthService>>),
) -> Result<Response> {
    let authorize = oidc.authorize_url().await?;
    let (secure, same_site) = cookie_attrs(&auth, &req);
    let mut res = Response::redirect(&authorize.url)?;
    res.headers_mut().append(
        SET_COOKIE,
        build_cookie(
            OIDC_STATE_COOKIE,
            &hash_flow_value(&authorize.state),
            OIDC_FLOW_TTL_SECS,
            secure,
            &same_site,
            true,
        )
        .parse()
        .unwrap(),
    );
    for (name, plain) in [
        (OIDC_NONCE_COOKIE, &authorize.nonce),
        (OIDC_VERIFIER_COOKIE, &authorize.verifier),
    ] {
        res.headers_mut().append(
            SET_COOKIE,
            build_cookie(name, plain, OIDC_FLOW_TTL_SECS, secure, &same_site, true)
                .parse()
                .unwrap(),
        );
    }
    Ok(res)
}

/// 回调的提取器元组：两个 State 加查询参数。
#[cfg(feature = "oidc")]
type CallbackArgs = (
    (State<Arc<OidcClient>>, State<Arc<AuthService>>),
    Query<CallbackQuery>,
);

/// 回调：比对 state，换码验签，签发本站令牌，跳回前端。
#[cfg(feature = "oidc")]
async fn callback(
    mut req: Request,
    ((State(oidc), State(auth)), Query(query)): CallbackArgs,
) -> Result<Response> {
    let (secure, same_site) = cookie_attrs(&auth, &req);
    let fail = |res: &mut Response| {
        for name in [OIDC_STATE_COOKIE, OIDC_NONCE_COOKIE, OIDC_VERIFIER_COOKIE] {
            res.headers_mut().append(
                SET_COOKIE,
                clear_cookie(name, secure, &same_site).parse().unwrap(),
            );
        }
    };
    let redirect_target = post_login_redirect(&oidc, &req);
    let fail_response = |message: &str| -> Response {
        let mut res = Response::redirect(&format!("{redirect_target}?oidc_error={message}"))
            .unwrap_or_else(|_| Response::empty());
        fail(&mut res);
        res
    };
    if let Some(error) = &query.error {
        tracing::warn!(error = %error, "OIDC 回调返回错误");
        return Ok(fail_response("provider_error"));
    }
    let (Some(code), Some(state)) = (query.code.as_deref(), query.state.as_deref()) else {
        return Ok(fail_response("missing_params"));
    };
    let stored_state = cookie_value(&req, OIDC_STATE_COOKIE);
    let nonce_plain = cookie_value(&req, OIDC_NONCE_COOKIE);
    let verifier_plain = cookie_value(&req, OIDC_VERIFIER_COOKIE);
    let (Some(stored_state), Some(nonce_plain), Some(verifier_plain)) =
        (stored_state, nonce_plain, verifier_plain)
    else {
        return Ok(fail_response("missing_flow_cookie"));
    };
    if !flow_value_matches(state, &stored_state) {
        tracing::warn!("OIDC 回调 state 不匹配");
        return Ok(fail_response("state_mismatch"));
    }
    let ctx = request_context(&auth, &req);
    let db = auth_db(&auth);
    let (user_id, tokens) = match oidc
        .callback(&auth, &db, code, &nonce_plain, &verifier_plain, &ctx)
        .await
    {
        Ok(pair) => pair,
        Err(e) => {
            tracing::warn!(error = %e, "OIDC 回调处理失败");
            return Ok(fail_response("callback_failed"));
        }
    };
    let version = auth.current_rbac_version().await.unwrap_or(0);
    super::session::store_login_session(&mut req, &user_id, &tokens, version);
    let mut res = Response::redirect(&redirect_target)?;
    let access_max_age = (tokens.access_expires_at - chrono::Local::now().naive_local())
        .num_seconds()
        .max(0) as u64;
    let refresh_max_age = (tokens.refresh_expires_at - chrono::Local::now().naive_local())
        .num_seconds()
        .max(0) as u64;
    res.headers_mut().append(
        SET_COOKIE,
        build_cookie(
            &auth.config().cookie_name,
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
        build_cookie(
            &auth.config().refresh_cookie_name,
            &tokens.refresh_token,
            refresh_max_age,
            secure,
            &same_site,
            true,
        )
        .parse()
        .unwrap(),
    );
    for name in [OIDC_STATE_COOKIE, OIDC_NONCE_COOKIE, OIDC_VERIFIER_COOKIE] {
        res.headers_mut().append(
            SET_COOKIE,
            clear_cookie(name, secure, &same_site).parse().unwrap(),
        );
    }
    Ok(res)
}

#[cfg(feature = "oidc")]
fn post_login_redirect(oidc: &OidcClient, req: &Request) -> String {
    if !oidc.config().post_login_redirect.is_empty() {
        return oidc.config().post_login_redirect.clone();
    }
    req.get_state::<crate::app::AppState>()
        .map(|state| {
            if state.config.app.base_path.is_empty() {
                "/".to_owned()
            } else {
                format!("{}/", state.config.app.base_path)
            }
        })
        .unwrap_or_else(|_| "/".to_owned())
}

#[cfg(feature = "oidc")]
fn cookie_attrs(auth: &AuthService, req: &Request) -> (bool, String) {
    let env = req
        .get_state::<crate::app::AppState>()
        .map(|state| state.env)
        .unwrap_or(Env::Production);
    (
        auth.config().cookie_secure_for(env),
        auth.config().cookie_same_site.clone(),
    )
}

#[cfg(feature = "oidc")]
fn auth_db(auth: &AuthService) -> sea_orm::DatabaseConnection {
    auth.db_connection()
}
