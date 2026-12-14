//! M5 验证：多副本端到端（同一进程两个 `App` 实例共享同一数据库文件）。
//!
//! - 令牌互通：在节点 A 登录拿到的 access token，在节点 B 上同样有效；
//! - 权限传播：节点 A 授权变更并递增 `rbac_version` 后，节点 B 在轮询感知后立即生效；
//! - 任务互斥：两个节点的调度器同时到点，cluster 任务只执行一次（计数验证）。
#![cfg(all(feature = "auth", feature = "scheduler"))]
mod common;
use chrono::{Local, TimeZone};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};
use serde_json::json;
use silent::StatusCode;
use silent::prelude::Route;
use silent::testing::TestClient;
use silent_boot::auth::CurrentUser;
use silent_boot::auth::entity::{sys_menu, sys_role, sys_role_menu, sys_user, sys_user_role};
use silent_boot::config::{
    AppConfig, AuthConfig, AutoApply, DatabaseConfig, MigrateConfig,
    SchedulerConfig as AppSchedulerConfig,
};
use silent_boot::db::entity::sys_job;
use silent_boot::prelude::*;
use silent_boot::scheduler::{
    JobRegistry, MUTEX_CLUSTER, STATUS_ENABLED, Scheduler, SchedulerConfig,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
/// 需要 `article:delete` 权限的接口：测跨节点权限传播。
async fn delete_article(user: CurrentUser) -> Result<Envelope<serde_json::Value>> {
    user.require("article:delete")?;
    Ok(Envelope::ok(json!({ "deleted": true })))
}
fn routes() -> Route {
    Route::new("api").append(Route::new("articles").delete(delete_article))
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
            bootstrap_admin: false,
            ..AuthConfig::default()
        },
        scheduler: AppSchedulerConfig {
            enabled: true,
            ..AppSchedulerConfig::default()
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
/// 建角色 + 按钮权限并关联。返回角色 ID。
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
/// 一个整分钟时刻，保证 cron 到点。
fn due_now() -> chrono::DateTime<Local> {
    let now = Local::now();
    Local
        .with_ymd_and_hms(now.format("%Y").to_string().parse().unwrap(), 1, 1, 0, 0, 0)
        .unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_replicas_share_tokens_permissions_and_run_job_once() {
    let dir = tempfile::tempdir().unwrap();
    // 节点 A 和节点 B 共用同一个库文件（同进程两个 App 实例）。
    let app_a = build(dir.path()).await;
    let app_b = build(dir.path()).await;
    let runs = Arc::new(AtomicUsize::new(0));
    // 在节点 A 的库里种一个 cluster 任务（每分钟触发，慢 handler 占住锁）。
    {
        let db = app_a.state().db.db();
        let now = chrono::Local::now().naive_local();
        sys_job::ActiveModel {
            id: Set("job-replica".to_owned()),
            name: Set("副本任务".to_owned()),
            cron: Set("0 * * * * *".to_owned()),
            handler: Set("slow".to_owned()),
            mutex: Set(MUTEX_CLUSTER),
            status: Set(STATUS_ENABLED),
            remark: Set(None),
            created_by: Set(None),
            updated_by: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
            deleted_at: Set(None),
        }
        .insert(db)
        .await
        .expect("insert job");
    }
    let slow_registry = {
        let runs = runs.clone();
        JobRegistry::new().register("slow", move |_ctx| {
            let runs = runs.clone();
            async move {
                runs.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(800)).await;
                Ok(())
            }
        })
    };
    let scheduler_config = |instance: &str| SchedulerConfig {
        instance: instance.to_owned(),
        scan_interval: Duration::from_secs(5),
        lock_timeout: Duration::ZERO,
        lease: Duration::from_secs(60),
    };
    let sched_a = Arc::new(Scheduler::new(
        app_a.state().db.db().clone(),
        slow_registry.clone(),
        scheduler_config("replica-a"),
    ));
    let sched_b = Scheduler::new(
        app_b.state().db.db().clone(),
        slow_registry,
        scheduler_config("replica-b"),
    );
    // 1) 令牌互通：节点 A 登录，节点 B 认同一个 access token。
    create_role_with_perm(&app_a, "viewer", "article:list").await;
    let user_id = create_user(&app_a, "erin", "erin-pass-123", Some("viewer")).await;
    let (status, body) = login(&app_a, "erin", "erin-pass-123").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let access = body["data"]["accessToken"]
        .as_str()
        .expect("access")
        .to_owned();
    // 节点 B 上先访问一次建立缓存（此时无 article:delete 权限）。
    let res = TestClient::delete("/api/articles")
        .header("authorization", format!("Bearer {access}"))
        .send(app_b.router())
        .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN, "B 应先拒绝无权限请求");
    // 2) 权限传播：节点 A 授权并递增版本号，节点 B 感知后立即生效。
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
    app_a
        .state()
        .auth_service()
        .expect("auth service a")
        .bump_rbac_version()
        .await
        .expect("bump version");
    let changed = app_b
        .state()
        .auth_service()
        .expect("auth service b")
        .refresh_version()
        .await
        .expect("refresh version");
    assert!(changed, "节点 B 应感知到版本号变化");
    let res = TestClient::delete("/api/articles")
        .header("authorization", format!("Bearer {access}"))
        .send(app_b.router())
        .await;
    assert_eq!(res.status(), StatusCode::OK, "角色变更后 B 应立即有权限");
    // 3) 任务互斥：两节点调度器同时到点，cluster 任务只执行一次。
    let now = due_now();
    let a_tick = tokio::spawn({
        let sched_a = sched_a.clone();
        async move { sched_a.tick(now).await }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let out_b = sched_b.tick(now).await.expect("tick b");
    let out_a = a_tick.await.expect("join a").expect("tick a");
    let ran = [&out_a, &out_b]
        .iter()
        .filter(|out| {
            out.iter().any(|(_, outcome)| {
                matches!(outcome, silent_boot::scheduler::TickOutcome::Ran(Ok(())))
            })
        })
        .count();
    assert_eq!(
        ran, 1,
        "cluster 任务在两副本间只应执行一次: {out_a:?} {out_b:?}"
    );
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}
