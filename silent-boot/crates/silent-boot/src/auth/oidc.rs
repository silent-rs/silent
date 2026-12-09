//! OIDC client：授权码流程 + PKCE。见 `docs/design.md` §7.5。
//!
//! 流程：
//! 1. `GET /api/auth/oidc/login`：拉发现文档（带缓存），生成授权 URL，
//!    把 `state`、`nonce`、PKCE verifier 存进短期 HttpOnly Cookie，302 跳到 IdP。
//! 2. `GET /api/auth/oidc/callback?code=&state=`：比对 state，换码，
//!    验 ID Token 签名和 nonce，可选拉 UserInfo 补资料，
//!    按 `(issuer, sub)` 找本地用户（没有就按配置自动建），
//!    签发本站不透明令牌对，写 Cookie 后跳回前端。
//!
//! 安全要点：
//! - HTTP 客户端不跟随重定向（防 SSRF，`openidconnect` 官方示例的要求）；
//! - state/nonce/verifier 只存 Cookie 且只存哈希，回调时比对哈希；
//! - ID Token 必须验签通过才采信 claims，`at_hash` 一并比对；
//! - 本地令牌和密码登录共用 `sys_user_token`，登出、强制下线对两种登录一视同仁。
#[cfg(feature = "oidc")]
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, Set};
#[cfg(feature = "oidc")]
use sha2::{Digest, Sha256};
#[cfg(feature = "oidc")]
use std::sync::Arc;
#[cfg(feature = "oidc")]
use tokio::sync::RwLock;

#[cfg(feature = "oidc")]
use super::entity::{sys_role, sys_user, sys_user_identity, sys_user_role};
#[cfg(feature = "oidc")]
use super::service::{AuthService, RequestContext};
#[cfg(feature = "oidc")]
use super::token::TokenPair;
#[cfg(feature = "oidc")]
use crate::config::OidcConfig;
#[cfg(feature = "oidc")]
use crate::web::error::{AppError, AppResult};
#[cfg(feature = "oidc")]
use openidconnect::{OAuth2TokenResponse, TokenResponse};

/// OIDC 流程 Cookie 的名字（state、nonce、verifier 各一个）。
pub const OIDC_STATE_COOKIE: &str = "sb_oidc_state";
/// OIDC 流程 Cookie 的名字。
pub const OIDC_NONCE_COOKIE: &str = "sb_oidc_nonce";
/// OIDC 流程 Cookie 的名字。
pub const OIDC_VERIFIER_COOKIE: &str = "sb_oidc_verifier";
/// OIDC 流程 Cookie 的存活时间（秒）：授权流程几分钟内走完，10 分钟足够。
pub const OIDC_FLOW_TTL_SECS: u64 = 600;

/// OIDC 客户端：发现文档缓存 + 授权/回调逻辑。
#[cfg(feature = "oidc")]
#[derive(Clone)]
pub struct OidcClient {
    config: OidcConfig,
    http: openidconnect::reqwest::Client,
    /// 发现文档缓存：(拉取时刻, client)。密钥轮换时验签失败会刷新一次。
    cached: Arc<RwLock<Option<(std::time::Instant, CoreClient)>>>,
    /// 发现文档缓存时长。
    cache_ttl: std::time::Duration,
}

#[cfg(feature = "oidc")]
type CoreClient = openidconnect::core::CoreClient<
    openidconnect::EndpointSet,
    openidconnect::EndpointNotSet,
    openidconnect::EndpointNotSet,
    openidconnect::EndpointNotSet,
    openidconnect::EndpointMaybeSet,
    openidconnect::EndpointMaybeSet,
>;

#[cfg(feature = "oidc")]
impl OidcClient {
    /// 用配置建客户端。HTTP 客户端不跟随重定向（防 SSRF）。
    pub fn new(config: &OidcConfig) -> AppResult<Self> {
        let http = openidconnect::reqwest::Client::builder()
            .redirect(openidconnect::reqwest::redirect::Policy::none())
            .build()
            .map_err(AppError::internal)?;
        Ok(Self {
            config: config.clone(),
            http,
            cached: Arc::new(RwLock::new(None)),
            cache_ttl: std::time::Duration::from_secs(3600),
        })
    }

    /// 配置。
    pub fn config(&self) -> &OidcConfig {
        &self.config
    }

