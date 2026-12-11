//! 配置中心：多 Provider 配置分发与热更新，见 `docs/design.md` §8。
//!
//! 配置来源分层（后面的覆盖前面的）：
//! 1. 内置默认值（`AppConfig::default`）；
//! 2. `config/app.toml` + `config/app.<env>.toml`；
//! 3. 环境变量 `APP__…`；
//! 4. 配置中心 Provider（可选，`[config_center]` 段开启）。
//!
//! 配置不落库：文件和环境变量本身就是配置源，改完用 `bin reload`
//! （发 SIGHUP）触发进程内重读，校验通过才原子替换；校验失败保留旧配置。
//! 不可热更新的项（监听地址、数据库地址等）变化时只告警“需重启生效”。
//!
//! Provider 只负责“远端那一份配置是什么”：
//! - `none`：不接配置中心，只用文件与环境变量（默认）；
//! - `file`：读本地配置文件（开发用），`bin reload` 时重读；
//! - `http`：从 HTTP 接口拉配置快照（对接任意配置服务，如 Nacos 的 HTTP API、
//!   自建配置服务），`bin reload` 时拉取。
//!
//! etcd/Nacos 的原生客户端留待后续按需加 Provider 实现，trait 不变。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use arc_swap::ArcSwap;
use async_trait::async_trait;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::config::{AppConfig, ConfigError};

/// 一份远端配置快照（不落库，只在内存里流转）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigSnapshot {
    /// 命名空间（应用名）。
    pub namespace: String,
    /// 环境名（development / test / production）。
    pub env: String,
    /// 版本号，单调递增；轮询只比这个。
    pub version: u64,
    /// 配置格式。
    pub format: ConfigFormat,
    /// 配置内容原文（TOML）。
    pub content: String,
    /// 内容校验和，只做“内容变没变”的判断。
    pub checksum: String,
    /// 发布时间。
    pub released_at: NaiveDateTime,
}

/// 快照内容格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigFormat {
    /// TOML（默认，与本地文件一致）。
    Toml,
    /// JSON。
    Json,
}

impl ConfigSnapshot {
    /// 把内容解析成 `toml::Value`（JSON 先转成 TOML 值）。
    pub fn parse_value(&self) -> Result<toml::Value, ConfigCenterError> {
        match self.format {
            ConfigFormat::Toml => {
                toml::from_str(&self.content).map_err(|source| ConfigCenterError::Parse {
                    version: self.version,
                    message: source.to_string(),
                })
            }
            ConfigFormat::Json => {
                let value: serde_json::Value =
                    serde_json::from_str(&self.content).map_err(|source| {
                        ConfigCenterError::Parse {
                            version: self.version,
                            message: source.to_string(),
                        }
                    })?;
                serde_json::to_string(&value)
                    .ok()
                    .and_then(|text| toml::from_str(&text).ok())
                    .ok_or_else(|| ConfigCenterError::Parse {
                        version: self.version,
                        message: "JSON 转 TOML 值失败".to_owned(),
                    })
            }
        }
    }

    /// 计算内容校验和（FNV-1a，只做“内容变没变”的判断，不做安全用途）。
    pub fn checksum_of(content: &str) -> String {
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in content.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!("{hash:016x}")
    }
}

/// 配置中心错误。
#[derive(Debug, thiserror::Error)]
pub enum ConfigCenterError {
    /// 拉取或读取失败。
    #[error("配置中心读取失败：{0}")]
    Fetch(String),
    /// 快照内容解析失败（带版本号，方便定位是哪次发布坏了）。
    #[error("配置快照 v{version} 解析失败：{message}")]
    Parse {
        /// 出问题的快照版本。
        version: u64,
        /// 解析错误信息。
        message: String,
    },
    /// 合并后的配置校验不通过。
    #[error("配置校验失败：{0}")]
    Invalid(#[from] ConfigError),
}

/// 配置来源。`fetch` 拉全量快照，`version` 只比版本号。
#[async_trait]
pub trait ConfigProvider: Send + Sync {
    /// 当前远端版本号。没有配置时返回 0。
    async fn version(&self) -> Result<u64, ConfigCenterError>;
    /// 拉全量快照。没有配置时返回 `None`。
    async fn fetch(&self) -> Result<Option<ConfigSnapshot>, ConfigCenterError>;
    /// Provider 名字，写进日志和状态接口。
    fn name(&self) -> &'static str;
}

/// 一次重读的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadOutcome {
    /// 没有变化，跳过。
    Unchanged,
    /// 已替换为新配置。
    Reloaded {
        /// 新版本号。
        version: u64,
        /// 变化的顶层键（app/server/database/…）。
        changed_keys: Vec<String>,
    },
    /// 新配置校验失败，保留旧配置。
    Rejected {
        /// 被拒绝的版本号。
        version: u64,
        /// 失败原因。
        reason: String,
    },
    /// 只有不可热更新的项变了，提示需重启，未替换。
    RestartRequired {
        /// 新版本号。
        version: u64,
        /// 变化的不可热更新键。
        keys: Vec<String>,
    },
}

