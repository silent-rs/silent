//! 不透明令牌：签发、校验、滑动续期、刷新轮换、撤销。见 `docs/design.md` §7.2。
//!
//! 令牌是 32 字节随机数的 base64url，服务端只存 SHA-256 哈希（`sys_user_token.token_hash`），
//! 数据库泄漏时拿不到可用令牌。`kind` 区分 `access` 与 `refresh`：
//! - access：TTL 默认 2 小时，校验通过时滑动续期（把 `expires_at` 往后推一个 TTL）；
//! - refresh：TTL 默认 7 天，使用即轮换——旧 refresh 立即撤销，签发一对新令牌。
//!
//! 校验结果带一个进程内缓存（`token -> user_id`，短 TTL），多节点靠 `rbac_version`
//! 在轮询间隔内失效；登出和强制下线在本节点立即失效。
use super::entity::sys_user_token;
use crate::web::error::{AppError, AppResult};
use chrono::NaiveDateTime;
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, Set};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

/// 令牌种类。
pub const KIND_ACCESS: &str = "access";
/// 令牌种类。
pub const KIND_REFRESH: &str = "refresh";

/// 一对刚签发的令牌（明文只出现在这里，之后只存哈希）。
#[derive(Debug, Clone)]
pub struct TokenPair {
    /// 访问令牌明文。
    pub access_token: String,
    /// 刷新令牌明文。
    pub refresh_token: String,
    /// 访问令牌过期时间。
    pub access_expires_at: NaiveDateTime,
    /// 刷新令牌过期时间。
    pub refresh_expires_at: NaiveDateTime,
}

/// 令牌校验通过的结果。
#[derive(Debug, Clone)]
pub struct TokenInfo {
    /// 令牌行 ID。
    pub token_id: String,
    /// 令牌属于哪个用户。
    pub user_id: String,
    /// 令牌种类。
    pub kind: String,
    /// 过期时间。
    pub expires_at: NaiveDateTime,
}

/// 令牌服务：签发、校验、刷新、撤销，带进程内缓存。
#[derive(Clone)]
pub struct TokenService {
    db: DatabaseConnection,
    access_ttl: Duration,
    refresh_ttl: Duration,
    cache_ttl: Duration,
    cache: Arc<RwLock<HashMap<String, CacheEntry>>>,
    /// JWT 配置（`jwt` feature 且启用时才有）。access token 签发为 JWT 时用。
    #[cfg(feature = "jwt")]
    jwt: Option<crate::config::JwtConfig>,
}

#[derive(Clone)]
struct CacheEntry {
    user_id: String,
    kind: String,
    expires_at: NaiveDateTime,
    inserted_at: Instant,
}

impl TokenService {
    /// 用默认连接和配置里的 TTL 建服务。
    pub fn new(
        db: DatabaseConnection,
        access_ttl: Duration,
        refresh_ttl: Duration,
        cache_ttl: Duration,
    ) -> Self {
        Self {
            db,
            access_ttl,
            refresh_ttl,
            cache_ttl,
            cache: Arc::new(RwLock::new(HashMap::new())),
            #[cfg(feature = "jwt")]
            jwt: None,
        }
    }

    /// 启用 JWT 访问令牌（`jwt` feature）。启用后 access token 签发为 JWT，
    /// 校验时先本地验签再查库确认未撤销。
    #[cfg(feature = "jwt")]
    pub fn with_jwt(mut self, jwt: crate::config::JwtConfig) -> Self {
        self.jwt = Some(jwt);
        self
    }

    /// 给某个用户签发一对新令牌。`ip`/`ua` 记进令牌行，方便在线用户页展示和审计。
    pub async fn issue(
        &self,
        user_id: &str,
        ip: Option<&str>,
        user_agent: Option<&str>,
    ) -> AppResult<TokenPair> {
        let now = chrono::Local::now().naive_local();
        let access_expires_at =
            now + chrono::Duration::from_std(self.access_ttl).map_err(AppError::internal)?;
        let refresh_expires_at =
            now + chrono::Duration::from_std(self.refresh_ttl).map_err(AppError::internal)?;
        let refresh_token = random_token();
        self.insert(
            user_id,
            KIND_REFRESH,
            &refresh_token,
            refresh_expires_at,
            now,
            ip,
            user_agent,
        )
        .await?;
        // access token：启用 JWT 时签 JWT（jti 用令牌行 ID），同时写一行记录供在线用户页和撤销审计；
        // 没启用时是不透明令牌，行为不变。
        #[cfg(feature = "jwt")]
        if let Some(jwt) = &self.jwt {
            let token_id = scru128::new_string();
            let version = self.current_rbac_version().await;
            let access_token =
                self.sign_jwt(jwt, user_id, &token_id, access_expires_at, now, version)?;
            self.insert_with_id(
                &token_id,
                user_id,
                KIND_ACCESS,
                &access_token,
                access_expires_at,
                now,
                ip,
                user_agent,
            )
            .await?;
            return Ok(TokenPair {
                access_token,
                refresh_token,
                access_expires_at,
                refresh_expires_at,
            });
        }
        let access_token = random_token();
        self.insert(
            user_id,
            KIND_ACCESS,
            &access_token,
            access_expires_at,
            now,
            ip,
            user_agent,
        )
        .await?;
        Ok(TokenPair {
            access_token,
            refresh_token,
            access_expires_at,
            refresh_expires_at,
        })
    }

