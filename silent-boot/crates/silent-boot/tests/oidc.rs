//! OIDC client 验证：本地起一个假 IdP（discovery + JWKS + token + userinfo），
//! 用 RSA 密钥签 RS256 ID Token，走完授权码 + PKCE 回调，验证自动建用户和本站令牌签发。
#![cfg(feature = "oidc")]
mod common;
use base64::Engine;
use rsa::pkcs1v15::Pkcs1v15Sign;
use rsa::traits::PublicKeyParts;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::json;
use sha2::{Digest, Sha256};
use silent::StatusCode;
use silent::testing::TestClient;
use silent_boot::auth::entity::{sys_user, sys_user_identity};
use silent_boot::config::{
    AppConfig, AuthConfig, AutoApply, DatabaseConfig, MigrateConfig, OidcConfig,
};
use silent_boot::prelude::*;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// 测试用 RNG：从 getrandom 填充，满足 rsa 0.10 的 TryCryptoRng 要求。
struct TestRng;

impl rsa::rand_core::TryRng for TestRng {
    type Error = std::convert::Infallible;

    fn try_next_u32(&mut self) -> std::result::Result<u32, Self::Error> {
        let mut buf = [0u8; 4];
        getrandom::fill(&mut buf).expect("getrandom");
        Ok(u32::from_le_bytes(buf))
    }

    fn try_next_u64(&mut self) -> std::result::Result<u64, Self::Error> {
        let mut buf = [0u8; 8];
        getrandom::fill(&mut buf).expect("getrandom");
        Ok(u64::from_le_bytes(buf))
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> std::result::Result<(), Self::Error> {
        getrandom::fill(dest).expect("getrandom");
        Ok(())
    }
}

impl rsa::rand_core::TryCryptoRng for TestRng {}

/// 假 IdP 的状态：密钥、issuer、期望的回调参数。
struct MockIdp {
    issuer: String,
    signing_key: rsa::PrivateKey,
    kid: String,
    /// token 端点收到的 verifier（测试里从 login 响应拿到后回填）。
    received_verifier: Arc<std::sync::Mutex<Option<String>>>,
    /// 期望的 nonce（从 login 的 authorize URL 里解析后回填）。
    expected_nonce: Arc<std::sync::Mutex<Option<String>>>,
    /// access token（userinfo 端点校验）。
    access_token: String,
}

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn b64url_uint(value: &[u8]) -> String {
    // 去掉前导零字节（JWK 的 n/e 是无符号大整数的最小字节表示）。
    let trimmed = value
        .iter()
        .skip_while(|b| **b == 0)
        .copied()
        .collect::<Vec<_>>();
    let bytes = if trimmed.is_empty() { vec![0] } else { trimmed };
    b64url(&bytes)
}

impl MockIdp {
    fn jwks_json(&self) -> serde_json::Value {
        let n = self.signing_key.n().to_be_bytes();
        let e = self.signing_key.e().to_be_bytes();
        json!({
            "keys": [{
                "kty": "RSA",
                "use": "sig",
                "kid": self.kid,
                "alg": "RS256",
                "n": b64url_uint(&n),
                "e": b64url_uint(&e),
            }]
        })
    }

    fn discovery_json(&self) -> serde_json::Value {
        json!({
            "issuer": self.issuer,
            "authorization_endpoint": format!("{}/authorize", self.issuer),
            "token_endpoint": format!("{}/token", self.issuer),
            "userinfo_endpoint": format!("{}/userinfo", self.issuer),
            "jwks_uri": format!("{}/jwks", self.issuer),
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["RS256"],
            "scopes_supported": ["openid", "profile", "email"],
            "claims_supported": ["sub", "email", "name", "preferred_username"],
        })
    }

    fn sign_id_token(&self, nonce: &str) -> String {
        let now = chrono::Utc::now().timestamp();
        let header = json!({ "alg": "RS256", "typ": "JWT", "kid": self.kid });
        // at_hash = base64url(sha256(access_token)[..16])
        let mut hasher = Sha256::new();
        hasher.update(self.access_token.as_bytes());
        let at_hash = b64url(&hasher.finalize()[..16]);
        let claims = json!({
            "iss": self.issuer,
            "sub": "user-12345",
            "aud": "test-client",
            "exp": now + 3600,
            "iat": now,
            "nonce": nonce,
            "at_hash": at_hash,
            "email": "oidc.user@example.com",
            "name": "OIDC User",
            "preferred_username": "oidc.user",
        });
        let signing_input = format!(
            "{}.{}",
            b64url(header.to_string().as_bytes()),
            b64url(claims.to_string().as_bytes())
        );
        let mut hasher = Sha256::new();
        hasher.update(signing_input.as_bytes());
        let digest = hasher.finalize();
        let mut rng = TestRng;
        let signature = self
            .signing_key
            .sign_with_rng(&mut rng, Pkcs1v15Sign::new::<Sha256>(), &digest)
            .expect("sign id token");
        format!("{signing_input}.{}", b64url(&signature))
    }