/// 不可热更新的顶层键：变了要重启才生效。
const RESTART_KEYS: &[&str] = &["server", "database"];

/// 配置中心句柄：持有当前生效配置、Provider 与重读状态。
///
/// 配置不落库：启动时用文件 + 环境变量建基础配置，`reload()` 时
/// 重新读文件 + 环境变量（Provider 为 `file`/`http` 时再叠加远端快照），
/// 校验通过才原子替换。
pub struct ConfigCenter {
    /// 当前生效配置（原子替换，handler 读到的是整份一致的快照）。
    current: ArcSwap<AppConfig>,
    /// 配置来源。
    provider: Arc<dyn ConfigProvider>,
    /// 应用根目录（重读文件时用）。
    app_root: PathBuf,
    /// 已知版本号。
    known_version: std::sync::Mutex<u64>,
    /// 最近一次重读失败的原因（管理页展示）。
    last_error: std::sync::Mutex<Option<String>>,
    /// 当前是否处于失败状态（配置写错、远端不可达等）。
    /// 失败时自愈循环会周期性重试，配置改对后自动恢复。
    failed: std::sync::Mutex<bool>,
    /// 自愈重试间隔。
    retry_interval: Duration,
}

impl std::fmt::Debug for ConfigCenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigCenter")
            .field("provider", &self.provider.name())
            .field(
                "version",
                &self.known_version.lock().map(|g| *g).unwrap_or(0),
            )
            .finish_non_exhaustive()
    }
}

impl ConfigCenter {
    /// 用基础配置、Provider 和应用根目录建配置中心。
    pub fn new(base: AppConfig, provider: Arc<dyn ConfigProvider>, app_root: PathBuf) -> Self {
        Self::with_retry(base, provider, app_root, Duration::from_secs(5))
    }

    /// 带自愈重试间隔建配置中心。
    pub fn with_retry(
        base: AppConfig,
        provider: Arc<dyn ConfigProvider>,
        app_root: PathBuf,
        retry_interval: Duration,
    ) -> Self {
        Self {
            current: ArcSwap::from_pointee(base),
            provider,
            app_root,
            known_version: std::sync::Mutex::new(0),
            last_error: std::sync::Mutex::new(None),
            failed: std::sync::Mutex::new(false),
            retry_interval,
        }
    }

    /// 当前生效配置。
    pub fn get(&self) -> Arc<AppConfig> {
        self.current.load_full()
    }

