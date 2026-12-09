//! 登录态 Session：把令牌对存进服务端 Session，浏览器只带 Session Cookie。
//!
//! 设计（见 `docs/design.md` §7.2）：
//! - Session 里存 `user_id` + access/refresh 令牌明文（Session 数据在服务端存储里，
//!   Cookie 里只有随机 ID，泄漏 Cookie 等于泄漏会话，和直接存令牌 Cookie 一样需要保护）；
//! - Auth 中间件优先从 Session 取令牌，取不到再走 `Authorization: Bearer` / 令牌 Cookie
//!   （兼容 API 客户端和脚本）；
//! - 登录、刷新、OIDC 回调成功后写 Session；登出销毁 Session 并撤销令牌；
//! - Session 存储默认用 saysion 的 `MemoryStore`（单机）；多节点部署时换成
//!   DB/Redis 实现的 `SessionStore`（见 `docs/design.md` §7.4 的失效机制同样适用）。
use super::token::TokenPair;
use crate::web::error::AppError;
use silent::Request;
use silent::extractor::FromRequest;
use silent::prelude::SessionExt;

/// Session 里存登录态的键。
pub const SESSION_USER_ID: &str = "sb_user_id";
/// Session 里存 access 令牌的键。
pub const SESSION_ACCESS_TOKEN: &str = "sb_access_token";
/// Session 里存 refresh 令牌的键。
pub const SESSION_REFRESH_TOKEN: &str = "sb_refresh_token";

/// 把一对新令牌写进当前请求的 Session（登录/刷新/OIDC 回调成功后调用）。
///
/// Session 中间件会在 handler 返回后把变更回写存储并重发 Cookie，
/// 所以这里只需要改请求扩展里的 Session。
pub fn store_login_session(req: &mut Request, user_id: &str, tokens: &TokenPair) {
    let session = req.sessions_mut();
    let _ = session.insert(SESSION_USER_ID, user_id);
    let _ = session.insert(SESSION_ACCESS_TOKEN, tokens.access_token.clone());
    let _ = session.insert(SESSION_REFRESH_TOKEN, tokens.refresh_token.clone());
}

/// 从当前请求的 Session 里取登录态（Auth 中间件用）。
///
/// 返回 `(user_id, access_token, refresh_token)`；Session 里没有登录态时是 `None`。
pub fn login_from_session(req: &Request) -> Option<(String, String, String)> {
    let user_id: String = req.session(SESSION_USER_ID)?;
    let access: String = req.session(SESSION_ACCESS_TOKEN)?;
    let refresh: String = req.session(SESSION_REFRESH_TOKEN)?;
    Some((user_id, access, refresh))
}

/// 销毁当前请求的 Session（登出时调用）。中间件在 handler 返回后会回写，
/// 销毁标记会让存储删除这条 Session。
pub fn destroy_session(req: &mut Request) {
    let session = req.sessions_mut();
    session.destroy();
}

/// 从 Session 里取 access 令牌。Auth 中间件优先用它，取不到再走 Bearer/Cookie。
pub fn access_token_from_session(req: &Request) -> Option<String> {
    req.session::<String>(SESSION_ACCESS_TOKEN)
}

/// 从 Session 里取 refresh 令牌。刷新接口优先用它。
pub fn refresh_token_from_session(req: &Request) -> Option<String> {
    req.session::<String>(SESSION_REFRESH_TOKEN)
}

/// 登录态提取器：和 [`super::user::CurrentUser`] 一样从请求扩展取，
/// 只是语义上强调「来自 Session」。业务代码用 `CurrentUser` 即可，这里保留给
/// 需要区分来源的场景（例如登出时同时清 Session）。
pub struct SessionUser(pub super::user::CurrentUser);

#[async_trait::async_trait]
impl FromRequest for SessionUser {
    type Rejection = AppError;

    async fn from_request(req: &mut Request) -> Result<Self, Self::Rejection> {
        let user = req
            .extensions()
            .get::<super::user::CurrentUser>()
            .cloned()
            .ok_or(AppError::Unauthorized)?;
        Ok(Self(user))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silent::extractor::FromRequest;

    #[test]
    fn login_state_roundtrips_through_session() {
        let mut req = Request::empty();
        let tokens = TokenPair {
            access_token: "access-plain".to_owned(),
            refresh_token: "refresh-plain".to_owned(),
            access_expires_at: chrono::Local::now().naive_local(),
            refresh_expires_at: chrono::Local::now().naive_local(),
        };
        store_login_session(&mut req, "user-1", &tokens);
        let (user_id, access, refresh) = login_from_session(&req).expect("login state");
        assert_eq!(user_id, "user-1");
        assert_eq!(access, "access-plain");
        assert_eq!(refresh, "refresh-plain");
        assert_eq!(
            access_token_from_session(&req).as_deref(),
            Some("access-plain")
        );
        assert_eq!(
            refresh_token_from_session(&req).as_deref(),
            Some("refresh-plain")
        );
    }

    #[test]
    fn empty_session_has_no_login_state() {
        let req = Request::empty();
        assert!(login_from_session(&req).is_none());
        assert!(access_token_from_session(&req).is_none());
    }

    #[tokio::test]
    async fn session_user_extractor_reads_current_user() {
        let mut req = Request::empty();
        req.extensions_mut()
            .insert(super::super::user::CurrentUser {
                user_id: "u1".to_owned(),
                username: "alice".to_owned(),
                nickname: None,
                group_id: None,
                roles: Default::default(),
                perms: Default::default(),
                data_scope: 5,
                group_ids: Default::default(),
                access_token: None,
            });
        let SessionUser(user) = SessionUser::from_request(&mut req).await.expect("user");
        assert_eq!(user.username, "alice");
    }
}
