//! M4 验证：配置中心多 Provider 与 reload 重读。
//!
//! - 合并优先级：默认值 < 文件 < 环境变量 < 远端快照（单测在 config 模块里）；
//! - reload 重读文件 + 环境变量：改文件后 reload 生效，非法配置被拒绝保留旧值；
//! - 不可热更新项（server/database）变化时提示需重启，不替换；
//! - 配置不落库：没有快照表，Provider 只在内存里流转。
#![cfg(all(feature = "config-center", feature = "auth"))]

mod common;

use std::sync::Arc;

use silent_boot::config::AppConfig;
use silent_boot::config_center::{
    ConfigCenter, FileProvider, MemoryProvider, ReloadOutcome, snapshot,
};

fn base_config() -> AppConfig {
    let mut config = AppConfig::default();
    config.app.name = "demo".to_owned();
    config
}

#[tokio::test]
async fn reload_rereads_files_and_applies_changes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(
        config_dir.join("app.toml"),
        "[app]\nname = \"demo\"\n[log]\nlevel = \"info\"\n",
    )
    .unwrap();

    let center = ConfigCenter::new(
        base_config(),
        Arc::new(MemoryProvider::new()),
        dir.path().to_path_buf(),
    );
    center.init().await.expect("init");
    assert_eq!(center.get().log.level, "info");

    // 改文件后 reload：新值生效。
    std::fs::write(
        config_dir.join("app.toml"),
        "[app]\nname = \"demo\"\n[log]\nlevel = \"debug\"\n",
    )
    .unwrap();
    let outcome = center.reload().await.expect("reload");
    assert!(
        matches!(outcome, ReloadOutcome::Reloaded { .. }),
        "{outcome:?}"
    );
    assert_eq!(center.get().log.level, "debug");

    // 再 reload：没有变化。
    let outcome = center.reload().await.expect("reload again");
    assert_eq!(outcome, ReloadOutcome::Unchanged);
}

#[tokio::test]
async fn invalid_reloaded_config_is_rejected_and_old_kept() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(
        config_dir.join("app.toml"),
        "[app]\nname = \"demo\"\n[server]\nlisten = \"127.0.0.1:8080\"\n",
    )
    .unwrap();

    let center = ConfigCenter::new(
        base_config(),
        Arc::new(MemoryProvider::new()),
        dir.path().to_path_buf(),
    );
    center.init().await.expect("init");

    // 非法配置：listen 不是合法地址。
    std::fs::write(
        config_dir.join("app.toml"),
        "[app]\nname = \"demo\"\n[server]\nlisten = \"not-an-addr\"\n",
    )
    .unwrap();
    let outcome = center.reload().await.expect("reload");
    assert!(
        matches!(outcome, ReloadOutcome::Rejected { .. }),
        "{outcome:?}"
    );
    assert_eq!(center.get().server.listen, "127.0.0.1:8080");
    assert!(center.last_error().is_some());
}

#[tokio::test]
async fn restart_required_keys_are_not_applied() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(
        config_dir.join("app.toml"),
        "[app]\nname = \"demo\"\n[server]\nlisten = \"127.0.0.1:8080\"\n",
    )
    .unwrap();

    let center = ConfigCenter::new(
        base_config(),
        Arc::new(MemoryProvider::new()),
        dir.path().to_path_buf(),
    );
    center.init().await.expect("init");

    // 只改不可热更新的 server.listen。
    std::fs::write(
        config_dir.join("app.toml"),
        "[app]\nname = \"demo\"\n[server]\nlisten = \"127.0.0.1:9090\"\n",
    )
    .unwrap();
    let outcome = center.reload().await.expect("reload");
    assert!(
        matches!(outcome, ReloadOutcome::RestartRequired { .. }),
        "{outcome:?}"
    );
    assert_eq!(center.get().server.listen, "127.0.0.1:8080");
}

#[tokio::test]
async fn remote_snapshot_overrides_base_on_reload() {
    // 优先级：默认值 < 文件 < 环境变量 < 远端快照。
    let provider = Arc::new(MemoryProvider::new());
    let dir = tempfile::tempdir().expect("temp dir");
    let center = ConfigCenter::new(base_config(), provider.clone(), dir.path().to_path_buf());
    center.init().await.expect("init");

    provider.publish(snapshot(
        "demo",
        "development",
        1,
        "[log]\nlevel = \"error\"\n",
    ));
    let outcome = center.reload().await.expect("reload");
    assert!(
        matches!(outcome, ReloadOutcome::Reloaded { .. }),
        "{outcome:?}"
    );
    assert_eq!(center.get().log.level, "error");
}

#[tokio::test]
async fn file_provider_picks_up_changes_on_reload() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("app.toml");
    std::fs::write(&path, "[log]\nlevel = \"info\"\n").unwrap();

    let provider = Arc::new(FileProvider::new(
        path.clone(),
        "demo".to_owned(),
        "development".to_owned(),
    ));
    let center = ConfigCenter::new(base_config(), provider.clone(), dir.path().to_path_buf());
    center.init().await.expect("init");
    assert_eq!(center.get().log.level, "info");

    // 改文件：等一秒让修改时间变化，再 reload。
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    std::fs::write(&path, "[log]\nlevel = \"error\"\n").unwrap();
    let outcome = center.reload().await.expect("reload");
    assert!(
        matches!(outcome, ReloadOutcome::Reloaded { .. }),
        "{outcome:?}"
    );
    assert_eq!(center.get().log.level, "error");
}

#[tokio::test]
async fn failed_reload_enters_failed_state_and_self_heals() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config_dir = dir.path().join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(
        config_dir.join("app.toml"),
        "[app]\nname = \"demo\"\n[log]\nlevel = \"info\"\n",
    )
    .unwrap();

    let center = Arc::new(ConfigCenter::with_retry(
        base_config(),
        Arc::new(MemoryProvider::new()),
        dir.path().to_path_buf(),
        std::time::Duration::from_millis(200),
    ));
    center.init().await.expect("init");
    assert!(!center.is_failed());

    // 写错配置并 reload：进入失败状态，旧配置保留。
    std::fs::write(
        config_dir.join("app.toml"),
        "[app]\nname = \"demo\"\n[server]\nlisten = \"not-an-addr\"\n",
    )
    .unwrap();
    let outcome = center.reload().await.expect("reload");
    assert!(matches!(outcome, ReloadOutcome::Rejected { .. }), "{outcome:?}");
    assert!(center.is_failed());
    assert_eq!(center.get().log.level, "info");

    // 起自愈循环：配置还错着时不恢复。
    let heal = {
        let center = center.clone();
        tokio::spawn(async move {
            center
                .run_self_heal(std::future::pending::<()>())
                .await;
        })
    };
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(center.is_failed());

    // 把配置改对：自愈循环应自动恢复，不用再手动 reload。
    std::fs::write(
        config_dir.join("app.toml"),
        "[app]\nname = \"demo\"\n[log]\nlevel = \"debug\"\n",
    )
    .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    assert!(!center.is_failed(), "self-heal should clear failed state");
    assert_eq!(center.get().log.level, "debug");
    heal.abort();
}