    fn token_json(&self, nonce: &str) -> serde_json::Value {
        json!({
            "access_token": self.access_token,
            "token_type": "Bearer",
            "expires_in": 3600,
            "id_token": self.sign_id_token(nonce),
        })
    }

    fn userinfo_json(&self) -> serde_json::Value {
        json!({
            "sub": "user-12345",
            "email": "oidc.user@example.com",
            "name": "OIDC User",
            "preferred_username": "oidc.user",
        })
    }
}

/// 起假 IdP，返回 (issuer 地址, 状态)。监听 127.0.0.1:0。
async fn start_mock_idp() -> (String, Arc<MockIdp>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock idp");
    let addr = listener.local_addr().expect("local addr");
    let issuer = format!("http://{addr}");
    let mut rng = TestRng;
    let signing_key = rsa::PrivateKey::new(&mut rng, 2048).expect("generate rsa key");
    let state = Arc::new(MockIdp {
        issuer: issuer.clone(),
        signing_key,
        kid: "test-key-1".to_owned(),
        received_verifier: Arc::new(std::sync::Mutex::new(None)),
        expected_nonce: Arc::new(std::sync::Mutex::new(None)),
        access_token: "mock-access-token-xyz".to_owned(),
    });
    let state_clone = state.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let state = state_clone.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).into_owned();
                let (status, body) = handle_idp_request(&state, &request);
                let response = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    (issuer, state)
}

fn handle_idp_request(state: &MockIdp, request: &str) -> (u16, String) {
    let first_line = request.lines().next().unwrap_or("");
    let path = first_line.split_whitespace().nth(1).unwrap_or("");
    if path.contains("/.well-known/openid-configuration") {
        return (200, state.discovery_json().to_string());
    }
    if path.contains("/jwks") {
        return (200, state.jwks_json().to_string());
    }
    if path.contains("/token") {
        // 记录 verifier 供测试断言。
        if let Some(verifier) = extract_form_value(request, "code_verifier") {
            *state.received_verifier.lock().unwrap() = Some(verifier);
        }
        let nonce = state
            .expected_nonce
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_default();
        return (200, state.token_json(&nonce).to_string());
    }
    if path.contains("/userinfo") {
        return (200, state.userinfo_json().to_string());
    }
    (404, "{}".to_owned())
}

fn extract_form_value(request: &str, key: &str) -> Option<String> {
    // 请求体在空行之后，形如 grant_type=...&code_verifier=...
    let body = request.split("\r\n\r\n").nth(1)?;
    for pair in body.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
        {
            return Some(percent_decode(v).unwrap_or_else(|| v.to_owned()));
        }
    }
    None
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn config(dir: &std::path::Path, issuer: &str) -> AppConfig {
    AppConfig {
        database: DatabaseConfig {
            url: format!("sqlite://{}/data/app.db", dir.display()),
            migrate: MigrateConfig {
                auto_apply: AutoApply::Always,
                ..MigrateConfig::default()
            },
            ..DatabaseConfig::default()
        },
        auth: AuthConfig {
            enabled: true,
            bootstrap_admin: false,
            oidc: OidcConfig {
                enabled: true,
                issuer: issuer.to_owned(),
                client_id: "test-client".to_owned(),
                client_secret: "test-secret".to_owned(),
                redirect_uri: "http://localhost:8080/api/auth/oidc/callback".to_owned(),
                auto_provision: true,
                ..OidcConfig::default()
            },
            ..AuthConfig::default()
        },
        ..AppConfig::default()
    }
}