    /// 已知版本号。
    pub fn version(&self) -> u64 {
        *self.known_version.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 最近一次重读失败的原因。
    pub fn last_error(&self) -> Option<String> {
        self.last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Provider 名字。
    pub fn provider_name(&self) -> &'static str {
        self.provider.name()
    }

    /// 当前是否处于失败状态（配置写错或远端不可达，自愈循环正在重试）。
    pub fn is_failed(&self) -> bool {
        *self.failed.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn mark_failed(&self, reason: String) {
        *self.failed.lock().unwrap_or_else(|e| e.into_inner()) = true;
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(reason);
    }

    fn mark_ok(&self) {
        *self.failed.lock().unwrap_or_else(|e| e.into_inner()) = false;
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// 启动时拉一次远端配置：有快照就合并替换，没有就用基础配置。
    pub async fn init(&self) -> Result<(), ConfigCenterError> {
        match self.provider.fetch().await {
            Ok(Some(snapshot)) => {
                self.apply_snapshot(&snapshot)?;
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(e) => {
                tracing::warn!(error = %e, "配置中心不可达，使用基础配置");
                Ok(())
            }
        }
    }

    /// 重读一次：重新读文件 + 环境变量，Provider 为 file/http 时再叠加远端快照。
    ///
    /// 由 `bin reload`（SIGHUP）触发，也可直接调用。校验失败保留旧配置。
    pub async fn reload(&self) -> Result<ReloadOutcome, ConfigCenterError> {
        // 重新读文件 + 环境变量作为基础。读不到/校验不过：保留旧配置，记为 Rejected。
        let vars: Vec<(String, String)> = std::env::vars().collect();
        let base = match AppConfig::load_from(&self.app_root, vars) {
            Ok(base) => base,
            Err(e) => {
                let reason = e.to_string();
                self.mark_failed(reason.clone());
                return Ok(ReloadOutcome::Rejected {
                    version: self.version(),
                    reason,
                });
            }
        };
        // Provider 有远端快照时叠加在基础上。
        let snapshot = self.provider.fetch().await?;
        match snapshot {
            Some(snapshot) => self.apply_snapshot_on(&base, &snapshot),
            None => self.apply_config(base, 0),
        }
    }

    /// 把一份快照合并到基础配置上，校验通过才替换。
    fn apply_snapshot(
        &self,
        snapshot: &ConfigSnapshot,
    ) -> Result<ReloadOutcome, ConfigCenterError> {
        let base = self.current.load_full();
        self.apply_snapshot_on(&base, snapshot)
    }

    fn apply_snapshot_on(
        &self,
        base: &AppConfig,
        snapshot: &ConfigSnapshot,
    ) -> Result<ReloadOutcome, ConfigCenterError> {
        let remote_value = snapshot.parse_value()?;
        let mut merged = toml::Value::try_from(base).map_err(|source| {
            ConfigCenterError::Invalid(ConfigError::Invalid(format!(
                "基础配置序列化失败：{source}"
            )))
        })?;
        merge_toml(&mut merged, remote_value);
        let next: AppConfig = merged
            .try_into()
            .map_err(|source| ConfigCenterError::Invalid(ConfigError::Parse { source }))?;
        // 环境以基础配置为准，远端快照改不了 env（与文件加载一致）。
        let mut next = next;
        next.app.env = base.app.env;
        self.replace_if_valid(next, snapshot.version)
    }

    /// 直接用一份完整配置替换（reload 重读文件时用）。
    fn apply_config(
        &self,
        next: AppConfig,
        version: u64,
    ) -> Result<ReloadOutcome, ConfigCenterError> {
        self.replace_if_valid(next, version)
    }

    fn replace_if_valid(
        &self,
        next: AppConfig,
        version: u64,
    ) -> Result<ReloadOutcome, ConfigCenterError> {
        if let Err(e) = next.validate() {
            let reason = e.to_string();
            self.mark_failed(reason.clone());
            return Ok(ReloadOutcome::Rejected { version, reason });
        }
        let current = self.current.load_full();
        let changed = changed_top_keys(&current, &next);
        let restart: Vec<String> = changed
            .iter()
            .filter(|k| RESTART_KEYS.contains(&k.as_str()))
            .cloned()
            .collect();
        if !restart.is_empty() {
            *self.known_version.lock().unwrap_or_else(|e| e.into_inner()) = version;
            return Ok(ReloadOutcome::RestartRequired {
                version,
                keys: restart,
            });
        }
        if changed.is_empty() {
            *self.known_version.lock().unwrap_or_else(|e| e.into_inner()) = version;
            return Ok(ReloadOutcome::Unchanged);
        }
        self.current.store(Arc::new(next));
        *self.known_version.lock().unwrap_or_else(|e| e.into_inner()) = version;
        self.mark_ok();
        Ok(ReloadOutcome::Reloaded {
            version,
            changed_keys: changed,
        })
    }

    /// 自愈重试：处于失败状态时每隔 `retry_interval` 自动重试一次重读，
    /// 配置改对后自动恢复并清掉失败状态。正常状态下不做事（不轮询）。
    pub async fn run_self_heal(
        &self,
        shutdown: impl std::future::Future<Output = ()> + Send + 'static,
    ) {
        let mut tick = tokio::time::interval(self.retry_interval);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // 跳过第一 tick：启动时刚 init 过，不用立刻重试。
        tick.tick().await;
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                _ = tick.tick() => {
                    if !self.is_failed() {
                        continue;
                    }
                    match self.reload().await {
                        Ok(ReloadOutcome::Reloaded { version, changed_keys }) => {
                            tracing::info!(version, keys = ?changed_keys, "配置已自愈恢复");
                        }
                        Ok(ReloadOutcome::Unchanged) => {
                            // 配置和当前生效的一致（可能已是改对后的值）：清掉失败状态。
                            self.mark_ok();
                            tracing::info!("配置已自愈恢复（无变化）");
                        }
                        Ok(ReloadOutcome::Rejected { reason, .. }) => {
                            tracing::warn!(%reason, "配置仍不可用，继续重试");
                        }
                        Ok(ReloadOutcome::RestartRequired { keys, .. }) => {
                            tracing::warn!(keys = ?keys, "配置有不可热更新项变化，需重启生效");
                        }
                        Err(e) => {
                            self.mark_failed(e.to_string());
                            tracing::warn!(error = %e, "配置自愈重试失败");
                        }
                    }
                }
                _ = &mut shutdown => break,
            }
        }
    }

    /// 监听 SIGHUP（Unix）：收到就重读配置。进程退出时随 `shutdown` 一起停。
    #[cfg(unix)]
    pub async fn run_reload_listener(
        &self,
        shutdown: impl std::future::Future<Output = ()> + Send + 'static,
    ) {
        use tokio::signal::unix::{SignalKind, signal};
        let mut hup = match signal(SignalKind::hangup()) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "安装 SIGHUP 处理失败，reload 不可用");
                return;
            }
        };
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                _ = hup.recv() => {
                    match self.reload().await {
                        Ok(ReloadOutcome::Reloaded { version, changed_keys }) => {
                            tracing::info!(version, keys = ?changed_keys, "配置已重读");
                        }
                        Ok(ReloadOutcome::Rejected { version, reason }) => {
                            tracing::warn!(version, %reason, "配置重读被拒绝，保留旧配置");
                        }
                        Ok(ReloadOutcome::RestartRequired { version, keys }) => {
                            tracing::warn!(version, keys = ?keys, "配置有不可热更新项变化，需重启生效");
                        }
                        Ok(ReloadOutcome::Unchanged) => {}
                        Err(e) => {
                            tracing::warn!(error = %e, "配置重读失败");
                        }
                    }
                }
                _ = &mut shutdown => break,
            }
        }
    }
}

