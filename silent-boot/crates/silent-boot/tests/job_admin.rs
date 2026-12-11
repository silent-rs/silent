//! M5 验证：定时任务管理接口（`/api/system/job`）。
//!
//! - 超管（角色 `admin`）：创建/列表/更新/删除任务、查执行日志；
//! - 无 `system:job:*` 权限：403；未登录：401；
//! - cron 写错：400；
//! - 删除是软删，列表不再返回。
#![cfg(all(feature = "auth", feature = "scheduler"))]
mod common;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};
use serde_json::json;
use silent::StatusCode;
use silent::testing::TestClient;
use silent_boot::auth::entity::{sys_role, sys_user, sys_user_role};
use silent_boot::config::{AppConfig, AuthConfig, AutoApply, DatabaseConfig, MigrateConfig};
use silent_boot::prelude::*;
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
            bootstrap_admin: false,
            ..AuthConfig::default()
        },
        ..AppConfig::default()
    }
}
async fn build(dir: &std::path::Path) -> silent_boot::app::App {
    App::with_config(config(dir))
        .build()
        .await
        .expect("build app")
}
/// 建用户并（可选）分配角色。返回用户 ID。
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
async fn login_token(app: &silent_boot::app::App, username: &str, password: &str) -> String {
    let res = TestClient::post("/api/auth/login")
        .json(&json!({ "username": username, "password": password }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await;
    body["data"]["accessToken"]
        .as_str()
        .expect("access token")
        .to_owned()
}
#[tokio::test]
async fn job_crud_and_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let app = build(dir.path()).await;
    // 建 admin 角色（框架迁移不带种子角色，bootstrap 时才建），root 挂上它即超管。
    {
        let db = app.state().db.db();
        let now = chrono::Local::now().naive_local();
        sys_role::ActiveModel {
            id: Set(scru128::new_string()),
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
        .expect("insert admin role");
    }
    create_user(&app, "root", "root-pass-123", Some("admin")).await;
    create_user(&app, "guest", "guest-pass-123", None).await;
    let admin = login_token(&app, "root", "root-pass-123").await;
    let guest = login_token(&app, "guest", "guest-pass-123").await;
    // 未登录：401。
    let res = TestClient::get("/api/system/job").send(app.router()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    // 无权限：403。
    let res = TestClient::get("/api/system/job")
        .header("authorization", format!("Bearer {guest}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    // cron 写错：400。
    let res = TestClient::post("/api/system/job")
        .header("authorization", format!("Bearer {admin}"))
        .json(&json!({ "name": "bad", "cron": "not a cron", "handler": "count" }))
        .send(app.router())
        .await;
    assert_eq!(
        res.status(),
        StatusCode::BAD_REQUEST,
        "{}",
        res.text().await
    );
    // 创建成功。
    let res = TestClient::post("/api/system/job")
        .header("authorization", format!("Bearer {admin}"))
        .json(&json!({
            "name": "每日清理",
            "cron": "0 0 2 * * *",
            "handler": "cleanup",
            "mutex": 1,
            "status": 1,
            "remark": "凌晨两点"
        }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::CREATED, "{}", res.text().await);
    let body: serde_json::Value = res.json().await;
    let job_id = body["data"]["id"].as_str().expect("job id").to_owned();
    assert_eq!(body["data"]["name"], "每日清理");
    assert_eq!(body["data"]["mutex"], 1);
    // 列表能看到。
    let res = TestClient::get("/api/system/job")
        .header("authorization", format!("Bearer {admin}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await;
    let items = body["data"].as_array().expect("job list");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], job_id);
    // 更新：停用 + 改 cron。
    let res = TestClient::put(&format!("/api/system/job/{job_id}"))
        .header("authorization", format!("Bearer {admin}"))
        .json(&json!({ "cron": "0 30 3 * * *", "status": 0 }))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "{}", res.text().await);
    let body: serde_json::Value = res.json().await;
    assert_eq!(body["data"]["cron"], "0 30 3 * * *");
    assert_eq!(body["data"]["status"], 0);
    // 执行日志：暂无记录，分页结构正常。
    let res = TestClient::get("/api/system/job/log")
        .header("authorization", format!("Bearer {admin}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await;
    assert_eq!(body["data"]["total"], 0);
    assert!(body["data"]["items"].as_array().unwrap().is_empty());
    // 删除（软删）：列表不再返回。
    let res = TestClient::delete(&format!("/api/system/job/{job_id}"))
        .header("authorization", format!("Bearer {admin}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = TestClient::get("/api/system/job")
        .header("authorization", format!("Bearer {admin}"))
        .send(app.router())
        .await;
    let body: serde_json::Value = res.json().await;
    assert!(body["data"].as_array().unwrap().is_empty());
    // 再删一次：404。
    let res = TestClient::delete(&format!("/api/system/job/{job_id}"))
        .header("authorization", format!("Bearer {admin}"))
        .send(app.router())
        .await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}
