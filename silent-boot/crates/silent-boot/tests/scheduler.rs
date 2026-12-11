//! M5 验证：定时任务调度与互斥（`docs/design.md` §9.2、V11）。
//!
//! - cluster 互斥：两个实例同时到点，只有一个执行（计数验证），另一个记 skipped；
//! - per_node：两个实例各执行一次；
//! - 未注册 handler / cron 写错：记 failed 日志，不崩调度；
//! - 停用与软删的任务不执行；
//! - 长任务执行期间续租，租约不被接管。
#![cfg(feature = "scheduler")]
mod common;
use chrono::{Local, TimeZone};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};
use silent_boot::db::entity::{sys_job, sys_job_log};
use silent_boot::db::migrate::{FrameworkMigrator, MigrationRunner, NoMigrations};
use silent_boot::scheduler::{
    JobRegistry, MUTEX_CLUSTER, MUTEX_PER_NODE, STATUS_DISABLED, STATUS_ENABLED, Scheduler,
    SchedulerConfig, TickOutcome,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
/// 每个测试独立的执行计数器（进程级静态会被并行测试互相污染）。
type Counter = Arc<AtomicUsize>;
fn counter() -> Counter {
    Arc::new(AtomicUsize::new(0))
}
/// 每分钟都触发的 cron（秒 分 时 日 月 周）。
const EVERY_MINUTE: &str = "0 * * * * *";
/// 建库并跑框架迁移（建出 sys_job / sys_job_log）。
async fn migrated_db() -> (tempfile::TempDir, sea_orm::DatabaseConnection) {
    let (dir, db) = common::temp_db().await;
    MigrationRunner::new("scheduler-test")
        .up(&db, &FrameworkMigrator, &NoMigrations, None)
        .await
        .expect("framework migrations");
    (dir, db)
}
async fn insert_job(
    db: &sea_orm::DatabaseConnection,
    id: &str,
    handler: &str,
    cron: &str,
    mutex: i8,
    status: i8,
) {
    let now = chrono::Local::now().naive_local();
    sys_job::ActiveModel {
        id: Set(id.to_owned()),
        name: Set(format!("job-{id}")),
        cron: Set(cron.to_owned()),
        handler: Set(handler.to_owned()),
        mutex: Set(mutex),
        status: Set(status),
        remark: Set(None),
        created_by: Set(None),
        updated_by: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        deleted_at: Set(None),
    }
    .insert(db)
    .await
    .expect("insert sys_job");
}
fn scheduler(db: sea_orm::DatabaseConnection, instance: &str, registry: JobRegistry) -> Scheduler {
    Scheduler::new(
        db,
        registry,
        SchedulerConfig {
            instance: instance.to_owned(),
            scan_interval: Duration::from_secs(5),
            lock_timeout: Duration::ZERO,
            lease: Duration::from_secs(60),
        },
    )
}
fn counting_registry(counter: &Counter) -> JobRegistry {
    let counter = counter.clone();
    JobRegistry::new().register("count", move |_ctx| {
        let counter = counter.clone();
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    })
}
fn slow_registry(counter: &Counter, hold: Duration) -> JobRegistry {
    let counter = counter.clone();
    JobRegistry::new().register("slow", move |_ctx| {
        let counter = counter.clone();
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(hold).await;
            Ok(())
        }
    })
}
async fn log_statuses(
    db: &sea_orm::DatabaseConnection,
    job_id: &str,
) -> Vec<(String, Option<String>)> {
    let rows = sys_job_log::Entity::find()
        .filter(sys_job_log::Column::JobId.eq(job_id))
        .all(db)
        .await
        .expect("read sys_job_log");
    rows.into_iter()
        .map(|row| (row.status, row.error_message))
        .collect()
}
/// 一个整分钟时刻，保证 EVERY_MINUTE 到点。
fn due_now() -> chrono::DateTime<Local> {
    let now = Local::now();
    Local
        .with_ymd_and_hms(now.format("%Y").to_string().parse().unwrap(), 1, 1, 0, 0, 0)
        .unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cluster_mutex_runs_once_across_two_instances() {
    let runs = counter();
    let (dir, db_a) = migrated_db().await;
    let db_b = common::connect_again(&dir).await;
    insert_job(
        &db_a,
        "job-cluster",
        "slow",
        EVERY_MINUTE,
        MUTEX_CLUSTER,
        STATUS_ENABLED,
    )
    .await;
    let a = Arc::new(scheduler(
        db_a.clone(),
        "instance-a",
        slow_registry(&runs, Duration::from_millis(800)),
    ));
    let b = scheduler(
        db_b,
        "instance-b",
        slow_registry(&runs, Duration::from_millis(800)),
    );
    let now = due_now();
    let a_tick = tokio::spawn({
        let a = a.clone();
        async move { a.tick(now).await }
    });
    // a 已抢到锁并在执行中，b 再 tick 只能跳过。
    tokio::time::sleep(Duration::from_millis(200)).await;
    let out_b = b.tick(now).await.expect("tick b");
    let out_a = a_tick.await.expect("join a").expect("tick a");
    let out_b = vec![out_b];
    let ran = [&out_a, &out_b[0]]
        .iter()
        .filter(|out| {
            out.iter()
                .any(|(_, outcome)| matches!(outcome, TickOutcome::Ran(Ok(()))))
        })
        .count();
    let skipped = [&out_a, &out_b[0]]
        .iter()
        .filter(|out| {
            out.iter()
                .any(|(_, outcome)| matches!(outcome, TickOutcome::SkippedLocked))
        })
        .count();
    assert_eq!(
        ran, 1,
        "exactly one instance should run: {out_a:?} {out_b:?}"
    );
    assert_eq!(
        skipped, 1,
        "the other instance should skip: {out_a:?} {out_b:?}"
    );
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    let logs = log_statuses(&db_a, "job-cluster").await;
    assert_eq!(logs.len(), 2, "one success + one skipped log: {logs:?}");
    assert!(logs.iter().any(|(status, _)| status == "success"));
    assert!(logs.iter().any(|(status, _)| status == "skipped"));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn per_node_mutex_runs_on_each_instance() {
    let runs = counter();
    let (dir, db_a) = migrated_db().await;
    let db_b = common::connect_again(&dir).await;
    insert_job(
        &db_a,
        "job-per-node",
        "count",
        EVERY_MINUTE,
        MUTEX_PER_NODE,
        STATUS_ENABLED,
    )
    .await;
    let a = scheduler(db_a.clone(), "instance-a", counting_registry(&runs));
    let b = scheduler(db_b, "instance-b", counting_registry(&runs));
    let now = due_now();
    let (out_a, out_b) = tokio::join!(a.tick(now), b.tick(now));
    for out in [&out_a.expect("tick a"), &out_b.expect("tick b")] {
        assert!(
            out.iter()
                .any(|(_, outcome)| matches!(outcome, TickOutcome::Ran(Ok(())))),
            "each instance should run its own copy: {out:?}"
        );
    }
    assert_eq!(runs.load(Ordering::SeqCst), 2);
    let logs = log_statuses(&db_a, "job-per-node").await;
    assert_eq!(logs.len(), 2);
    assert!(logs.iter().all(|(status, _)| status == "success"));
}
#[tokio::test]
async fn unknown_handler_and_bad_cron_log_failed_without_running() {
    let runs = counter();
    let (_dir, db) = migrated_db().await;
    insert_job(
        &db,
        "job-unknown",
        "missing",
        EVERY_MINUTE,
        MUTEX_CLUSTER,
        STATUS_ENABLED,
    )
    .await;
    insert_job(
        &db,
        "job-bad-cron",
        "count",
        "not a cron",
        MUTEX_CLUSTER,
        STATUS_ENABLED,
    )
    .await;
    insert_job(
        &db,
        "job-disabled",
        "count",
        EVERY_MINUTE,
        MUTEX_CLUSTER,
        STATUS_DISABLED,
    )
    .await;
    let s = scheduler(db.clone(), "instance-a", counting_registry(&runs));
    let outcomes = s.tick(due_now()).await.expect("tick");
    let by_id: std::collections::HashMap<&str, &TickOutcome> = outcomes
        .iter()
        .map(|(id, outcome)| (id.as_str(), outcome))
        .collect();
    assert!(matches!(by_id["job-unknown"], TickOutcome::UnknownHandler));
    assert!(matches!(by_id["job-bad-cron"], TickOutcome::InvalidCron(_)));
    assert!(
        !by_id.contains_key("job-disabled"),
        "disabled jobs are not scanned"
    );
    assert_eq!(runs.load(Ordering::SeqCst), 0);
    let unknown_logs = log_statuses(&db, "job-unknown").await;
    assert_eq!(unknown_logs.len(), 1);
    assert_eq!(unknown_logs[0].0, "failed");
    assert!(
        unknown_logs[0]
            .1
            .as_deref()
            .unwrap_or_default()
            .contains("未注册")
    );
    let bad_logs = log_statuses(&db, "job-bad-cron").await;
    assert_eq!(bad_logs.len(), 1);
    assert_eq!(bad_logs[0].0, "failed");
}
#[tokio::test]
async fn not_due_jobs_do_not_run_or_log() {
    let runs = counter();
    let (_dir, db) = migrated_db().await;
    // 每小时第 30 分才触发；due_now 是整点，不到点。
    insert_job(
        &db,
        "job-hourly",
        "count",
        "0 30 * * * *",
        MUTEX_CLUSTER,
        STATUS_ENABLED,
    )
    .await;
    let s = scheduler(db.clone(), "instance-a", counting_registry(&runs));
    let outcomes = s.tick(due_now()).await.expect("tick");
    assert!(matches!(outcomes[0].1, TickOutcome::NotDue));
    assert_eq!(runs.load(Ordering::SeqCst), 0);
    assert!(log_statuses(&db, "job-hourly").await.is_empty());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn long_job_renews_lease_so_others_cannot_take_over() {
    let runs = counter();
    let (dir, db_a) = migrated_db().await;
    let db_b = common::connect_again(&dir).await;
    insert_job(
        &db_a,
        "job-long",
        "slow",
        EVERY_MINUTE,
        MUTEX_CLUSTER,
        STATUS_ENABLED,
    )
    .await;
    let slow = slow_registry(&runs, Duration::from_millis(1200));
    let config = |instance: &str| SchedulerConfig {
        instance: instance.to_owned(),
        scan_interval: Duration::from_secs(5),
        lock_timeout: Duration::ZERO,
        // 租约 300ms，续租周期 100ms：不续租的话 300ms 后就会被接管。
        lease: Duration::from_millis(300),
    };
    let a = Arc::new(Scheduler::new(
        db_a.clone(),
        slow.clone(),
        config("instance-a"),
    ));
    let b = Scheduler::new(db_b, slow, config("instance-b"));
    let now = due_now();
    let a_tick = tokio::spawn({
        let a = a.clone();
        async move { a.tick(now).await }
    });
    // a 已开跑后 b 再 tick：租约被续着，b 只能跳过。
    tokio::time::sleep(Duration::from_millis(500)).await;
    let out_b = b.tick(now).await.expect("tick b");
    let out_a = a_tick.await.expect("join a").expect("tick a");
    assert!(
        out_a
            .iter()
            .any(|(_, outcome)| matches!(outcome, TickOutcome::Ran(Ok(())))),
        "a should finish: {out_a:?}"
    );
    assert!(
        out_b
            .iter()
            .any(|(_, outcome)| matches!(outcome, TickOutcome::SkippedLocked)),
        "b should skip while a renews: {out_b:?}"
    );
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}