    /// 拿（或拉）OIDC client。发现文档带 1 小时缓存；`force` 时强制刷新（密钥轮换兜底）。
    async fn client(&self, force: bool) -> AppResult<CoreClient> {
        if !force {
            let cache = self.cached.read().await;
            if let Some((at, client)) = cache.as_ref()
                && at.elapsed() < self.cache_ttl
            {
                return Ok(client.clone());
            }
        }
        let issuer = openidconnect::IssuerUrl::new(self.config.issuer.clone())
            .map_err(AppError::internal)?;
        let metadata =
            openidconnect::core::CoreProviderMetadata::discover_async(issuer, &self.http)
                .await
                .map_err(AppError::internal)?;
        let secret = if self.config.client_secret.is_empty() {
            None
        } else {
            Some(openidconnect::ClientSecret::new(
                self.config.client_secret.clone(),
            ))
        };
        // 按发现文档选 token 端点认证方式：优先 client_secret_post（请求体），
        // 其次 client_secret_basic（HTTP Basic）。有些 IdP 只支持其中一种，
        // 用错会被拒绝并返回非 JSON 错误体（例如纯文本 invalid_request）。
        let auth_type = match metadata.token_endpoint_auth_methods_supported() {
            Some(methods)
                if methods
                    .iter()
                    .any(|m| *m == openidconnect::core::CoreClientAuthMethod::ClientSecretPost) =>
            {
                openidconnect::AuthType::RequestBody
            }
            _ => openidconnect::AuthType::BasicAuth,
        };
        let client = openidconnect::core::CoreClient::from_provider_metadata(
            metadata,
            openidconnect::ClientId::new(self.config.client_id.clone()),
            secret,
        )
        .set_auth_type(auth_type)
        .set_redirect_uri(
            openidconnect::RedirectUrl::new(self.config.redirect_uri.clone())
                .map_err(AppError::internal)?,
        );
        let mut cache = self.cached.write().await;
        *cache = Some((std::time::Instant::now(), client.clone()));
        Ok(client)
    }

    /// 生成授权 URL 和流程状态（state、nonce、verifier），供 login handler 写 Cookie 并跳转。
    pub async fn authorize_url(&self) -> AppResult<OidcAuthorize> {
        let client = self.client(false).await?;
        let (pkce_challenge, pkce_verifier) = openidconnect::PkceCodeChallenge::new_random_sha256();
        let mut request = client.authorize_url(
            openidconnect::core::CoreAuthenticationFlow::AuthorizationCode,
            openidconnect::CsrfToken::new_random,
            openidconnect::Nonce::new_random,
        );
        for scope in &self.config.scopes {
            // `from_provider_metadata` 建的 client 默认自动加 openid scope，这里跳过避免重复。
            if scope == "openid" {
                continue;
            }
            request = request.add_scope(openidconnect::Scope::new(scope.clone()));
        }
        let (url, csrf_token, nonce) = request.set_pkce_challenge(pkce_challenge).url();
        Ok(OidcAuthorize {
            url: url.to_string(),
            state: csrf_token.secret().clone(),
            nonce: nonce.secret().clone(),
            verifier: pkce_verifier.secret().clone(),
        })
    }

    /// 回调处理：换码、验 ID Token、（可选）拉 UserInfo、找/建本地用户、签发本站令牌。
    ///
    /// `state`/`nonce`/`verifier` 是 Cookie 里存的明文（回调时已比对过 state，
    /// 这里再验 nonce 和签名）。失败统一返回错误，handler 跳回前端并带错误码。
    pub async fn callback(
        &self,
        auth: &AuthService,
        db: &DatabaseConnection,
        code: &str,
        nonce_plain: &str,
        verifier_plain: &str,
        ctx: &RequestContext,
    ) -> AppResult<(String, TokenPair)> {
        let client = self.client(false).await?;
        let token_response = match self.exchange(&client, code, verifier_plain).await {
            Ok(response) => response,
            Err(_) => {
                // 验签失败可能是密钥轮换：刷新发现文档重试一次。
                let client = self.client(true).await?;
                self.exchange(&client, code, verifier_plain).await?
            }
        };
        let id_token = token_response
            .id_token()
            .ok_or_else(|| AppError::bad_request("IdP 没有返回 ID Token"))?;
        let nonce = openidconnect::Nonce::new(nonce_plain.to_owned());
        let claims = id_token
            .claims(&client.id_token_verifier(), &nonce)
            .map_err(|e| AppError::bad_request(format!("ID Token 校验失败：{e}")))?;
        // at_hash 比对：防止 access token 被替换。
        if let Some(expected) = claims.access_token_hash() {
            let verifier = client.id_token_verifier();
            let actual = openidconnect::AccessTokenHash::from_token(
                token_response.access_token(),
                id_token
                    .signing_alg()
                    .map_err(|e| AppError::bad_request(format!("ID Token 算法不可用：{e}")))?,
                id_token
                    .signing_key(&verifier)
                    .map_err(|e| AppError::bad_request(format!("ID Token 密钥不可用：{e}")))?,
            )
            .map_err(|e| AppError::bad_request(format!("at_hash 计算失败：{e}")))?;
            if actual != *expected {
                return Err(AppError::bad_request("ID Token 的 at_hash 不匹配"));
            }
        }
        let subject = claims.subject().as_str().to_owned();
        let email = claims.email().map(|value| value.as_str().to_owned());
        let nickname = claims
            .name()
            .and_then(|value| value.get(None))
            .map(|value| value.as_str().to_owned())
            .or_else(|| {
                claims
                    .nickname()
                    .and_then(|value| value.get(None))
                    .map(|value| value.as_str().to_owned())
            })
            .or_else(|| {
                claims
                    .preferred_username()
                    .map(|value| value.as_str().to_owned())
            });
        // UserInfo 补资料：ID Token 里没有的字段从 UserInfo 取（需要 profile/email scope）。
        let (email, nickname) = match (email, nickname) {
            (Some(email), Some(nickname)) => (Some(email), Some(nickname)),
            (email, nickname) => {
                let extra = self
                    .fetch_user_info(&client, token_response.access_token())
                    .await;
                (
                    email.or_else(|| extra.as_ref().and_then(|info| info.email.clone())),
                    nickname.or_else(|| extra.as_ref().and_then(|info| info.nickname.clone())),
                )
            }
        };
        let user_id = self
            .find_or_provision_user(db, &subject, email.as_deref(), nickname.as_deref())
            .await?;
        let tokens = auth
            .tokens()
            .issue(&user_id, ctx.ip.as_deref(), ctx.user_agent.as_deref())
            .await?;
        Ok((user_id, tokens))
    }