/// 把 `from` 并进 `into`：表逐层合并，数组和标量整体替换（与文件加载一致）。
pub fn merge_toml(into: &mut toml::Value, from: toml::Value) {
    match (into, from) {
        (toml::Value::Table(into), toml::Value::Table(from)) => {
            for (key, value) in from {
                match into.get_mut(&key) {
                    Some(slot) => merge_toml(slot, value),
                    None => {
                        into.insert(key, value);
                    }
                }
            }
        }
        (into, from) => *into = from,
    }
}

/// 两份配置的顶层键差异（按序列化后的值比）。
fn changed_top_keys(a: &AppConfig, b: &AppConfig) -> Vec<String> {
    let av = toml::Value::try_from(a).unwrap_or(toml::Value::String(String::new()));
    let bv = toml::Value::try_from(b).unwrap_or(toml::Value::String(String::new()));
    let (Some(at), Some(bt)) = (av.as_table(), bv.as_table()) else {
        return Vec::new();
    };
    let mut keys: Vec<String> = at
        .keys()
        .filter(|k| at.get(*k) != bt.get(*k))
        .cloned()
        .collect();
    keys.sort();
    keys
}

/// 不接配置中心时的 Provider：永远没有远端配置。
pub struct NoneProvider;

#[async_trait]
impl ConfigProvider for NoneProvider {
    async fn version(&self) -> Result<u64, ConfigCenterError> {
        Ok(0)
    }
    async fn fetch(&self) -> Result<Option<ConfigSnapshot>, ConfigCenterError> {
        Ok(None)
    }
    fn name(&self) -> &'static str {
        "none"
    }
}

/// 内存 Provider：测试和单机场景用，配置直接放内存里。
#[derive(Debug, Default)]
pub struct MemoryProvider {
    snapshot: std::sync::Mutex<Option<ConfigSnapshot>>,
}

impl MemoryProvider {
    /// 空 Provider。
    pub fn new() -> Self {
        Self::default()
    }

    /// 放一份快照（模拟一次发布）。
    pub fn publish(&self, snapshot: ConfigSnapshot) {
        *self.snapshot.lock().unwrap_or_else(|e| e.into_inner()) = Some(snapshot);
    }

    /// 清空。
    pub fn clear(&self) {
        *self.snapshot.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[async_trait]
impl ConfigProvider for MemoryProvider {
    async fn version(&self) -> Result<u64, ConfigCenterError> {
        Ok(self
            .snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.version)
            .unwrap_or(0))
    }
    async fn fetch(&self) -> Result<Option<ConfigSnapshot>, ConfigCenterError> {
        Ok(self
            .snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone())
    }
    fn name(&self) -> &'static str {
        "memory"
    }
}

/// 本地文件 Provider：读一个 TOML 文件，`bin reload` 时重读（开发用）。
///
/// 版本号用文件修改时间（秒级）：内容变了版本就变。
pub struct FileProvider {
    path: PathBuf,
    namespace: String,
    env: String,
}

impl FileProvider {
    /// 用文件路径和命名空间建 Provider。
    pub fn new(path: PathBuf, namespace: String, env: String) -> Self {
        Self {
            path,
            namespace,
            env,
        }
    }

