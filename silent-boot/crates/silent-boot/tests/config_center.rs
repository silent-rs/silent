//! M4 验证：配置中心多 Provider 与热更新。
//!
//! - 合并优先级：默认值 < 文件 < 环境变量 < 远端快照（单测在 config 模块里）；
//! - 内置 Provider：发布 → 轮询拉到 → 热替换生效，非法配置被拒绝保留旧值；
//! - 不可热更新项（server/database）变化时提示需重启，不替换；
//! - 本地缓存兜底：远端不可达时用缓存启动。
#![cfg(all(feature = "config-center", feature = "auth"))]

mod common;

use std::sync::Arc;

use silent_boot::config::AppConfig;
use silent_boot::config_center::{ConfigCenter, MemoryProvider, ReloadOutcome, snapshot};
use silent_boot::db::migrate::{FrameworkMigrator, MigrationRunner};

fn base_config() -> AppConfig {
    let mut config = AppConfig::default();
    config.app.name = "demo".to_owned();
    config
}

#[tokio::test]
async fn builtin_provider_publishes_and_hot_reloads() {
    use silent_boot::config_center_provider::BuiltinProvider;

    let (_dir, db) = common::temp_db().await;
    MigrationRunner::new("m4-builtin")
        .up(&db, &FrameworkMigrator, &common::app::AppMigrator, None)
        .await
        .expect("migrate");

    let provider = Arc::new(BuiltinProvider::new(
        db.clone(),
        "demo".to_owned(),
        "development".to_owned(),
    ));
    let center = ConfigCenter::new(base_config(), provider.clone(), None).expect("center");
    center.init().await.expect("init");
    assert_eq!(center.get().log.level, "info");

    // 发布一份新配置：改日志级别（可热更新）。
    let published = provider
        .publish("[log]\nlevel = \"debug\"\n", "tester")
        .await
        .expect("publish");
    assert_eq!(published.version, 1);

    let outcome = center.poll_once().await.expect("poll");
    assert!(matches!(
        outcome,
        ReloadOutcome::Reloaded { version: 1, .. }
    ));
    assert_eq!(center.get().log.level, "debug");
    assert_eq!(center.version(), 1);

    // 再轮询：没有新版本。
    let outcome = center.poll_once().await.expect("poll again");
    assert_eq!(outcome, ReloadOutcome::Unchanged);

    // 发布记录能查到。
    let versions = provider.list_versions().await.expect("list");
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].version, 1);
}

#[tokio::test]
async fn invalid_remote_config_is_rejected_and_old_kept() {
    let provider = Arc::new(MemoryProvider::new());
    let center = ConfigCenter::new(base_config(), provider.clone(), None).expect("center");
    center.init().await.expect("init");

    // 非法配置：listen 不是合法地址。
    provider.publish(snapshot(
        "demo",
        "development",
        1,
        "[server]\nlisten = \"not-an-addr\"\n",
    ));
    let outcome = center.poll_once().await.expect("poll");
    assert!(matches!(
        outcome,
        ReloadOutcome::Rejected { version: 1, .. }
    ));
    // 旧配置保留，错误原因记下来了。
    assert_eq!(center.get().server.listen, "127.0.0.1:8080");
    assert!(center.last_error().is_some());
}

#[tokio::test]
async fn restart_required_keys_are_not_applied() {
    let provider = Arc::new(MemoryProvider::new());
    let center = ConfigCenter::new(base_config(), provider.clone(), None).expect("center");
    center.init().await.expect("init");

    // 只改不可热更新的 server.listen。
    provider.publish(snapshot(
        "demo",
        "development",
        1,
        "[server]\nlisten = \"127.0.0.1:9090\"\n",
    ));
    let outcome = center.poll_once().await.expect("poll");
    assert!(matches!(
        outcome,
        ReloadOutcome::RestartRequired { version: 1, .. }
    ));
    assert_eq!(center.get().server.listen, "127.0.0.1:8080");
}

#[tokio::test]
async fn local_cache_is_used_when_remote_unreachable() {
    use silent_boot::config_center::{read_cache, write_cache};

    let dir = tempfile::tempdir().expect("temp dir");
    let cache = dir.path().join("cache.toml");
    let snap = snapshot("demo", "development", 7, "[log]\nlevel = \"warn\"\n");
    write_cache(&cache, &snap).expect("write cache");
    assert_eq!(read_cache(&cache).unwrap().unwrap().version, 7);

    // Provider 永远失败：init 应回退到本地缓存。
    struct FailingProvider;
    #[async_trait::async_trait]
    impl silent_boot::config_center::ConfigProvider for FailingProvider {
        async fn version(&self) -> Result<u64, silent_boot::config_center::ConfigCenterError> {
            Err(silent_boot::config_center::ConfigCenterError::Fetch(
                "down".to_owned(),
            ))
        }
        async fn fetch(
            &self,
        ) -> Result<
            Option<silent_boot::config_center::ConfigSnapshot>,
            silent_boot::config_center::ConfigCenterError,
        > {
            Err(silent_boot::config_center::ConfigCenterError::Fetch(
                "down".to_owned(),
            ))
        }
        fn name(&self) -> &'static str {
            "failing"
        }
    }

    let center = ConfigCenter::new(
        base_config(),
        Arc::new(FailingProvider),
        Some(cache.clone()),
    )
    .expect("center");
    center.init().await.expect("init falls back to cache");
    assert_eq!(center.get().log.level, "warn");
    assert_eq!(center.version(), 7);
}

#[tokio::test]
async fn file_provider_picks_up_changes() {
    use silent_boot::config_center_provider::FileProvider;

    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("app.toml");
    std::fs::write(&path, "[log]\nlevel = \"info\"\n").unwrap();

    let provider = Arc::new(FileProvider::new(
        path.clone(),
        "demo".to_owned(),
        "development".to_owned(),
    ));
    let center = ConfigCenter::new(base_config(), provider.clone(), None).expect("center");
    center.init().await.expect("init");
    assert_eq!(center.get().log.level, "info");

    // 改文件：等一秒让修改时间变化，再轮询。
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    std::fs::write(&path, "[log]\nlevel = \"error\"\n").unwrap();
    let outcome = center.poll_once().await.expect("poll");
    assert!(
        matches!(outcome, ReloadOutcome::Reloaded { .. }),
        "{outcome:?}"
    );
    assert_eq!(center.get().log.level, "error");
}

#[tokio::test]
async fn remote_snapshot_overrides_base_but_not_env() {
    // 优先级：默认值 < 文件 < 环境变量 < 远端快照。
    // 这里 base 已是文件+环境变量合并后的值，远端快照在其上叠加。
    let mut base = base_config();
    base.log.level = "warn".to_owned(); // 模拟环境变量 APP__LOG__LEVEL=warn
    let provider = Arc::new(MemoryProvider::new());
    let center = ConfigCenter::new(base, provider.clone(), None).expect("center");
    center.init().await.expect("init");

    provider.publish(snapshot(
        "demo",
        "development",
        1,
        "[log]\nlevel = \"error\"\n",
    ));
    let outcome = center.poll_once().await.expect("poll");
    assert!(matches!(outcome, ReloadOutcome::Reloaded { .. }));
    assert_eq!(center.get().log.level, "error");
}
