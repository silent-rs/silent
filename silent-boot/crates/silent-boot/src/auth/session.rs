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
use std::sync::Arc;

/// Session 里存登录态的键。
pub const SESSION_USER_ID: &str = "sb_user_id";
/// Session 里存 access 令牌的键。
pub const SESSION_ACCESS_TOKEN: &str = "sb_access_token";
/// Session 里存 refresh 令牌的键。
pub const SESSION_REFRESH_TOKEN: &str = "sb_refresh_token";
/// Session 里存登录时的 rbac_version。强制下线/重置密码会递增版本号，
/// 中间件比对不一致就拒绝（旧 Session 立即失效，不需要查令牌表）。
pub const SESSION_RBAC_VERSION: &str = "sb_rbac_version";

/// 把一对新令牌写进当前请求的 Session（登录/刷新/OIDC 回调成功后调用）。
///
/// Session 中间件会在 handler 返回后把变更回写存储并重发 Cookie，
/// 所以这里只需要改请求扩展里的 Session。
/// `rbac_version` 是登录时刻的版本号，中间件用它判断 Session 是否已被强制失效。
pub fn store_login_session(
    req: &mut Request,
    user_id: &str,
    tokens: &TokenPair,
    rbac_version: i64,
) {
    let session = req.sessions_mut();
    let _ = session.insert(SESSION_USER_ID, user_id);
    let _ = session.insert(SESSION_ACCESS_TOKEN, tokens.access_token.clone());
    let _ = session.insert(SESSION_REFRESH_TOKEN, tokens.refresh_token.clone());
    let _ = session.insert(SESSION_RBAC_VERSION, rbac_version);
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

/// 从 Session 里取 user_id（签名 Cookie 验签通过后才有，中间件统一路径用）。
pub fn user_id_from_session(req: &Request) -> Option<String> {
    req.session::<String>(SESSION_USER_ID)
}

/// 从 Session 里取登录时的 rbac_version（没有则 None，老 Session 按当前版本处理）。
pub fn rbac_version_from_session(req: &Request) -> Option<i64> {
    req.session::<i64>(SESSION_RBAC_VERSION)
}

/// 从 Session 里取 refresh 令牌。刷新接口优先用它。
pub fn refresh_token_from_session(req: &Request) -> Option<String> {
    req.session::<String>(SESSION_REFRESH_TOKEN)
}

/// 签名 Cookie Session 存储：Session 数据序列化进 Cookie，HMAC-SHA256 签名防篡改。
///
/// 和 saysion 自带的 `CookieStore` 的区别：自带版没有签名（base64 明文），
/// 用户可以自己构造 Cookie 伪造任意登录态；本实现加签名后，中间件可以信任
/// Session 里的 `user_id`，不再需要拿令牌去查库——Web 和 App（JWT）走同一条
/// 「验签 → user_id → 权限快照」的路径。
///
/// 格式：`base64(payload).base64(hmac)`，payload 是 postcard 序列化的 Session。
#[derive(Clone)]
pub struct SignedCookieStore {
    secret: Arc<Vec<u8>>,
}

impl SignedCookieStore {
    /// 用签名密钥建存储。
    pub fn new(secret: impl Into<Vec<u8>>) -> Self {
        Self {
            secret: Arc::new(secret.into()),
        }
    }

    fn sign(&self, payload: &[u8]) -> Vec<u8> {
        use sha2::{Digest, Sha256};
        // HMAC-SHA256（手写，避免额外依赖；密钥先哈希到块大小）。
        let mut key_block = [0u8; 64];
        let key = self.secret.as_slice();
        if key.len() > 64 {
            let hashed = Sha256::digest(key);
            key_block[..32].copy_from_slice(&hashed);
        } else {
            key_block[..key.len()].copy_from_slice(key);
        }
        let mut ipad = [0u8; 64];
        let mut opad = [0u8; 64];
        for i in 0..64 {
            ipad[i] = key_block[i] ^ 0x36;
            opad[i] = key_block[i] ^ 0x5c;
        }
        let mut inner = Sha256::new();
        inner.update(ipad);
        inner.update(payload);
        let inner_hash = inner.finalize();
        let mut outer = Sha256::new();
        outer.update(opad);
        outer.update(inner_hash);
        outer.finalize().to_vec()
    }
}

#[async_trait::async_trait]
impl saysion::SessionStore for SignedCookieStore {
    async fn load_session(
        &self,
        cookie_value: String,
    ) -> saysion::Result<Option<saysion::Session>> {
        use saysion::base64::Engine;
        let Some((payload_b64, sig_b64)) = cookie_value.split_once('.') else {
            return Ok(None);
        };
        let Ok(payload) = saysion::base64::engine::general_purpose::STANDARD.decode(payload_b64)
        else {
            return Ok(None);
        };
        let Ok(sig) = saysion::base64::engine::general_purpose::STANDARD.decode(sig_b64) else {
            return Ok(None);
        };
        // 常量时间比较签名。
        let expected = self.sign(&payload);
        if expected.len() != sig.len() {
            return Ok(None);
        }
        let mut diff = 0u8;
        for (a, b) in expected.iter().zip(sig.iter()) {
            diff |= a ^ b;
        }
        if diff != 0 {
            return Ok(None);
        }
        let session: saysion::Session = match postcard::from_bytes(&payload) {
            Ok(s) => s,
            Err(_) => return Ok(None),
        };
        Ok(session.validate())
    }

    async fn store_session(&self, session: saysion::Session) -> saysion::Result<Option<String>> {
        use saysion::base64::Engine;
        let payload = postcard::to_stdvec(&session)
            .map_err(|e| anyhow::anyhow!("序列化 Session 失败：{e}"))?;
        let sig = self.sign(&payload);
        Ok(Some(format!(
            "{}.{}",
            saysion::base64::engine::general_purpose::STANDARD.encode(payload),
            saysion::base64::engine::general_purpose::STANDARD.encode(sig)
        )))
    }

    async fn destroy_session(&self, _session: saysion::Session) -> saysion::Result<()> {
        // CookieStore 无服务端状态，销毁靠中间件清 Cookie。
        Ok(())
    }

    async fn clear_store(&self) -> saysion::Result<()> {
        Ok(())
    }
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
        store_login_session(&mut req, "user-1", &tokens, 3);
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
