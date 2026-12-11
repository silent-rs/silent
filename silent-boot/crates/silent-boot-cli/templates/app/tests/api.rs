//! 接口测试：用 `TestClient` 直接调路由，不启动服务。数据库是一个临时的 SQLite 文件，
//! 启动时自动执行迁移。
//!
//! 覆盖成功、参数校验失败、没找到三条路径，以及运维端点和包络的形状。
//! 文章接口需要登录（`[auth] enabled = true`），测试里先建管理员并登录拿令牌。
use {{ crate }}::app;
use serde_json::json;
use silent::StatusCode;
use silent::testing::TestClient;
use silent_boot::config::{AppConfig, AutoApply, DatabaseConfig, MigrateConfig};
async fn test_app(dir: &std::path::Path) -> (silent_boot::app::App, String) {
    let config = AppConfig {
        database: DatabaseConfig {
            url: format!("sqlite://{}/data/app.db", dir.display()),
            migrate: MigrateConfig {
                auto_apply: AutoApply::Always,
                ..MigrateConfig::default()
            },
            ..DatabaseConfig::default()
        },
        auth: silent_boot::config::AuthConfig {
            enabled: true,
            bootstrap_admin: false,
            ..silent_boot::config::AuthConfig::default()
        },
        ..AppConfig::default()
    };
    let app = app::builder(config).build().await.expect("build app");
    let token = seed_admin_and_login(&app).await;
    (app, token)
}

/// 在系统表里建管理员（角色 admin + 全部文章权限）并登录，返回 access token。
async fn seed_admin_and_login(app: &silent_boot::app::App) -> String {
    use silent_boot::prelude::{sea_orm, chrono, scru128};
    use sea_orm::{ActiveModelTrait, Set};
    use silent_boot::auth::entity::{sys_menu, sys_role, sys_role_menu, sys_user, sys_user_role};
    let db = app.state().db.db();
    let now = chrono::Local::now().naive_local();
    let role_id = scru128::new_string();
    sys_role::ActiveModel {
        id: Set(role_id.clone()),
        name: Set("管理员".to_owned()),
        code: Set("admin".to_owned()),
        sort: Set(0),
        status: Set(1),
        data_scope: Set(1),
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
    for permission in ["article:list", "article:create", "article:update", "article:delete"] {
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
    }
    let user_id = scru128::new_string();
    let hash = silent::prelude::argon2::make_password("admin-pass".to_owned()).expect("hash");
    sys_user::ActiveModel {
        id: Set(user_id.clone()),
        group_id: Set(None),
        username: Set("admin".to_owned()),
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
        user_id: Set(user_id),
        role_id: Set(role_id),
    }
    .insert(db)
    .await
    .expect("assign role");
    let res = TestClient::post("/api/auth/login")
        .json(&json!({ "username": "admin", "password": "admin-pass" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let body: serde_json::Value = res.json().await;
    body["data"]["accessToken"]
        .as_str()
        .expect("access token")
        .to_owned()
}
async fn get(
    app: &silent_boot::app::App,
    token: &str,
    path: &str,
) -> silent::testing::TestResponse {
    TestClient::get(path)
        .header("authorization", format!("Bearer {token}"))
        .send(app.router())
        .await
}
#[tokio::test]
async fn article_crud_goes_through_the_envelope() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (app, token) = test_app(dir.path()).await;
    // 空列表。
    let res = get(&app, &token, "/api/articles").await;
    assert_eq!(res.status(), StatusCode::OK);
    let json: serde_json::Value = res.json().await;
    assert_eq!(json["code"], 200);
    assert_eq!(json["data"]["total"], 0);
    assert_eq!(json["data"]["page"], 1);
    assert_eq!(json["data"]["pageSize"], 20);
    // 新建：201，审计字段由 service 写入。
    let res = TestClient::post("/api/articles")
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "title": "第一篇文章", "content": "正文" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);
    let created: serde_json::Value = res.json().await;
    assert_eq!(created["code"], 201);
    let id = created["data"]["id"].as_str().unwrap().to_owned();
    assert_eq!(created["data"]["title"], "第一篇文章");
    assert!(created["data"]["createdAt"].is_string());
    // 详情、列表过滤。
    let res = get(&app, &token, &format!("/api/articles/{id}")).await;
    assert_eq!(
        res.json::<serde_json::Value>().await["data"]["id"],
        id.as_str()
    );
    let res = get(&app, &token, "/api/articles?keyword=第一").await;
    assert_eq!(res.json::<serde_json::Value>().await["data"]["total"], 1);
    let res = get(&app, &token, "/api/articles?keyword=没有").await;
    assert_eq!(res.json::<serde_json::Value>().await["data"]["total"], 0);
    // 修改：没传的字段不动。
    let res = TestClient::put(&format!("/api/articles/{id}"))
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "status": 1 }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let updated: serde_json::Value = res.json().await;
    assert_eq!(updated["data"]["status"], 1);
    assert_eq!(updated["data"]["title"], "第一篇文章");
    // 删除是软删除：列表和详情都找不到了。
    let res = TestClient::delete(&format!("/api/articles/{id}"))
        .header("authorization", format!("Bearer {token}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.json::<serde_json::Value>().await["data"],
        serde_json::Value::Null
    );
    let res = get(&app, &token, &format!("/api/articles/{id}")).await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}
#[tokio::test]
async fn invalid_input_is_a_422_with_field_errors() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (app, token) = test_app(dir.path()).await;
    let res = TestClient::post("/api/articles")
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "title": "" }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json: serde_json::Value = res.json().await;
    assert_eq!(json["code"], 42_200);
    assert_eq!(json["message"], "参数校验失败");
    assert_eq!(json["data"]["title"][0]["code"], "length");
    assert!(!json["traceId"].as_str().unwrap().is_empty());
    // 请求体不是 JSON：400。
    let res = TestClient::post("/api/articles")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "text/plain")
        .text("not json")
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    // 分页越界：422。
    let res = get(&app, &token, "/api/articles?page_size=101").await;
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
#[tokio::test]
async fn unknown_resources_and_routes_are_404_envelopes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (app, token) = test_app(dir.path()).await;
    let res = get(&app, &token, "/api/articles/no-such-id").await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let json: serde_json::Value = res.json().await;
    assert_eq!(json["code"], 40_400);
    assert_eq!(json["message"], "文章不存在");
    let res = get(&app, &token, "/api/nope").await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(res.json::<serde_json::Value>().await["code"], 40_400);
}
#[tokio::test]
async fn system_routes_and_docs_are_mounted() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (app, token) = test_app(dir.path()).await;
    for path in ["/healthz", "/readyz"] {
        let res = get(&app, &token, path).await;
        assert_eq!(res.status(), StatusCode::OK, "{path}");
    }
    let res = get(&app, &token, "/swagger/openapi.json").await;
    assert_eq!(res.status(), StatusCode::OK);
    let doc: serde_json::Value = res.json().await;
    assert!(doc["paths"]["/api/articles"]["get"].is_object());
    // 前端页面和它的兜底。
    let res = get(&app, &token, "/").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.text().await.contains("<div id=\"app\">"));
    let res = get(&app, &token, "/articles/123").await;
    assert_eq!(res.status(), StatusCode::OK);
}
