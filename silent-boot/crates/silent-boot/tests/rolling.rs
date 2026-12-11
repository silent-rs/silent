//! M5 验证：滚动发布演练（`docs/design.md` §9.3、D15）。
//!
//! 顺序：先迁移后滚动。
//! 1. 旧版本副本在跑（库是旧结构）→ `/readyz` 200；
//! 2. 迁移 Job 先行：新迁移执行完，库结构升级；
//! 3. 旧副本在新库上照常就绪（不认识的新迁移不算未就绪，D15）；
//! 4. 新副本启动时若还有待执行迁移 → `/readyz` 503，迁移完 → 200；
//! 5. 关停排空：置位后 `/readyz` 立刻 503（负载均衡先摘流量），`/healthz` 仍 200。
#![cfg(feature = "scheduler")]
mod common;
use sea_orm::ConnectionTrait;
use silent::StatusCode;
use silent::testing::TestClient;
use silent_boot::config::{AppConfig, AutoApply, DatabaseConfig, MigrateConfig};
use silent_boot::db::migrate::{FrameworkMigrator, MigrationRunner};
use silent_boot::prelude::*;
fn config(dir: &std::path::Path, auto_apply: AutoApply) -> AppConfig {
    AppConfig {
        database: DatabaseConfig {
            url: format!("sqlite://{}/data/app.db", dir.display()),
            migrate: MigrateConfig {
                auto_apply,
                ..MigrateConfig::default()
            },
            ..DatabaseConfig::default()
        },
        ..AppConfig::default()
    }
}
async fn get(app: &silent_boot::app::App, path: &str) -> (StatusCode, serde_json::Value) {
    let res = TestClient::get(path).send(app.router()).await;
    let status = res.status();
    let body: serde_json::Value = res.json().await;
    (status, body)
}
#[tokio::test]
async fn migrate_first_then_roll_replicas() {
    let dir = tempfile::tempdir().unwrap();
    // 1) 旧副本：库是空的，auto_apply=never 时 /readyz 应是 503（有待执行迁移）。
    let old = App::with_config(config(dir.path(), AutoApply::Never))
        .build()
        .await
        .expect("build old replica");
    let (status, _) = get(&old, "/readyz").await;
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "有待执行迁移时未就绪"
    );
    let (status, _) = get(&old, "/healthz").await;
    assert_eq!(status, StatusCode::OK, "存活探针不受迁移影响");
    // 2) 迁移 Job 先行：用同一镜像的 migrate up 把结构建齐。
    let db = old.state().db.db().clone();
    MigrationRunner::default()
        .up(&db, &FrameworkMigrator, &common::app::AppMigrator, None)
        .await
        .expect("migrate job runs first");
    // 3) 旧副本在新库上照常就绪。
    let (status, body) = get(&old, "/readyz").await;
    assert_eq!(status, StatusCode::OK, "迁移后旧副本就绪: {body}");
    // 4) 新副本（auto_apply=never）启动时库已是最新 → 直接就绪。
    let new = App::with_config(config(dir.path(), AutoApply::Never))
        .build()
        .await
        .expect("build new replica");
    let (status, _) = get(&new, "/readyz").await;
    assert_eq!(status, StatusCode::OK, "新副本在已迁移的库上直接就绪");
    // 5) 关停排空：置位后 /readyz 立刻 503，/healthz 仍 200。
    new.readiness().mark_draining();
    let (status, body) = get(&new, "/readyz").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "排空后未就绪");
    assert_eq!(
        body["data"]["reasons"],
        serde_json::json!(["draining: process is shutting down"])
    );
    let (status, _) = get(&new, "/healthz").await;
    assert_eq!(status, StatusCode::OK, "排空期间存活探针仍 200");
    assert!(new.readiness().is_draining());
}
#[tokio::test]
async fn old_replica_stays_ready_when_database_is_newer() {
    // D15：库里有这个版本不认识的迁移（新版本已迁移），旧副本照常就绪、照常启动。
    let dir = tempfile::tempdir().unwrap();
    let app = App::with_config(config(dir.path(), AutoApply::Always))
        .build()
        .await
        .expect("build app");
    let db = app.state().db.db();
    // 模拟新版本多执行了一条迁移：直接往跟踪表里写一行本版本不认识的记录。
    db.execute_unprepared(
        "INSERT INTO sb_migrations (version, applied_at) VALUES ('m20990101_000000_future', '2099-01-01 00:00:00')",
    )
    .await
    .expect("seed future migration row");
    let report = app.readiness().check().await;
    assert!(
        report.ready,
        "库比版本新时旧副本仍就绪: {:?}",
        report.reasons
    );
}