#[tokio::test]
async fn oidc_login_and_callback_provisions_user_and_issues_local_tokens() {
    let (issuer, idp) = start_mock_idp().await;
    let dir = tempfile::tempdir().unwrap();
    let app = App::with_config(config(dir.path(), &issuer))
        .build()
        .await
        .expect("build app");

    // 1. 发起登录：302 到 IdP，带 state/nonce/PKCE。
    let res = TestClient::get("/api/auth/oidc/login")
        .send(app.router())
        .await;
    assert_eq!(
        res.status(),
        StatusCode::MOVED_PERMANENTLY,
        "{}",
        res.text().await
    );
    let location = res
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .expect("location header")
        .to_owned();
    assert!(
        location.starts_with(&format!("{issuer}/authorize")),
        "{location}"
    );
    let query: std::collections::HashMap<String, String> = location
        .split('?')
        .nth(1)
        .unwrap_or("")
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| {
            (
                k.to_owned(),
                percent_decode(v).unwrap_or_else(|| v.to_owned()),
            )
        })
        .collect();
    let state = query.get("state").expect("state param").clone();
    let nonce = query.get("nonce").expect("nonce param").clone();
    assert!(
        query.contains_key("code_challenge"),
        "PKCE challenge present: {query:?}"
    );
    *idp.expected_nonce.lock().unwrap() = Some(nonce.clone());

    // login 响应带流程 Cookie（state 哈希、nonce 明文、verifier 明文）。
    let cookies = res
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect::<Vec<_>>()
        .join("; ");
    assert!(cookies.contains("sb_oidc_state="), "{cookies}");
    assert!(cookies.contains("sb_oidc_nonce="), "{cookies}");
    assert!(cookies.contains("sb_oidc_verifier="), "{cookies}");

    // 从 Set-Cookie 里取出三个值，拼成回调请求的 Cookie 头。
    let cookie_header = res
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| value.split(';').next())
        .collect::<Vec<_>>()
        .join("; ");

    // 2. 回调：IdP 返回 code + state。
    let callback_path = format!("/api/auth/oidc/callback?code=test-auth-code&state={state}");
    let res = TestClient::get(&callback_path)
        .header("cookie", &cookie_header)
        .send(app.router())
        .await;
    assert_eq!(
        res.status(),
        StatusCode::MOVED_PERMANENTLY,
        "{}",
        res.text().await
    );
    let location = res
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .expect("redirect after callback")
        .to_owned();
    assert!(
        !location.contains("oidc_error"),
        "callback should succeed: {location}"
    );

    // 回调响应带本站令牌 Cookie。
    let cookies = res
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect::<Vec<_>>()
        .join("; ");
    assert!(cookies.contains("sb_access_token="), "{cookies}");

    // 3. 本地用户已自动创建，身份映射存在。
    let db = app.state().db.db();
    let identity = sys_user_identity::Entity::find()
        .filter(sys_user_identity::Column::Subject.eq("user-12345".to_owned()))
        .one(db)
        .await
        .expect("find identity")
        .expect("identity provisioned");
    assert_eq!(identity.provider, issuer);
    let user = sys_user::Entity::find_by_id(identity.user_id.clone())
        .one(db)
        .await
        .expect("find user")
        .expect("user provisioned");
    assert_eq!(user.email.as_deref(), Some("oidc.user@example.com"));
    assert_eq!(user.nickname.as_deref(), Some("OIDC User"));

    // 4. 用回调拿到的 access token 访问受保护接口（这里用 /api/auth/me）。
    let access = cookies
        .split("sb_access_token=")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .expect("access token in cookie")
        .to_owned();
    let res = TestClient::get("/api/auth/me")
        .header("authorization", format!("Bearer {access}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let body: serde_json::Value = res.json().await;
    assert_eq!(body["data"]["username"], "oidc.user");

    // 5. PKCE verifier 确实发到了 token 端点。
    let verifier = idp.received_verifier.lock().unwrap().clone();
    assert!(
        verifier.is_some(),
        "token endpoint should receive code_verifier"
    );
}

#[tokio::test]
async fn oidc_callback_with_wrong_state_is_rejected() {
    let (issuer, _idp) = start_mock_idp().await;
    let dir = tempfile::tempdir().unwrap();
    let app = App::with_config(config(dir.path(), &issuer))
        .build()
        .await
        .expect("build app");
    let res = TestClient::get("/api/auth/oidc/login")
        .send(app.router())
        .await;
    let cookie_header = res
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| value.split(';').next())
        .collect::<Vec<_>>()
        .join("; ");
    let res = TestClient::get("/api/auth/oidc/callback?code=test-auth-code&state=wrong-state")
        .header("cookie", &cookie_header)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::MOVED_PERMANENTLY);
    let location = res
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    assert!(location.contains("oidc_error=state_mismatch"), "{location}");
}
