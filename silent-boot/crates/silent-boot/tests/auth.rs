//! M2 验证：认证与 RBAC。
//!
//! - 登录：成功返回令牌对 + Cookie；错误密码 401；连续失败锁定；
//! - 令牌：过期 401、登出撤销、refresh 轮换（旧 refresh 失效）；
//! - 鉴权：未登录 401、已登录无权限 403、超管放行；
//! - 多节点：`rbac_version` 变化后另一节点的缓存失效（5 秒内生效）；
//! - 引导管理员：全新库首次启动建管理员，随机密码只打印一次（日志里能看到用户名）。
#![cfg(feature = "auth")]
mod common;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, Set};
use serde_json::json;
use silent::StatusCode;
use silent::prelude::Route;
use silent::testing::TestClient;
use silent_boot::auth::CurrentUser;
use silent_boot::auth::entity::{
    sys_group, sys_menu, sys_role, sys_role_menu, sys_user, sys_user_role,
};
use silent_boot::config::{
    AppConfig, AuthConfig, AutoApply, DatabaseConfig, JwtConfig, MigrateConfig,
};
use silent_boot::prelude::*;

/// 需要 `article:delete` 权限的接口：测 401/403。
async fn delete_article(user: CurrentUser) -> Result<Envelope<serde_json::Value>> {
    user.require("article:delete")?;
    Ok(Envelope::ok(json!({ "deleted": true })))
}

/// 不需要额外权限的接口：登录后可访问。
async fn list_articles(user: CurrentUser) -> Result<Envelope<serde_json::Value>> {
    Ok(Envelope::ok(json!({ "user": user.username })))
}

fn routes() -> Route {
    Route::new("api").append(
        Route::new("articles")
            .get(list_articles)
            .delete(delete_article),
    )
}

fn config(dir: &std::path::Path) -> AppConfig {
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
            max_failed_attempts: 3,
            bootstrap_admin: false,
            ..AuthConfig::default()
        },
        ..AppConfig::default()
    }
}

async fn build(dir: &std::path::Path) -> silent_boot::app::App {
    App::with_config(config(dir))
        .route(routes())
        .build()
        .await
        .expect("build app")
}

/// 建一个用户并（可选）分配角色。返回用户 ID。
async fn create_user(
    app: &silent_boot::app::App,
    username: &str,
    password: &str,
    role_code: Option<&str>,
) -> String {
    let db = app.state().db.db();
    let now = chrono::Local::now().naive_local();
    let hash = silent::prelude::argon2::make_password(password.to_owned()).expect("hash");
    let user_id = scru128::new_string();
    sys_user::ActiveModel {
        id: Set(user_id.clone()),
        group_id: Set(None),
        username: Set(username.to_owned()),
        nickname: Set(None),
        email: Set(None),
        phone: Set(None),
        password_hash: Set(hash),
        status: Set(1),
        last_login_at: Set(None),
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
    .await
    .expect("insert user");
    if let Some(code) = role_code {
        let role = sys_role::Entity::find()
            .filter(sys_role::Column::Code.eq(code.to_owned()))
            .one(db)
            .await
            .expect("find role")
            .expect("role exists");
        sys_user_role::ActiveModel {
            user_id: Set(user_id.clone()),
            role_id: Set(role.id),
        }
        .insert(db)
        .await
        .expect("assign role");
    }
    user_id
}

/// 建角色 + 菜单权限并关联。返回角色 ID。
async fn create_role_with_perm(
    app: &silent_boot::app::App,
    code: &str,
    permission: &str,
) -> String {
    let db = app.state().db.db();
    let now = chrono::Local::now().naive_local();
    let role_id = scru128::new_string();
    sys_role::ActiveModel {
        id: Set(role_id.clone()),
        name: Set(code.to_owned()),
        code: Set(code.to_owned()),
        sort: Set(0),
        status: Set(1),
        data_scope: Set(5),
        remark: Set(None),
        created_by: Set(None),
        updated_by: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        deleted_at: Set(None),
    }
    .insert(db)
    .await
    .expect("insert role");
    let menu_id = scru128::new_string();
    sys_menu::ActiveModel {
        id: Set(menu_id.clone()),
        parent_id: Set(None),
        name: Set(permission.to_owned()),
        menu_type: Set("F".to_owned()),
        path: Set(None),
        component: Set(None),
        permission: Set(Some(permission.to_owned())),
        icon: Set(None),
        sort: Set(0),
        visible: Set(1),
        status: Set(1),
        created_by: Set(None),
        updated_by: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        deleted_at: Set(None),
    }
    .insert(db)
    .await
    .expect("insert menu");
    sys_role_menu::ActiveModel {
        role_id: Set(role_id.clone()),
        menu_id: Set(menu_id),
    }
    .insert(db)
    .await
    .expect("link role-menu");
    role_id
}

async fn login(
    app: &silent_boot::app::App,
    username: &str,
    password: &str,
) -> (StatusCode, serde_json::Value) {
    let res = TestClient::post("/api/auth/login")
        .json(&json!({ "username": username, "password": password }))
        .send(app.router())
        .await;
    let status = res.status();
    let body: serde_json::Value = res.json().await;
    (status, body)
}

#[tokio::test]
async fn login_success_wrong_password_and_lockout() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    create_user(&app, "alice", "s3cret-pass", None).await;

    // 错误密码：401，包络。
    let (status, body) = login(&app, "alice", "wrong").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], 40100);

    // 用户不存在也是同一个 401（不暴露用户名是否存在）。
    let (status, _) = login(&app, "nobody", "whatever").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 连续失败 3 次（max_failed_attempts=3）后锁定：正确密码也进不来。
    let _ = login(&app, "alice", "wrong").await;
    let _ = login(&app, "alice", "wrong").await;
    let (status, _) = login(&app, "alice", "s3cret-pass").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "锁定后正确密码也应被拒");

    // 登录日志记了失败。
    let db = app.state().db.db();
    let logs = silent_boot::auth::entity::sys_login_log::Entity::find()
        .filter(silent_boot::auth::entity::sys_login_log::Column::Username.eq("alice".to_owned()))
        .all(db)
        .await
        .expect("login logs");
    assert!(logs.iter().any(|log| log.result == "failure"));
}