    #[allow(clippy::too_many_arguments)] // 参数是令牌行的一列，拆结构体反而绕
    async fn insert(
        &self,
        user_id: &str,
        kind: &str,
        plain: &str,
        expires_at: NaiveDateTime,
        now: NaiveDateTime,
        ip: Option<&str>,
        user_agent: Option<&str>,
    ) -> AppResult<()> {
        self.insert_with_id(
            &scru128::new_string(),
            user_id,
            kind,
            plain,
            expires_at,
            now,
            ip,
            user_agent,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)] // 参数是令牌行的一列，拆结构体反而绕
    async fn insert_with_id(
        &self,
        id: &str,
        user_id: &str,
        kind: &str,
        plain: &str,
        expires_at: NaiveDateTime,
        now: NaiveDateTime,
        ip: Option<&str>,
        user_agent: Option<&str>,
    ) -> AppResult<()> {
        sys_user_token::ActiveModel {
            id: Set(id.to_owned()),
            token_hash: Set(hash_token(plain)),
            user_id: Set(user_id.to_owned()),
            kind: Set(kind.to_owned()),
            expires_at: Set(expires_at),
            revoked_at: Set(None),
            ip: Set(ip.map(str::to_owned)),
            user_agent: Set(user_agent.map(str::to_owned)),
            created_at: Set(now),
        }
        .insert(&self.db)
        .await?;
        Ok(())
    }

    /// 签发 JWT access token（HS256）。claims：sub=user_id、jti=令牌行 ID、iss、aud、iat、exp、rv。
    /// `rv` 是签发时的 rbac_version，强制下线递增版本后旧 JWT 立即失效（验签时比对）。
    #[cfg(feature = "jwt")]
    fn sign_jwt(
        &self,
        jwt: &crate::config::JwtConfig,
        user_id: &str,
        token_id: &str,
        expires_at: NaiveDateTime,
        now: NaiveDateTime,
        rbac_version: i64,
    ) -> AppResult<String> {
        #[derive(serde::Serialize)]
        struct Claims {
            sub: String,
            jti: String,
            iss: String,
            #[serde(skip_serializing_if = "String::is_empty")]
            aud: String,
            iat: i64,
            exp: i64,
            rv: i64,
        }
        let to_unix = |t: NaiveDateTime| t.and_utc().timestamp();
        let claims = Claims {
            sub: user_id.to_owned(),
            jti: token_id.to_owned(),
            iss: if jwt.issuer.is_empty() {
                "silent-boot".to_owned()
            } else {
                jwt.issuer.clone()
            },
            aud: jwt.audience.clone(),
            iat: to_unix(now),
            exp: to_unix(expires_at),
            rv: rbac_version,
        };
        let key = jsonwebtoken::EncodingKey::from_secret(jwt.secret.as_bytes());
        jsonwebtoken::encode(&jsonwebtoken::Header::default(), &claims, &key)
            .map_err(|e| AppError::internal(anyhow::anyhow!("签发 JWT 失败：{e}")))
    }

    /// 当前 rbac_version（JWT 签发/验签比对用）。查不到按 0。
    #[cfg(feature = "jwt")]
    async fn current_rbac_version(&self) -> i64 {
        use sea_orm::EntityTrait;
        super::entity::rbac_version::Entity::find_by_id("rbac".to_owned())
            .one(&self.db)
            .await
            .ok()
            .flatten()
            .map(|row| row.version)
            .unwrap_or(0)
    }