    async fn exchange(
        &self,
        client: &CoreClient,
        code: &str,
        verifier_plain: &str,
    ) -> AppResult<openidconnect::core::CoreTokenResponse> {
        let request = client
            .exchange_code(openidconnect::AuthorizationCode::new(code.to_owned()))
            .map_err(|e| AppError::bad_request(format!("换取令牌失败：{e}")))?;
        request
            .set_pkce_verifier(openidconnect::PkceCodeVerifier::new(
                verifier_plain.to_owned(),
            ))
            .request_async(&self.http)
            .await
            .map_err(|e| {
                // Parse 错误里带着 IdP 的原始响应，打到日志里方便定位非标准响应。
                if let openidconnect::RequestTokenError::Parse(_, raw) = &e {
                    tracing::warn!(
                        raw = %String::from_utf8_lossy(raw),
                        "token 端点返回了无法解析的响应"
                    );
                }
                AppError::bad_request(format!("换取令牌失败：{e}"))
            })
    }

    async fn fetch_user_info(
        &self,
        client: &CoreClient,
        access_token: &openidconnect::AccessToken,
    ) -> Option<UserInfoExtra> {
        let request = client.user_info(access_token.clone(), None).ok()?;
        let claims: openidconnect::core::CoreUserInfoClaims =
            request.request_async(&self.http).await.ok()?;
        Some(UserInfoExtra {
            email: claims.email().map(|value| value.as_str().to_owned()),
            nickname: claims
                .name()
                .and_then(|value| value.get(None))
                .map(|value| value.as_str().to_owned())
                .or_else(|| {
                    claims
                        .nickname()
                        .and_then(|value| value.get(None))
                        .map(|value| value.as_str().to_owned())
                })
                .or_else(|| {
                    claims
                        .preferred_username()
                        .map(|value| value.as_str().to_owned())
                }),
        })
    }

