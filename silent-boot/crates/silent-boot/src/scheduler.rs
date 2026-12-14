//! 定时任务调度：读 `sys_job` 定义、按 cron 到点触发、抢租约锁后执行、写 `sys_job_log`。
//!
//! 设计见 `docs/design.md` §9.2：
//! - 互斥在框架层实现，不依赖 Silent `scheduler` 的存储（其 `Storage` trait 私有且只有 MySQL 实现）；
//! - 到点先抢 `sb_locks` 里的租约锁（锁名 `job:<id>`，复用 [`crate::db::lock`]），抢到才执行；
//! - `mutex = 1`（cluster）：全集群只执行一次，锁名 `job:<id>`；
//!   `mutex = 2`（per_node）：每节点各执行一次，锁名 `job:<id>@<instance>`，
//!   只防同一节点上自己跟自己重叠；
//! - 执行期间定时续租，结束释放；执行结果（成功/失败/跳过）都写 `sys_job_log`。
//!
//! 任务处理函数由应用注册：`handler` 是 `sys_job.handler` 里的名字，
//! 处理函数拿到 [`JobContext`]（含数据库连接、任务定义、实例标识）干活，
//! 返回 `Err` 时记失败日志。没注册的 handler 到点只记一条失败日志，不崩调度循环。
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Local, NaiveDateTime};
use cron::Schedule;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, DbErr, EntityTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set,
};

use crate::db::entity::{sys_job, sys_job_log};
use crate::db::lock::{LockOptions, acquire};

/// `sys_job.mutex`：全集群只执行一次。
pub const MUTEX_CLUSTER: i8 = 1;
/// `sys_job.mutex`：每个节点各执行一次。
pub const MUTEX_PER_NODE: i8 = 2;
/// `sys_job.status`：启用。
pub const STATUS_ENABLED: i8 = 1;
/// `sys_job.status`：停用。
pub const STATUS_DISABLED: i8 = 0;
/// `sys_job_log.status`：执行成功。
pub const LOG_SUCCESS: &str = "success";
/// `sys_job_log.status`：执行失败（处理函数返回错误、或 handler 未注册）。
pub const LOG_FAILED: &str = "failed";
/// `sys_job_log.status`：没抢到锁，本轮跳过（别的实例正在执行）。
pub const LOG_SKIPPED: &str = "skipped";

/// 一次任务执行的上下文，处理函数通过它拿数据库连接和任务信息。
pub struct JobContext {
    /// 数据库连接（默认连接）。
    pub db: DatabaseConnection,
    /// 任务定义（触发这一轮的 `sys_job` 行）。
    pub job: sys_job::Model,
    /// 本实例标识（`INSTANCE_ID` 环境变量，缺省用主机名或 pid）。
    pub instance: String,
    /// 本轮计划触发时刻。
    pub scheduled_at: NaiveDateTime,
}

/// 任务处理函数。返回 `Err` 表示本轮失败，错误信息进 `sys_job_log.error_message`。
pub type JobHandler = Arc<
    dyn Fn(JobContext) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>> + Send + Sync,
>;

/// 处理函数注册表：`sys_job.handler` 名字 → 处理函数。
#[derive(Clone, Default)]
pub struct JobRegistry {
    handlers: Arc<HashMap<String, JobHandler>>,
}

impl JobRegistry {
    /// 空注册表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册一个处理函数，返回新注册表（链式调用）。
    pub fn register<F, Fut>(self, name: impl Into<String>, handler: F) -> Self
    where
        F: Fn(JobContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        let mut handlers = (*self.handlers).clone();
        handlers.insert(name.into(), Arc::new(move |ctx| Box::pin(handler(ctx))));
        Self {
            handlers: Arc::new(handlers),
        }
    }

    /// 按名字取处理函数。
    pub fn get(&self, name: &str) -> Option<JobHandler> {
        self.handlers.get(name).cloned()
    }

    /// 已注册的 handler 名字（排序后）。
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.handlers.keys().cloned().collect();
        names.sort();
        names
    }

    /// 是否一个处理函数都没注册。
    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }
}

/// 调度器配置。
#[derive(Debug, Clone)]
pub struct SchedulerConfig {
    /// 本实例标识。缺省取 `INSTANCE_ID` 环境变量，再缺省用主机名，最后用 `pid-<pid>`。
    pub instance: String,
    /// 每轮扫描 `sys_job` 的间隔。默认 5 秒。
    pub scan_interval: Duration,
    /// 抢锁等待：到点后最多等多久拿锁。默认 0（拿不到立刻跳过本轮）。
    pub lock_timeout: Duration,
    /// 租约时长：执行期间每隔租约的三分之一续租一次。默认 60 秒。
    pub lease: Duration,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            instance: instance_id(),
            scan_interval: Duration::from_secs(5),
            lock_timeout: Duration::ZERO,
            lease: Duration::from_secs(60),
        }
    }
}