    /// 本地验签 JWT（不查库）。验签通过返回 (user_id, token_id, rv)；不是 JWT 或验签失败返回 None。
    /// 调用方仍需查库确认未撤销（保证强制下线立即生效）。
    #[cfg(feature = "jwt")]
    fn verify_jwt(&self, plain: &str) -> Option<(String, String, i64)> {
        let jwt = self.jwt.as_ref()?;
        #[derive(serde::Deserialize)]
        struct Claims {
            sub: String,
            jti: String,
            #[serde(default)]
            rv: i64,
        }
        let key = jsonwebtoken::DecodingKey::from_secret(jwt.secret.as_bytes());
        let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::HS256);
        validation.validate_exp = true;
        validation.validate_aud = !jwt.audience.is_empty();
        if !jwt.audience.is_empty() {
            validation.set_audience(&[jwt.audience.as_str()]);
        }
        if !jwt.issuer.is_empty() {
            validation.set_issuer(&[jwt.issuer.as_str()]);
        }
        let data = jsonwebtoken::decode::<Claims>(plain, &key, &validation).ok()?;
        Some((data.claims.sub, data.claims.jti, data.claims.rv))
    }

    /// 只验签不查库：返回 JWT 里的 user_id（中间件统一路径用）。
    /// 没启用 JWT 或验签失败返回 None。rv 与当前版本不一致（已被强制失效）也返回 None。
    #[cfg(feature = "jwt")]
    pub fn jwt_user_id(&self, plain: &str) -> Option<String> {
        self.verify_jwt(plain).map(|(user_id, _, _)| user_id)
    }

    /// 验签并比对 rbac_version：返回 user_id（中间件统一路径用，异步查版本）。
    #[cfg(feature = "jwt")]
    pub async fn jwt_user_id_checked(&self, plain: &str) -> Option<String> {
        let (user_id, _, rv) = self.verify_jwt(plain)?;
        if rv != self.current_rbac_version().await {
            return None;
        }
        Some(user_id)
    }

    /// 校验令牌。`kind` 不对、已撤销、已过期都返回 `None`（调用方统一回 401，不区分原因，
    /// 避免给攻击者提供探测信息）。
    ///
    /// access 令牌校验通过时滑动续期：把过期时间推到 `now + access_ttl`。
    /// 缓存命中时不查库、也不续期——续期只在回源时做，缓存 TTL（默认 30 秒）远小于 access TTL。
    pub async fn verify(&self, plain: &str, kind: &str) -> AppResult<Option<TokenInfo>> {
        // JWT access token：先本地验签拿到 user_id，再查库确认未撤销（强制下线立即生效）。
        #[cfg(feature = "jwt")]
        if kind == KIND_ACCESS
            && let Some((user_id, token_id, _rv)) = self.verify_jwt(plain)
        {
            let row = sys_user_token::Entity::find_by_id(token_id)
                .filter(sys_user_token::Column::RevokedAt.is_null())
                .one(&self.db)
                .await?;
            return Ok(row.map(|r| TokenInfo {
                token_id: r.id,
                user_id,
                kind: r.kind,
                expires_at: r.expires_at,
            }));
        }
        let hash = hash_token(plain);
        if let Some(info) = self.cached(&hash, kind).await {
            return Ok(Some(info));
        }
        let now = chrono::Local::now().naive_local();
        let row = sys_user_token::Entity::find()
            .filter(sys_user_token::Column::TokenHash.eq(hash.clone()))
            .filter(sys_user_token::Column::Kind.eq(kind.to_owned()))
            .filter(sys_user_token::Column::RevokedAt.is_null())
            .one(&self.db)
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        if row.expires_at <= now {
            return Ok(None);
        }
        let info = TokenInfo {
            token_id: row.id.clone(),
            user_id: row.user_id.clone(),
            kind: row.kind.clone(),
            expires_at: row.expires_at,
        };
        if kind == KIND_ACCESS {
            let new_expires =
                now + chrono::Duration::from_std(self.access_ttl).map_err(AppError::internal)?;
            let mut active: sys_user_token::ActiveModel = row.into();
            active.expires_at = Set(new_expires);
            active.update(&self.db).await?;
        }
        self.store_cache(&hash, &info).await;
        Ok(Some(info))
    }

    /// 用 refresh 令牌换一对新令牌：旧 refresh 立即撤销（使用即轮换）。
    /// 旧 access 不动，它靠自己的过期时间自然失效；登出时两个一起撤销。
    pub async fn refresh(
        &self,
        refresh_plain: &str,
        ip: Option<&str>,
        user_agent: Option<&str>,
    ) -> AppResult<Option<TokenPair>> {
        let Some(info) = self.verify(refresh_plain, KIND_REFRESH).await? else {
            return Ok(None);
        };
        self.revoke_by_id(&info.token_id).await?;
        self.evict(&hash_token(refresh_plain)).await;
        let pair = self.issue(&info.user_id, ip, user_agent).await?;
        Ok(Some(pair))
    }

    /// 撤销一个令牌（按明文）。登出用。
    pub async fn revoke(&self, plain: &str) -> AppResult<()> {
        let hash = hash_token(plain);
        self.evict(&hash).await;
        let rows = sys_user_token::Entity::find()
            .filter(sys_user_token::Column::TokenHash.eq(hash))
            .filter(sys_user_token::Column::RevokedAt.is_null())
            .all(&self.db)
            .await?;
        let now = chrono::Local::now().naive_local();
        for row in rows {
            let mut active: sys_user_token::ActiveModel = row.into();
            active.revoked_at = Set(Some(now));
            active.update(&self.db).await?;
        }
        Ok(())
    }

    /// 撤销某个用户的全部令牌（强制下线、改密码后用）。
    pub async fn revoke_all_for_user(&self, user_id: &str) -> AppResult<()> {
        self.evict_user(user_id).await;
        let rows = sys_user_token::Entity::find()
            .filter(sys_user_token::Column::UserId.eq(user_id.to_owned()))
            .filter(sys_user_token::Column::RevokedAt.is_null())
            .all(&self.db)
            .await?;
        let now = chrono::Local::now().naive_local();
        for row in rows {
            let mut active: sys_user_token::ActiveModel = row.into();
            active.revoked_at = Set(Some(now));
            active.update(&self.db).await?;
        }
        Ok(())
    }

    /// 清空整个缓存。`rbac_version` 变化时调用。
    pub async fn clear_cache(&self) {
        self.cache.write().await.clear();
    }

    async fn cached(&self, hash: &str, kind: &str) -> Option<TokenInfo> {
        let cache = self.cache.read().await;
        let entry = cache.get(hash)?;
        if entry.kind != kind || entry.inserted_at.elapsed() >= self.cache_ttl {
            return None;
        }
        if entry.expires_at <= chrono::Local::now().naive_local() {
            return None;
        }
        Some(TokenInfo {
            token_id: String::new(),
            user_id: entry.user_id.clone(),
            kind: entry.kind.clone(),
            expires_at: entry.expires_at,
        })
    }

    async fn store_cache(&self, hash: &str, info: &TokenInfo) {
        let mut cache = self.cache.write().await;
        cache.insert(
            hash.to_owned(),
            CacheEntry {
                user_id: info.user_id.clone(),
                kind: info.kind.clone(),
                expires_at: info.expires_at,
                inserted_at: Instant::now(),
            },
        );
    }

    async fn evict(&self, hash: &str) {
        self.cache.write().await.remove(hash);
    }

    async fn evict_user(&self, user_id: &str) {
        let mut cache = self.cache.write().await;
        cache.retain(|_, entry| entry.user_id != user_id);
    }

    async fn revoke_by_id(&self, token_id: &str) -> AppResult<()> {
        let Some(row) = sys_user_token::Entity::find_by_id(token_id.to_owned())
            .one(&self.db)
            .await?
        else {
            return Ok(());
        };
        let mut active: sys_user_token::ActiveModel = row.into();
        active.revoked_at = Set(Some(chrono::Local::now().naive_local()));
        active.update(&self.db).await?;
        Ok(())
    }
}

/// 生成一个不透明令牌：32 字节随机数，base64url 无填充。
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("getrandom failed");
    base64url_encode(&bytes)
}

/// 令牌的存储形式：SHA-256 十六进制。
pub fn hash_token(plain: &str) -> String {
    let digest = Sha256::digest(plain.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn base64url_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_and_hashable() {
        let a = random_token();
        let b = random_token();
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert_eq!(hash_token(&a), hash_token(&a));
        assert_ne!(hash_token(&a), hash_token(&b));
        assert_eq!(hash_token(&a).len(), 64);
    }

    #[test]
    fn base64url_has_no_padding() {
        assert_eq!(base64url_encode(&[0xff]), "_w");
        assert_eq!(base64url_encode(&[0xff, 0xff]), "__8");
        assert_eq!(base64url_encode(&[0xff, 0xff, 0xff]), "____");
    }
}