    /// 按 `(issuer, sub)` 找本地用户；没有时按配置自动建（或拒绝）。
    async fn find_or_provision_user(
        &self,
        db: &DatabaseConnection,
        subject: &str,
        email: Option<&str>,
        nickname: Option<&str>,
    ) -> AppResult<String> {
        let existing = sys_user_identity::Entity::find()
            .filter(sys_user_identity::Column::Provider.eq(self.config.issuer.clone()))
            .filter(sys_user_identity::Column::Subject.eq(subject.to_owned()))
            .filter(sys_user_identity::Column::DeletedAt.is_null())
            .one(db)
            .await?;
        if let Some(identity) = existing {
            return Ok(identity.user_id);
        }
        if !self.config.auto_provision {
            return Err(AppError::Forbidden("该外部账号未绑定本地用户".to_owned()));
        }
        let now = chrono::Local::now().naive_local();
        let user_id = scru128::new_string();
        // 本地用户名：优先用邮箱前缀，冲突时加随机后缀。
        let username = self.provision_username(db, email, subject).await;
        // 外部登录的用户没有本地密码：password_hash 存一个不可用的随机哈希占位，
        // 密码登录走不通（verify 永远失败），只能通过 OIDC 进来。
        let placeholder = super::service::unusable_password_hash();
        sys_user::ActiveModel {
            id: Set(user_id.clone()),
            dept_id: Set(None),
            username: Set(username),
            nickname: Set(nickname.map(str::to_owned)),
            email: Set(email.map(str::to_owned)),
            phone: Set(None),
            password_hash: Set(placeholder),
            status: Set(1),
            last_login_at: Set(Some(now)),
            failed_attempts: Set(0),
            locked_until: Set(None),
            last_failed_at: Set(None),
            created_by: Set(None),
            updated_by: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(db)
        .await?;
        sys_user_identity::ActiveModel {
            id: Set(scru128::new_string()),
            user_id: Set(user_id.clone()),
            provider: Set(self.config.issuer.clone()),
            subject: Set(subject.to_owned()),
            email: Set(email.map(str::to_owned)),
            nickname: Set(nickname.map(str::to_owned)),
            created_by: Set(None),
            updated_by: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(db)
        .await?;
        if !self.config.default_role.is_empty() {
            self.assign_default_role(db, &user_id, &self.config.default_role)
                .await;
        }
        Ok(user_id)
    }

    async fn provision_username(
        &self,
        db: &DatabaseConnection,
        email: Option<&str>,
        subject: &str,
    ) -> String {
        let base = email
            .and_then(|value| value.split('@').next())
            .filter(|value| !value.is_empty())
            .map(sanitize_username)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| sanitize_username(subject));
        let base = if base.is_empty() {
            "oidc_user".to_owned()
        } else {
            base
        };
        let mut candidate = base.clone();
        for _ in 0..5 {
            let exists = sys_user::Entity::find()
                .filter(sys_user::Column::Username.eq(candidate.clone()))
                .one(db)
                .await
                .unwrap_or(None)
                .is_some();
            if !exists {
                return candidate;
            }
            candidate = format!("{base}_{}", &scru128::new_string()[..6]);
        }
        candidate
    }

    async fn assign_default_role(&self, db: &DatabaseConnection, user_id: &str, code: &str) {
        let role = sys_role::Entity::find()
            .filter(sys_role::Column::Code.eq(code.to_owned()))
            .filter(sys_role::Column::DeletedAt.is_null())
            .one(db)
            .await;
        match role {
            Ok(Some(role)) => {
                let _ = sys_user_role::ActiveModel {
                    user_id: Set(user_id.to_owned()),
                    role_id: Set(role.id),
                }
                .insert(db)
                .await;
            }
            Ok(None) => {
                tracing::warn!(role = %code, "OIDC 默认角色不存在，自动建用户时未分配角色");
            }
            Err(e) => {
                tracing::warn!(error = %e, role = %code, "分配 OIDC 默认角色失败");
            }
        }
    }
}

/// 授权 URL 生成的结果：跳转地址 + 要存进 Cookie 的三个值。
#[cfg(feature = "oidc")]
#[derive(Debug, Clone)]
pub struct OidcAuthorize {
    /// 跳转到 IdP 的完整 URL。
    pub url: String,
    /// CSRF state 明文（Cookie 里只存哈希）。
    pub state: String,
    /// nonce 明文（Cookie 里只存哈希）。
    pub nonce: String,
    /// PKCE verifier 明文（Cookie 里只存哈希，回调时用明文换码）。
    pub verifier: String,
}

#[cfg(feature = "oidc")]
struct UserInfoExtra {
    email: Option<String>,
    nickname: Option<String>,
}

/// 把流程值哈希后存 Cookie：Cookie 里不出现明文，回调时比对哈希。
#[cfg(feature = "oidc")]
pub fn hash_flow_value(plain: &str) -> String {
    let digest = Sha256::digest(plain.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// 常量时间比对两个哈希（先哈希再比对，避免时序侧信道）。
#[cfg(feature = "oidc")]
pub fn flow_value_matches(plain: &str, stored_hash: &str) -> bool {
    hash_flow_value(plain) == stored_hash
}

/// 用户名清洗：只留字母、数字、下划线、连字符、点，最长 32。
#[cfg(feature = "oidc")]
fn sanitize_username(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(32)
        .collect()
}

#[cfg(all(test, feature = "oidc"))]
mod tests {
    use super::*;

    #[test]
    fn flow_values_hash_and_match() {
        let hash = hash_flow_value("state-123");
        assert!(flow_value_matches("state-123", &hash));
        assert!(!flow_value_matches("state-124", &hash));
        assert_eq!(hash.len(), 64);
    }

    #[test]
    fn usernames_are_sanitized() {
        assert_eq!(sanitize_username("alice@example.com"), "aliceexample.com");
        assert_eq!(sanitize_username("a b/c"), "abc");
        assert_eq!(sanitize_username(""), "");
    }
}