/// 本实例标识：`INSTANCE_ID` 环境变量 → 主机名 → `pid-<pid>`。
pub fn instance_id() -> String {
    crate::config::SchedulerConfig::default().instance_or_default()
}

/// 一轮扫描里单个任务的判定结果（写日志和测试断言用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TickOutcome {
    /// 还没到点。
    NotDue,
    /// 到点了，抢到锁并执行完（`Ok`/`Err` 是处理函数的结果）。
    Ran(Result<(), String>),
    /// 到点了但没抢到锁，本轮跳过。
    SkippedLocked,
    /// handler 没注册。
    UnknownHandler,
    /// cron 表达式解析不了。
    InvalidCron(String),
}

/// 调度器：持有数据库连接、处理函数注册表和配置，周期性扫描 `sys_job`。
pub struct Scheduler {
    db: DatabaseConnection,
    registry: JobRegistry,
    config: SchedulerConfig,
}

impl Scheduler {
    /// 用数据库连接、注册表和配置建调度器。
    pub fn new(db: DatabaseConnection, registry: JobRegistry, config: SchedulerConfig) -> Self {
        Self {
            db,
            registry,
            config,
        }
    }

    /// 本实例标识。
    pub fn instance(&self) -> &str {
        &self.config.instance
    }

    /// 处理函数注册表。
    pub fn registry(&self) -> &JobRegistry {
        &self.registry
    }

    /// 扫描一轮 `sys_job`：启用的任务逐个判定，到点且抢到锁的执行。
    ///
    /// 返回每个任务的判定结果（按任务 id 顺序）。数据库读不到时返回错误，
    /// 调用方（[`Scheduler::run`]）只打日志不退出。
    pub async fn tick(&self, now: DateTime<Local>) -> Result<Vec<(String, TickOutcome)>, DbErr> {
        let jobs = sys_job::Entity::find()
            .filter(sys_job::Column::Status.eq(STATUS_ENABLED))
            .filter(sys_job::Column::DeletedAt.is_null())
            .order_by_asc(sys_job::Column::Id)
            .all(&self.db)
            .await?;
        let mut outcomes = Vec::with_capacity(jobs.len());
        for job in jobs {
            let outcome = self.run_due(&job, now).await;
            outcomes.push((job.id.clone(), outcome));
        }
        Ok(outcomes)
    }

    /// 判定单个任务这一轮是否到点、是否执行。
    async fn run_due(&self, job: &sys_job::Model, now: DateTime<Local>) -> TickOutcome {
        let schedule = match Schedule::from_str(&job.cron) {
            Ok(schedule) => schedule,
            Err(e) => {
                self.log(
                    job,
                    LOG_FAILED,
                    Some(&format!("cron 解析失败：{e}")),
                    now,
                    None,
                )
                .await;
                return TickOutcome::InvalidCron(format!("cron 解析失败：{e}"));
            }
        };
        if !schedule.includes(now) {
            return TickOutcome::NotDue;
        }
        let Some(handler) = self.registry.get(&job.handler) else {
            let message = format!("handler {:?} 未注册", job.handler);
            self.log(job, LOG_FAILED, Some(&message), now, None).await;
            return TickOutcome::UnknownHandler;
        };
        let lock_name = lock_name(job, &self.config.instance);
        let options = LockOptions {
            lease: self.config.lease,
            poll_interval: Duration::from_millis(50),
            timeout: self.config.lock_timeout,
        };
        let guard = match acquire(&self.db, &lock_name, &self.config.instance, &options).await {
            Ok(guard) => guard,
            Err(_) => {
                self.log(job, LOG_SKIPPED, None, now, None).await;
                return TickOutcome::SkippedLocked;
            }
        };
        // 执行期间定时续租：租约的三分之一一个周期，续租失败（锁被接管）只打日志，
        // 本轮结果仍按处理函数返回为准。续租任务用独立的连接克隆，不借用 guard 本身。
        let renew_task = {
            let db = self.db.clone();
            let name = lock_name.clone();
            let owner = self.config.instance.clone();
            let lease = self.config.lease;
            let interval = (lease / 3).max(Duration::from_millis(10));
            let job_id = job.id.clone();
            tokio::spawn(async move {
                let mut ticker = tokio::time::interval(interval);
                ticker.tick().await;
                loop {
                    ticker.tick().await;
                    match crate::db::lock::renew(&db, &name, &owner, lease).await {
                        Ok(true) => {}
                        Ok(false) => {
                            tracing::warn!(job = %job_id, "任务锁续租失败，锁可能已被接管");
                            break;
                        }
                        Err(e) => {
                            tracing::warn!(job = %job_id, error = %e, "任务锁续租出错");
                            break;
                        }
                    }
                }
            })
        };
        let ctx = JobContext {
            db: self.db.clone(),
            job: job.clone(),
            instance: self.config.instance.clone(),
            scheduled_at: now.naive_local(),
        };
        let result = handler(ctx).await;
        renew_task.abort();
        let (status, message) = match &result {
            Ok(()) => (LOG_SUCCESS, None),
            Err(e) => (LOG_FAILED, Some(e.as_str())),
        };
        self.log(job, status, message, now, Some(now)).await;
        guard.release().await;
        TickOutcome::Ran(result)
    }