    fn read_snapshot(&self) -> Result<Option<ConfigSnapshot>, ConfigCenterError> {
        let content = match std::fs::read_to_string(&self.path) {
            Ok(content) => content,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(ConfigCenterError::Fetch(format!(
                    "读取 {} 失败：{e}",
                    self.path.display()
                )));
            }
        };
        let checksum = ConfigSnapshot::checksum_of(&content);
        let modified = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Ok(Some(ConfigSnapshot {
            namespace: self.namespace.clone(),
            env: self.env.clone(),
            version: modified,
            format: ConfigFormat::Toml,
            content,
            checksum,
            released_at: chrono::Local::now().naive_local(),
        }))
    }
}

#[async_trait]
impl ConfigProvider for FileProvider {
    async fn version(&self) -> Result<u64, ConfigCenterError> {
        match std::fs::metadata(&self.path) {
            Ok(meta) => Ok(meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(e) => Err(ConfigCenterError::Fetch(format!(
                "读取 {} 元信息失败：{e}",
                self.path.display()
            ))),
        }
    }
    async fn fetch(&self) -> Result<Option<ConfigSnapshot>, ConfigCenterError> {
        self.read_snapshot()
    }
    fn name(&self) -> &'static str {
        "file"
    }
}

/// HTTP Provider：从 HTTP 接口拉配置快照。
///
/// 接口约定：
/// - `GET <url>?namespace=<ns>&env=<env>` 返回快照 JSON
///   （字段与 [`ConfigSnapshot`] 的序列化一致）；
/// - `GET <url>/version?namespace=<ns>&env=<env>` 返回 `{"version": N}`。
///
/// 对接 Nacos 时把 `url` 指到 Nacos 的配置接口并按其返回格式适配即可；
/// 原生 etcd/Nacos 客户端留待后续按需加。
pub struct HttpProvider {
    url: String,
    namespace: String,
    env: String,
    timeout: Duration,
    client: reqwest::Client,
}

impl HttpProvider {
    /// 用接口地址、命名空间和超时建 Provider。
    pub fn new(url: String, namespace: String, env: String, timeout: Duration) -> Self {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        Self {
            url,
            namespace,
            env,
            timeout,
            client,
        }
    }

    fn version_url(&self) -> String {
        format!(
            "{}/version?namespace={}&env={}",
            self.url.trim_end_matches('/'),
            self.namespace,
            self.env
        )
    }

    fn fetch_url(&self) -> String {
        format!(
            "{}?namespace={}&env={}",
            self.url.trim_end_matches('/'),
            self.namespace,
            self.env
        )
    }
}

#[async_trait]
impl ConfigProvider for HttpProvider {
    async fn version(&self) -> Result<u64, ConfigCenterError> {
        let resp = self
            .client
            .get(self.version_url())
            .timeout(self.timeout)
            .send()
            .await
            .map_err(|e| ConfigCenterError::Fetch(format!("请求 {} 失败：{e}", self.url)))?;
        if !resp.status().is_success() {
            return Err(ConfigCenterError::Fetch(format!(
                "请求 {} 返回 {}",
                self.version_url(),
                resp.status()
            )));
        }
        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ConfigCenterError::Fetch(format!("解析版本响应失败：{e}")))?;
        Ok(body.get("version").and_then(|v| v.as_u64()).unwrap_or(0))
    }

    async fn fetch(&self) -> Result<Option<ConfigSnapshot>, ConfigCenterError> {
        let resp = self
            .client
            .get(self.fetch_url())
            .timeout(self.timeout)
            .send()
            .await
            .map_err(|e| ConfigCenterError::Fetch(format!("请求 {} 失败：{e}", self.url)))?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(ConfigCenterError::Fetch(format!(
                "请求 {} 返回 {}",
                self.fetch_url(),
                resp.status()
            )));
        }
        let snapshot: ConfigSnapshot = resp
            .json()
            .await
            .map_err(|e| ConfigCenterError::Fetch(format!("解析配置快照失败：{e}")))?;
        Ok(Some(snapshot))
    }

    fn name(&self) -> &'static str {
        "http"
    }
}

/// 构造一份快照（测试用）。
pub fn snapshot(namespace: &str, env: &str, version: u64, content: &str) -> ConfigSnapshot {
    ConfigSnapshot {
        namespace: namespace.to_owned(),
        env: env.to_owned(),
        version,
        format: ConfigFormat::Toml,
        content: content.to_owned(),
        checksum: ConfigSnapshot::checksum_of(content),
        released_at: chrono::Local::now().naive_local(),
    }
}