#[tokio::test]
async fn login_issues_tokens_and_authenticates_requests() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    create_role_with_perm(&app, "editor", "article:delete").await;
    create_user(&app, "bob", "bob-pass-123", Some("editor")).await;

    let (status, body) = login(&app, "bob", "bob-pass-123").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let access = body["data"]["accessToken"]
        .as_str()
        .expect("access token")
        .to_owned();
    let refresh = body["data"]["refreshToken"]
        .as_str()
        .expect("refresh token")
        .to_owned();
    assert_eq!(body["data"]["tokenType"], "Bearer");

    // 带 Bearer 访问受保护接口。
    let res = TestClient::get("/api/articles")
        .header("authorization", format!("Bearer {access}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await;
    assert_eq!(body["data"]["user"], "bob");

    // 有 article:delete 权限的角色可以删。
    let res = TestClient::delete("/api/articles")
        .header("authorization", format!("Bearer {access}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);

    // refresh 轮换：旧 refresh 失效，新对可用。
    let res = TestClient::post("/api/auth/refresh")
        .header("x-refresh-token", &refresh)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let body: serde_json::Value = res.json().await;
    let new_access = body["data"]["accessToken"]
        .as_str()
        .expect("new access")
        .to_owned();
    assert_ne!(new_access, access);

    // 旧 refresh 再用一次：401。
    let res = TestClient::post("/api/auth/refresh")
        .header("x-refresh-token", &refresh)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // 登出后 access 失效。
    let res = TestClient::post("/api/auth/logout")
        .header("authorization", format!("Bearer {new_access}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = TestClient::get("/api/articles")
        .header("authorization", format!("Bearer {new_access}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unauthenticated_is_401_and_forbidden_is_403() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    create_user(&app, "carol", "carol-pass-1", None).await;

    // 未登录访问 /api/*：401。
    let res = TestClient::get("/api/articles").send(app.router()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let body: serde_json::Value = res.json().await;
    assert_eq!(body["code"], 40100);

    // 登录但无 article:delete 权限：403。
    let (_, body) = login(&app, "carol", "carol-pass-1").await;
    let access = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();
    let res = TestClient::delete("/api/articles")
        .header("authorization", format!("Bearer {access}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    let body: serde_json::Value = res.json().await;
    assert_eq!(body["code"], 40301);
    assert!(body["message"].as_str().unwrap().contains("article:delete"));

    // 健康检查不需要登录。
    let res = TestClient::get("/healthz").send(app.router()).await;
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn expired_token_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    let user_id = create_user(&app, "dave", "dave-pass-123", None).await;
    let (_, body) = login(&app, "dave", "dave-pass-123").await;
    let access = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();

    // 把令牌过期时间改到过去。
    let db = app.state().db.db();
    let rows = silent_boot::auth::entity::sys_user_token::Entity::find()
        .filter(silent_boot::auth::entity::sys_user_token::Column::UserId.eq(user_id.clone()))
        .all(db)
        .await
        .expect("tokens");
    for row in rows {
        let mut active: silent_boot::auth::entity::sys_user_token::ActiveModel = row.into();
        active.expires_at = Set(chrono::Local::now().naive_local() - chrono::Duration::hours(1));
        active.update(db).await.expect("expire token");
    }
    // 清掉本节点缓存（模拟另一节点：缓存里没有这条）。
    let service = app.state().auth_service().expect("auth service").clone();
    service.tokens().clear_cache().await;

    let res = TestClient::get("/api/articles")
        .header("authorization", format!("Bearer {access}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rbac_version_change_invalidates_other_node_cache() {
    let dir = tempfile::tempdir().unwrap();
    // 节点 A 和节点 B 共用同一个库文件。
    let app_a = build(dir.path()).await;
    let app_b = build(dir.path()).await;
    create_role_with_perm(&app_a, "viewer", "article:list").await;
    let user_id = create_user(&app_a, "erin", "erin-pass-123", None).await;

    let (_, body) = login(&app_a, "erin", "erin-pass-123").await;
    let access = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();

    // 节点 B 上先访问一次（建立缓存，此时无 article:delete 权限）。
    let res = TestClient::delete("/api/articles")
        .header("authorization", format!("Bearer {access}"))
        .send(app_b.router())
        .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 节点 A 给用户分配 viewer 角色（含 article:delete？viewer 只有 article:list，
    // 这里改授 article:delete 的角色来验证生效）。
    create_role_with_perm(&app_a, "deleter", "article:delete").await;
    let db = app_a.state().db.db();
    let role = sys_role::Entity::find()
        .filter(sys_role::Column::Code.eq("deleter".to_owned()))
        .one(db)
        .await
        .expect("find deleter")
        .expect("deleter exists");
    sys_user_role::ActiveModel {
        user_id: Set(user_id.clone()),
        role_id: Set(role.id),
    }
    .insert(db)
    .await
    .expect("assign deleter");
    // 授权变更递增版本号。
    let service_a = app_a
        .state()
        .auth_service()
        .expect("auth service a")
        .clone();
    service_a.bump_rbac_version().await.expect("bump version");

    // 节点 B 的中间件下次请求会比对版本并清缓存——这里直接触发一次比对模拟轮询。
    let service_b = app_b
        .state()
        .auth_service()
        .expect("auth service b")
        .clone();
    let changed = service_b.refresh_version().await.expect("refresh version");
    assert!(changed, "版本号变化应被感知");

    let res = TestClient::delete("/api/articles")
        .header("authorization", format!("Bearer {access}"))
        .send(app_b.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "角色变更后应立即有权限");
}

#[tokio::test]
async fn bootstrap_creates_admin_on_fresh_database() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = config(dir.path());
    cfg.auth.bootstrap_admin = true;
    cfg.auth.bootstrap_username = "root".to_owned();
    let app = App::with_config(cfg)
        .route(routes())
        .build()
        .await
        .expect("build app");
    let db = app.state().db.db();
    let admin = sys_user::Entity::find()
        .filter(sys_user::Column::Username.eq("root".to_owned()))
        .one(db)
        .await
        .expect("find admin")
        .expect("admin bootstrapped");
    assert_eq!(admin.status, 1);
    // admin 角色已分配。
    let links = sys_user_role::Entity::find()
        .filter(sys_user_role::Column::UserId.eq(admin.id.clone()))
        .all(db)
        .await
        .expect("user roles");
    assert_eq!(links.len(), 1);
    let role = sys_role::Entity::find_by_id(links[0].role_id.clone())
        .one(db)
        .await
        .expect("find role")
        .expect("admin role");
    assert_eq!(role.code, "admin");

    // 再次启动不重复创建。
    let app2 = build(dir.path()).await;
    let count = sys_user::Entity::find()
        .filter(sys_user::Column::Username.eq("root".to_owned()))
        .paginate(db, 1)
        .num_items()
        .await
        .expect("count admins");
    assert_eq!(count, 1);
    let _ = app2;
}

#[tokio::test]
async fn me_returns_current_user() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    create_user(&app, "frank", "frank-pass-1", None).await;
    let (_, body) = login(&app, "frank", "frank-pass-1").await;
    let access = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();
    let res = TestClient::get("/api/auth/me")
        .header("authorization", format!("Bearer {access}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await;
    assert_eq!(body["data"]["username"], "frank");
    assert_eq!(body["data"]["dataScope"], 5);
}

#[tokio::test]
async fn cookie_login_works_without_bearer() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    create_user(&app, "grace", "grace-pass-1", None).await;
    let res = TestClient::post("/api/auth/login")
        .json(&json!({ "username": "grace", "password": "grace-pass-1" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    // 登录响应带 HttpOnly Cookie（先读头，json() 会消耗响应）。
    let set_cookie = res
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect::<Vec<_>>()
        .join("; ");
    assert!(set_cookie.contains("sb_access_token="), "{set_cookie}");
    assert!(set_cookie.contains("HttpOnly"), "{set_cookie}");
    let body: serde_json::Value = res.json().await;
    let access = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();

    // 只带 Cookie（无 Bearer）也能访问。
    let res = TestClient::get("/api/articles")
        .header("cookie", format!("sb_access_token={access}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn session_cookie_keeps_login_state_without_bearer_or_token_cookie() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    create_user(&app, "heidi", "heidi-pass-1", None).await;

    // 登录：响应扩展的 CookieJar 里应有 Session Cookie。
    // TestClient 不走协议层转换（CookieJar -> Set-Cookie 头只在服务端做），
    // 所以直接调 router 拿原始 Response，从扩展里取。
    let mut login_req = silent::Request::empty();
    *login_req.method_mut() = silent::Method::POST;
    *login_req.uri_mut() = "/api/auth/login".parse().unwrap();
    login_req
        .headers_mut()
        .insert("content-type", "application/json".parse().unwrap());
    login_req.replace_body(silent::prelude::ReqBody::Once(
        serde_json::to_vec(&json!({ "username": "heidi", "password": "heidi-pass-1" }))
            .unwrap()
            .into(),
    ));
    login_req.set_remote("127.0.0.1:0".parse().unwrap());
    let login_res = silent::Handler::call(app.router(), login_req)
        .await
        .expect("login handler");
    assert_eq!(login_res.status(), StatusCode::OK);
    let jar = login_res
        .extensions()
        .get::<silent::prelude::CookieJar>()
        .expect("response should carry CookieJar");
    let session_cookie = jar
        .get("silent-web-session")
        .expect("登录响应应带 Session Cookie")
        .value()
        .to_owned();

    // 只带 Session Cookie（无 Bearer、无令牌 Cookie）访问受保护接口：应成功。
    let res = TestClient::get("/api/articles")
        .header("cookie", format!("silent-web-session={session_cookie}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);

    // 登出：销毁 Session 并清 Cookie。签名 Cookie 无服务端状态，旧 Cookie 重放仍有效
    // （真实浏览器登出后会丢弃 Cookie，不会重放）；强制下线靠 rbac_version 递增立即失效。
    let res = TestClient::post("/api/auth/logout")
        .header("cookie", format!("silent-web-session={session_cookie}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let res = TestClient::get("/api/articles")
        .header("cookie", format!("silent-web-session={session_cookie}"))
        .send(app.router())
        .await;
    assert_eq!(
        res.status(),
        StatusCode::OK,
        "登出后旧 Cookie 重放仍有效（无状态 Cookie 语义）"
    );
    // 强制下线递增 rbac_version 后，旧 Session 立即失效。
    let service = app.state().auth_service().expect("auth service");
    let user_id = {
        let db = app.state().db.db();
        sys_user::Entity::find()
            .filter(sys_user::Column::Username.eq("heidi".to_owned()))
            .one(db)
            .await
            .expect("find user")
            .expect("user exists")
            .id
    };
    service.force_logout(&user_id).await.expect("force logout");
    let res = TestClient::get("/api/articles")
        .header("cookie", format!("silent-web-session={session_cookie}"))
        .send(app.router())
        .await;
    assert_eq!(
        res.status(),
        StatusCode::UNAUTHORIZED,
        "强制下线后旧 Session 应失效"
    );
}

#[tokio::test]
async fn admin_crud_and_assignment_flow() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    // 管理员（admin 角色，通配权限）。
    create_role_with_perm(&app, "admin", "*:*:*").await;
    create_user(&app, "root", "root-pass-123", Some("admin")).await;
    let (_, body) = login(&app, "root", "root-pass-123").await;
    let token = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();
    let auth = format!("Bearer {token}");

    // 建部门。
    let res = TestClient::post("/api/system/group")
        .header("authorization", &auth)
        .json(&json!({ "name": "研发部", "sort": 1 }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);
    let group: serde_json::Value = res.json().await;
    let group_id = group["data"]["id"].as_str().expect("group id").to_owned();

    // 建菜单（按钮权限）。
    let res = TestClient::post("/api/system/menu")
        .header("authorization", &auth)
        .json(&json!({ "name": "文章列表", "menuType": "F", "permission": "article:list", "sort": 1 }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);
    let menu: serde_json::Value = res.json().await;
    let menu_id = menu["data"]["id"].as_str().expect("menu id").to_owned();

    // 建角色并分配菜单。
    let res = TestClient::post("/api/system/role")
        .header("authorization", &auth)
        .json(&json!({ "name": "编辑", "code": "editor", "dataScope": 5 }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);
    let role: serde_json::Value = res.json().await;
    let role_id = role["data"]["id"].as_str().expect("role id").to_owned();
    let res = TestClient::put(&format!("/api/system/role/{role_id}/menus"))
        .header("authorization", &auth)
        .json(&json!({ "menuIds": [menu_id] }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    // 角色详情应回显已分配的菜单 ID（分配弹窗回显用）。
    let res = TestClient::get(&format!("/api/system/role/{role_id}"))
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let detail: serde_json::Value = res.json().await;
    assert_eq!(detail["data"]["menuIds"], json!([menu_id]), "{detail}");
    assert_eq!(detail["data"]["groupIds"], json!([]), "{detail}");

    // 建用户并分配角色。
    let res = TestClient::post("/api/system/user")
        .header("authorization", &auth)
        .json(&json!({ "username": "ivan", "password": "ivan-pass-123", "groupId": group_id }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);
    let user: serde_json::Value = res.json().await;
    let user_id = user["data"]["id"].as_str().expect("user id").to_owned();
    let res = TestClient::put(&format!("/api/system/user/{user_id}/roles"))
        .header("authorization", &auth)
        .json(&json!({ "roleCodes": ["editor"] }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);

    // ivan 登录后应有 article:list 权限（通过角色菜单）。
    let (_, body) = login(&app, "ivan", "ivan-pass-123").await;
    let ivan_token = body["data"]["accessToken"]
        .as_str()
        .expect("ivan access")
        .to_owned();
    let res = TestClient::get("/api/auth/me")
        .header("authorization", format!("Bearer {ivan_token}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let me: serde_json::Value = res.json().await;
    assert!(
        me["data"]["perms"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "article:list"),
        "{me}"
    );

    // 无权限用户调管理接口应 403。
    let res = TestClient::get("/api/system/user")
        .header("authorization", format!("Bearer {ivan_token}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 强制下线 ivan 后其令牌失效。
    let res = TestClient::post(&format!("/api/system/user/{user_id}/force-logout"))
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let res = TestClient::get("/api/auth/me")
        .header("authorization", format!("Bearer {ivan_token}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // 列表接口可用。
    let res = TestClient::get("/api/system/role")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = TestClient::get("/api/system/menu")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = TestClient::get("/api/system/group")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn write_operations_are_logged_reads_are_not() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    create_role_with_perm(&app, "admin", "*:*:*").await;
    create_user(&app, "judy", "judy-pass-123", Some("admin")).await;
    let (_, body) = login(&app, "judy", "judy-pass-123").await;
    let token = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();
    let auth = format!("Bearer {token}");

    // 写操作：建部门（POST）。
    let res = TestClient::post("/api/system/group")
        .header("authorization", &auth)
        .json(&json!({ "name": "运营部" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);

    // 读操作：列表（GET）不应记日志。
    let res = TestClient::get("/api/system/group")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);

    // 操作日志应只有写操作那一条。
    let db = app.state().db.db();
    let logs = silent_boot::auth::entity::sys_operation_log::Entity::find()
        .filter(
            silent_boot::auth::entity::sys_operation_log::Column::Username.eq("judy".to_owned()),
        )
        .all(db)
        .await
        .expect("operation logs");
    assert_eq!(logs.len(), 1, "只有写操作应记日志: {logs:?}");
    let log = &logs[0];
    assert_eq!(log.result, "success");
    assert_eq!(log.method.as_deref(), Some("POST"));
    assert_eq!(log.module.as_deref(), Some("system"));
    assert!(log.duration_ms.unwrap_or(-1) >= 0);
}
#[tokio::test]
async fn dict_log_and_online_flow() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    create_role_with_perm(&app, "admin", "*:*:*").await;
    create_user(&app, "kate", "kate-pass-123", Some("admin")).await;
    let (_, body) = login(&app, "kate", "kate-pass-123").await;
    let token = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();
    let auth = format!("Bearer {token}");
    // 字典类型：建、重复编码 409、列表。
    let res = TestClient::post("/api/system/dict")
        .header("authorization", &auth)
        .json(&json!({ "name": "性别", "dictType": "sys_user_sex" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);
    let dict_type: serde_json::Value = res.json().await;
    let dict_type_id = dict_type["data"]["id"]
        .as_str()
        .expect("dict type id")
        .to_owned();
    let res = TestClient::post("/api/system/dict")
        .header("authorization", &auth)
        .json(&json!({ "name": "性别2", "dictType": "sys_user_sex" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CONFLICT, "{}", res.text().await);
    // 字典数据：建、按类型列表、更新、删除。
    let res = TestClient::post("/api/system/dict/data")
        .header("authorization", &auth)
        .json(&json!({ "dictType": "sys_user_sex", "label": "男", "value": "1", "sort": 1 }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);
    let dict_data: serde_json::Value = res.json().await;
    let dict_data_id = dict_data["data"]["id"]
        .as_str()
        .expect("dict data id")
        .to_owned();
    let res = TestClient::get("/api/system/dict/data?dictType=sys_user_sex")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let list: serde_json::Value = res.json().await;
    assert_eq!(list["data"].as_array().unwrap().len(), 1, "{list}");
    let res = TestClient::put(&format!("/api/system/dict/data/{dict_data_id}"))
        .header("authorization", &auth)
        .json(&json!({ "label": "男性" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let updated: serde_json::Value = res.json().await;
    assert_eq!(updated["data"]["label"], "男性");
    // 不存在的字典类型下建数据应 400。
    let res = TestClient::post("/api/system/dict/data")
        .header("authorization", &auth)
        .json(&json!({ "dictType": "no_such_type", "label": "x", "value": "y" }))
        .send(app.router())
        .await;
    assert_eq!(
        res.status(),
        StatusCode::BAD_REQUEST,
        "{}",
        res.text().await
    );
    // 参数管理（M4 恢复）：列表应可达，创建后能查到。
    let res = TestClient::get("/api/system/config")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let res = TestClient::post("/api/system/config")
        .header("authorization", &auth)
        .json(&json!({ "configKey": "site.name", "configValue": "demo" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);
    // 日志查询：操作日志应能查到刚才的写操作，登录日志应有 kate 的成功记录。
    let res = TestClient::get("/api/system/log/operation?keyword=kate")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let op_logs: serde_json::Value = res.json().await;
    assert!(
        op_logs["data"]["total"].as_u64().unwrap_or(0) >= 1,
        "{op_logs}"
    );
    let res = TestClient::get("/api/system/log/login?keyword=kate")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let login_logs: serde_json::Value = res.json().await;
    assert!(
        login_logs["data"]["total"].as_u64().unwrap_or(0) >= 1,
        "{login_logs}"
    );
    // 在线用户：kate 应在列表里；强制下线后其令牌失效。
    let res = TestClient::get("/api/system/online")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let online: serde_json::Value = res.json().await;
    let kate_id = online["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "kate")
        .expect("kate online")["userId"]
        .as_str()
        .expect("kate id")
        .to_owned();
    let res = TestClient::post(&format!("/api/system/online/{kate_id}/force-logout"))
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let res = TestClient::get("/api/auth/me")
        .header("authorization", format!("Bearer {token}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    // 删除字典数据与参数（用另一个管理员账号，kate 已被强制下线）。
    create_user(&app, "leo", "leo-pass-123", Some("admin")).await;
    let (_, body) = login(&app, "leo", "leo-pass-123").await;
    let leo_token = body["data"]["accessToken"]
        .as_str()
        .expect("leo access")
        .to_owned();
    let auth = format!("Bearer {leo_token}");
    let res = TestClient::delete(&format!("/api/system/dict/data/{dict_data_id}"))
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let res = TestClient::delete(&format!("/api/system/dict/{dict_type_id}"))
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
}
#[cfg(feature = "data-admin")]
#[tokio::test]
async fn data_admin_crud_flow() {
    use sea_orm::ConnectionTrait;
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    // 业务表：带审计列和软删除列（与脚手架约定一致）。
    let db = app.state().db.db();
    db.execute_unprepared(
        "CREATE TABLE note (
            id varchar NOT NULL PRIMARY KEY -- 编号
            ,
            title varchar NOT NULL -- 标题
            ,
            body text,
            status tinyint NOT NULL DEFAULT 1,
            created_by varchar,
            updated_by varchar,
            created_at datetime_text NOT NULL,
            updated_at datetime_text NOT NULL,
            deleted_at datetime_text
        )",
    )
    .await
    .expect("create note table");
    create_role_with_perm(&app, "admin", "*:*:*").await;
    create_user(&app, "mia", "mia-pass-123", Some("admin")).await;
    let (_, body) = login(&app, "mia", "mia-pass-123").await;
    let token = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();
    let auth = format!("Bearer {token}");
    // 表清单：应包含 note，不包含系统表。
    let res = TestClient::get("/api/data")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let tables: serde_json::Value = res.json().await;
    let names: Vec<&str> = tables["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"note"), "{names:?}");
    assert!(!names.contains(&"sys_user"), "系统表不应出现: {names:?}");
    assert!(
        !names.contains(&"seaql_migrations"),
        "跟踪表不应出现: {names:?}"
    );
    // 中文名：配了的用中文名，没配的回退英文名。
    let note = tables["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "note")
        .expect("note table");
    // 表注释在 SQLite 上读不回来（sqlite_master.sql 不保留语句前注释），回退表名。
    assert_eq!(note["label"], "note", "{note}");
    let title_col = note["columns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "title")
        .expect("title column");
    assert_eq!(title_col["label"], "标题", "{title_col}");
    let body_col = note["columns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "body")
        .expect("body column");
    assert_eq!(
        body_col["label"], "body",
        "没有注释时回退字段名: {body_col}"
    );
    // 系统表直接访问应 404。
    let res = TestClient::get("/api/data/sys_user")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND, "{}", res.text().await);
    // 新建行：审计列由服务端写，客户端传的 created_by 应被忽略。
    let res = TestClient::post("/api/data/note")
        .header("authorization", &auth)
        .json(&json!({ "id": "n1", "title": "第一条", "body": "内容", "status": 1, "created_by": "hacker" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let created: serde_json::Value = res.json().await;
    assert_eq!(created["data"]["title"], "第一条");
    assert_ne!(
        created["data"]["created_by"], "hacker",
        "审计列不应接受客户端传值"
    );
    assert!(created["data"]["created_at"].is_string(), "{created}");
    // 列表能查到。
    let res = TestClient::get("/api/data/note")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let list: serde_json::Value = res.json().await;
    assert_eq!(list["data"]["total"], 1, "{list}");
    // 更新行。
    let res = TestClient::put("/api/data/note/n1")
        .header("authorization", &auth)
        .json(&json!({ "title": "改标题" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let updated: serde_json::Value = res.json().await;
    assert_eq!(updated["data"]["title"], "改标题");
    // 详情。
    let res = TestClient::get("/api/data/note/n1")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    // 删除（软删除）：列表应为空，详情应 404。
    let res = TestClient::delete("/api/data/note/n1")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let res = TestClient::get("/api/data/note")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    let list: serde_json::Value = res.json().await;
    assert_eq!(list["data"]["total"], 0, "{list}");
    let res = TestClient::get("/api/data/note/n1")
        .header("authorization", &auth)
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND, "{}", res.text().await);
    // 无权限用户应 403。
    create_role_with_perm(&app, "viewer", "article:list").await;
    create_user(&app, "noah", "noah-pass-123", Some("viewer")).await;
    let (_, body) = login(&app, "noah", "noah-pass-123").await;
    let noah_token = body["data"]["accessToken"]
        .as_str()
        .expect("noah access")
        .to_owned();
    let res = TestClient::get("/api/data")
        .header("authorization", format!("Bearer {noah_token}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN, "{}", res.text().await);
}

#[tokio::test]
async fn data_scope_4_expands_group_subtree_in_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    let db = app.state().db.db();
    let now = chrono::Local::now().naive_local();
    // 组树：总部 -> 研发部 -> 前端组；总部 -> 市场部。
    let hq = scru128::new_string();
    let rd = scru128::new_string();
    let fe = scru128::new_string();
    let mkt = scru128::new_string();
    for (id, parent, name) in [
        (&hq, None, "总部"),
        (&rd, Some(&hq), "研发部"),
        (&fe, Some(&rd), "前端组"),
        (&mkt, Some(&hq), "市场部"),
    ] {
        sys_group::ActiveModel {
            id: Set(id.clone()),
            parent_id: Set(parent.cloned()),
            name: Set(name.to_owned()),
            sort: Set(0),
            status: Set(1),
            created_by: Set(None),
            updated_by: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(db)
        .await
        .expect("insert group");
    }
    // 角色 data_scope=4（本组及以下）。
    let role_id = scru128::new_string();
    sys_role::ActiveModel {
        id: Set(role_id.clone()),
        name: Set("组长".to_owned()),
        code: Set("leader".to_owned()),
        sort: Set(0),
        status: Set(1),
        data_scope: Set(4),
        remark: Set(None),
        created_by: Set(None),
        updated_by: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        deleted_at: Set(None),
    }
    .insert(db)
    .await
    .expect("insert role");
    // 用户主组为研发部，挂组长角色。
    let user_id = scru128::new_string();
    let hash = silent::prelude::argon2::make_password("leader-pass-123".to_owned()).expect("hash");
    sys_user::ActiveModel {
        id: Set(user_id.clone()),
        group_id: Set(Some(rd.clone())),
        username: Set("leader1".to_owned()),
        nickname: Set(None),
        email: Set(None),
        phone: Set(None),
        password_hash: Set(hash),
        status: Set(1),
        last_login_at: Set(None),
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
    .await
    .expect("insert user");
    sys_user_role::ActiveModel {
        user_id: Set(user_id.clone()),
        role_id: Set(role_id),
    }
    .insert(db)
    .await
    .expect("assign role");
    // 登录后快照的 group_filter 应包含研发部 + 前端组（子树），不含总部和市场部。
    let (_, body) = login(&app, "leader1", "leader-pass-123").await;
    let token = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();
    let res = TestClient::get("/api/auth/me")
        .header("authorization", format!("Bearer {token}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    // me 接口不返回 group_ids；直接查快照验证展开结果。
    let service = app.state().auth_service().expect("auth service");
    let snapshot = service
        .load_user_snapshot(&user_id)
        .await
        .expect("snapshot");
    assert_eq!(snapshot.data_scope, 4);
    let filter = snapshot.group_filter().expect("scope 4 has filter");
    assert!(filter.contains(&rd), "应包含本组: {filter:?}");
    assert!(filter.contains(&fe), "应包含子组: {filter:?}");
    assert!(!filter.contains(&hq), "不应包含父组: {filter:?}");
    assert!(!filter.contains(&mkt), "不应包含兄弟组: {filter:?}");
}

#[cfg(feature = "jwt")]
#[tokio::test]
async fn jwt_access_token_verifies_and_revocation_works() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = config(dir.path());
    cfg.auth.jwt = JwtConfig {
        enabled: true,
        secret: "test-jwt-secret-at-least-32-bytes-long".to_owned(),
        issuer: "silent-boot-test".to_owned(),
        audience: "test-app".to_owned(),
    };
    let app = App::with_config(cfg)
        .route(routes())
        .build()
        .await
        .expect("build app");
    create_role_with_perm(&app, "admin", "*:*:*").await;
    create_user(&app, "jwtuser", "jwt-pass-123", Some("admin")).await;
    let (_, body) = login(&app, "jwtuser", "jwt-pass-123").await;
    let token = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();
    // JWT 形态：三段 base64url。
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3, "JWT 应有三段: {token}");
    // Bearer 访问受保护接口。
    let res = TestClient::get("/api/auth/me")
        .header("authorization", format!("Bearer {token}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    // 篡改签名应被拒。
    let tampered = format!(
        "{}.{}.{}",
        parts[0], parts[1], "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
    );
    let res = TestClient::get("/api/auth/me")
        .header("authorization", format!("Bearer {tampered}"))
        .send(app.router())
        .await;
    assert_eq!(
        res.status(),
        StatusCode::UNAUTHORIZED,
        "{}",
        res.text().await
    );
    // 强制下线后 JWT 立即失效（查库确认未撤销）。
    create_user(&app, "root2", "root2-pass-123", Some("admin")).await;
    let (_, body) = login(&app, "root2", "root2-pass-123").await;
    let root_token = body["data"]["accessToken"]
        .as_str()
        .expect("root access")
        .to_owned();
    let jwt_user_id = {
        let db = app.state().db.db();
        sys_user::Entity::find()
            .filter(sys_user::Column::Username.eq("jwtuser".to_owned()))
            .one(db)
            .await
            .expect("find user")
            .expect("user exists")
            .id
    };
    let res = TestClient::post(&format!("/api/system/user/{jwt_user_id}/force-logout"))
        .header("authorization", format!("Bearer {root_token}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let res = TestClient::get("/api/auth/me")
        .header("authorization", format!("Bearer {token}"))
        .send(app.router())
        .await;
    assert_eq!(
        res.status(),
        StatusCode::UNAUTHORIZED,
        "强制下线后 JWT 应失效"
    );
}