    /// 写一条执行日志。写失败只打警告，不影响调度本身。
    async fn log(
        &self,
        job: &sys_job::Model,
        status: &str,
        error_message: Option<&str>,
        started_at: DateTime<Local>,
        finished_at: Option<DateTime<Local>>,
    ) {
        let model = sys_job_log::ActiveModel {
            id: Set(scru128::new_string()),
            job_id: Set(Some(job.id.clone())),
            job_name: Set(Some(job.name.clone())),
            handler: Set(Some(job.handler.clone())),
            status: Set(status.to_owned()),
            error_message: Set(error_message.map(str::to_owned)),
            started_at: Set(started_at.naive_local()),
            finished_at: Set(finished_at.map(|value| value.naive_local())),
        };
        if let Err(e) = model.insert(&self.db).await {
            tracing::warn!(job = %job.id, error = %e, "写任务执行日志失败");
        }
    }

    /// 周期扫描循环，直到 `shutdown` 完成。扫描出错只打日志，下一轮继续。
    pub async fn run(self: Arc<Self>, shutdown: impl Future<Output = ()> + Send + 'static) {
        tokio::pin!(shutdown);
        let mut ticker = tokio::time::interval(self.config.scan_interval);
        // 第一 tick 立刻执行一次扫描（interval 默认立即 tick），之后按间隔。
        loop {
            tokio::select! {
                _ = &mut shutdown => break,
                _ = ticker.tick() => {
                    match self.tick(Local::now()).await {
                        Ok(outcomes) => {
                            for (job_id, outcome) in outcomes {
                                if matches!(outcome, TickOutcome::Ran(Err(_)) | TickOutcome::UnknownHandler | TickOutcome::InvalidCron(_)) {
                                    tracing::warn!(job = %job_id, outcome = ?outcome, "定时任务本轮未成功");
                                }
                            }
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "扫描 sys_job 失败，下一轮重试");
                        }
                    }
                }
            }
        }
    }
}

/// 锁名：cluster 用 `job:<id>`，per_node 用 `job:<id>@<instance>`。
pub fn lock_name(job: &sys_job::Model, instance: &str) -> String {
    if job.mutex == MUTEX_PER_NODE {
        format!("job:{}@{instance}", job.id)
    } else {
        format!("job:{}", job.id)
    }
}

/// 查某个任务最近的执行日志（监控页和管理接口用）。
pub async fn recent_logs(
    db: &DatabaseConnection,
    job_id: &str,
    limit: u64,
) -> Result<Vec<sys_job_log::Model>, DbErr> {
    sys_job_log::Entity::find()
        .filter(sys_job_log::Column::JobId.eq(job_id))
        .order_by_desc(sys_job_log::Column::StartedAt)
        .limit(limit)
        .all(db)
        .await
}

/// 查全部任务的执行日志（监控页用），按开始时间倒序。
pub async fn recent_all_logs(
    db: &DatabaseConnection,
    limit: u64,
) -> Result<Vec<sys_job_log::Model>, DbErr> {
    sys_job_log::Entity::find()
        .order_by_desc(sys_job_log::Column::StartedAt)
        .limit(limit)
        .all(db)
        .await
}

/// 统计 `sys_job_log` 总数（分页用）。
pub async fn count_logs(db: &DatabaseConnection) -> Result<u64, DbErr> {
    sys_job_log::Entity::find().count(db).await
}
