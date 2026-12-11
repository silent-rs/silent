//! 配置中心：多 Provider 配置分发与热更新，见 `docs/design.md` §8。
//!
//! 配置来源分层（后面的覆盖前面的）：
//! 1. 内置默认值（`AppConfig::default`）；
//! 2. `config/app.toml` + `config/app.<env>.toml`；
//! 3. 环境变量 `APP__…`；
//! 4. 配置中心 Provider（可选，`[config_center]` 段开启）。
//!
//! Provider 只负责“远端那一份配置是什么、版本是多少”，合并、校验、热替换由
//! [`ConfigCenter`] 统一做：拉到新快照 → 反序列化 + 校验 → 通过才原子替换；
//! 校验失败保留旧配置并告警。不可热更新的项（监听地址、数据库地址等）
//! 变化时只告警“需重启生效”，不替换。
//!
//! 内置 Provider：
//! - `none`：不接配置中心，只用文件与环境变量（默认）；
//! - `builtin`：快照存数据库 `sys_config_snapshot` 表，带版本号与发布记录；
//! - `file`：监听本地配置文件变化（开发用），改文件即热更新；
//! - `http`：从 HTTP 接口拉配置快照（对接任意配置服务，如 Nacos 的 HTTP API、
//!   自建配置服务），轮询版本号。
//!
//! etcd/Nacos 的原生客户端留待后续按需加 Provider 实现，trait 不变。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use arc_swap::ArcSwap;
use async_trait::async_trait;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::config::{AppConfig, ConfigError};

/// 一份远端配置快照。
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
    /// 内容校验和（SHA-256 十六进制），相同则忽略。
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
    /// 本地缓存读写失败。
    #[error("读写本地缓存 {path} 失败：{source}")]
    Cache {
        /// 缓存文件路径。
        path: PathBuf,
        /// 文件系统错误。
        source: std::io::Error,
    },
}

/// 配置来源。`version` 轻量轮询，`fetch` 版本变化时拉全量。
#[async_trait]
pub trait ConfigProvider: Send + Sync {
    /// 当前远端版本号。没有配置时返回 0。
    async fn version(&self) -> Result<u64, ConfigCenterError>;
    /// 拉全量快照。没有配置时返回 `None`。
    async fn fetch(&self) -> Result<Option<ConfigSnapshot>, ConfigCenterError>;
    /// Provider 名字，写进日志和状态接口。
    fn name(&self) -> &'static str;
}

/// 一次热更新的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadOutcome {
    /// 没有新版本，跳过。
    Unchanged,
    /// 已替换为新版本。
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

/// 配置中心句柄：持有当前生效配置、Provider、本地缓存与轮询状态。
pub struct ConfigCenter {
    /// 当前生效配置（原子替换，handler 读到的是整份一致的快照）。
    current: ArcSwap<AppConfig>,
    /// 配置来源。
    provider: Arc<dyn ConfigProvider>,
    /// 本地缓存文件（远端不可达时用它启动）。
    cache_path: Option<PathBuf>,
    /// 已知版本号。
    known_version: std::sync::Mutex<u64>,
    /// 最近一次发布失败的原因（管理页展示）。
    last_error: std::sync::Mutex<Option<String>>,
    /// 基础配置（文件 + 环境变量合并后的值），远端快照在其上叠加。
    base: AppConfig,
    /// 基础配置的 TOML 值，合并远端快照时用。
    base_value: toml::Value,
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
    /// 用基础配置和 Provider 建配置中心。`cache_path` 有值时启动先读本地缓存兜底。
    pub fn new(
        base: AppConfig,
        provider: Arc<dyn ConfigProvider>,
        cache_path: Option<PathBuf>,
    ) -> Result<Self, ConfigCenterError> {
        let base_value = toml::Value::try_from(&base).map_err(|source| {
            ConfigCenterError::Invalid(ConfigError::Invalid(format!(
                "基础配置序列化失败：{source}"
            )))
        })?;
        Ok(Self {
            current: ArcSwap::from_pointee(base.clone()),
            provider,
            cache_path,
            known_version: std::sync::Mutex::new(0),
            last_error: std::sync::Mutex::new(None),
            base,
            base_value,
        })
    }

    /// 当前生效配置。
    pub fn get(&self) -> Arc<AppConfig> {
        self.current.load_full()
    }

    /// 已知版本号。
    pub fn version(&self) -> u64 {
        *self.known_version.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 最近一次发布失败的原因。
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

    /// 启动时拉一次远端配置：有快照就合并替换，没有就用基础配置。
    /// 远端不可达时读本地缓存；缓存也没有就用基础配置。
    pub async fn init(&self) -> Result<(), ConfigCenterError> {
        match self.provider.fetch().await {
            Ok(Some(snapshot)) => {
                self.apply_snapshot(&snapshot)?;
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(e) => {
                tracing::warn!(error = %e, "配置中心不可达，尝试本地缓存");
                if let Some(path) = &self.cache_path {
                    if let Ok(Some(cached)) = read_cache(path) {
                        if let Err(e) = self.apply_snapshot(&cached) {
                            tracing::warn!(error = %e, "本地缓存不可用，使用基础配置");
                        }
                        return Ok(());
                    }
                }
                Ok(())
            }
        }
    }

    /// 轮询一次：版本变了才拉全量并尝试替换。
    pub async fn poll_once(&self) -> Result<ReloadOutcome, ConfigCenterError> {
        let remote = self.provider.version().await?;
        if remote == self.version() {
            return Ok(ReloadOutcome::Unchanged);
        }
        let Some(snapshot) = self.provider.fetch().await? else {
            return Ok(ReloadOutcome::Unchanged);
        };
        self.apply_snapshot(&snapshot)
    }

    /// 后台轮询循环，直到 `shutdown` 完成。
    pub async fn run_polling(
        &self,
        interval: Duration,
        shutdown: impl std::future::Future<Output = ()> + Send + 'static,
    ) {
        let mut tick = tokio::time::interval(interval);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                _ = tick.tick() => {
                    match self.poll_once().await {
                        Ok(ReloadOutcome::Reloaded { version, changed_keys }) => {
                            tracing::info!(version, keys = ?changed_keys, "配置已热更新");
                        }
                        Ok(ReloadOutcome::Rejected { version, reason }) => {
                            tracing::warn!(version, %reason, "配置发布被拒绝，保留旧配置");
                        }
                        Ok(ReloadOutcome::RestartRequired { version, keys }) => {
                            tracing::warn!(version, keys = ?keys, "配置有不可热更新项变化，需重启生效");
                        }
                        Ok(ReloadOutcome::Unchanged) => {}
                        Err(e) => {
                            tracing::warn!(error = %e, "配置中心轮询失败");
                        }
                    }
                }
                _ = &mut shutdown => break,
            }
        }
    }

    /// 把一份快照合并到基础配置上，校验通过才替换。
    fn apply_snapshot(
        &self,
        snapshot: &ConfigSnapshot,
    ) -> Result<ReloadOutcome, ConfigCenterError> {
        let remote_value = snapshot.parse_value()?;
        let mut merged = self.base_value.clone();
        merge_toml(&mut merged, remote_value);
        let next: AppConfig = merged
            .try_into()
            .map_err(|source| ConfigCenterError::Invalid(ConfigError::Parse { source }))?;
        // 环境以基础配置为准，远端快照改不了 env（与文件加载一致）。
        let mut next = next;
        next.app.env = self.base.app.env;
        if let Err(e) = next.validate() {
            let reason = e.to_string();
            *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(reason.clone());
            return Ok(ReloadOutcome::Rejected {
                version: snapshot.version,
                reason,
            });
        }
        let current = self.current.load_full();
        let changed = changed_top_keys(&current, &next);
        let restart: Vec<String> = changed
            .iter()
            .filter(|k| RESTART_KEYS.contains(&k.as_str()))
            .cloned()
            .collect();
        if !restart.is_empty() {
            *self.known_version.lock().unwrap_or_else(|e| e.into_inner()) = snapshot.version;
            return Ok(ReloadOutcome::RestartRequired {
                version: snapshot.version,
                keys: restart,
            });
        }
        if changed.is_empty() {
            *self.known_version.lock().unwrap_or_else(|e| e.into_inner()) = snapshot.version;
            return Ok(ReloadOutcome::Unchanged);
        }
        self.current.store(Arc::new(next));
        *self.known_version.lock().unwrap_or_else(|e| e.into_inner()) = snapshot.version;
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(path) = &self.cache_path {
            if let Err(e) = write_cache(path, snapshot) {
                tracing::warn!(error = %e, "写本地配置缓存失败");
            }
        }
        Ok(ReloadOutcome::Reloaded {
            version: snapshot.version,
            changed_keys: changed,
        })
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

/// 把快照写成本地缓存（TOML 文件）。
pub fn write_cache(path: &Path, snapshot: &ConfigSnapshot) -> Result<(), ConfigCenterError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| ConfigCenterError::Cache {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let text = toml::to_string(snapshot).map_err(|e| ConfigCenterError::Cache {
        path: path.to_path_buf(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()),
    })?;
    std::fs::write(path, text).map_err(|source| ConfigCenterError::Cache {
        path: path.to_path_buf(),
        source,
    })
}

/// 读本地缓存。文件不存在返回 `None`。
pub fn read_cache(path: &Path) -> Result<Option<ConfigSnapshot>, ConfigCenterError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(ConfigCenterError::Cache {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    toml::from_str(&text)
        .map(Some)
        .map_err(|e| ConfigCenterError::Cache {
            path: path.to_path_buf(),
            source: std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()),
        })
}

/// 本地缓存的默认路径（相对于应用根目录）。
pub fn default_cache_path(app_root: &Path) -> PathBuf {
    app_root.join("config").join(".config-cache.toml")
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

/// 构造一份快照（测试和内置 Provider 发布时用）。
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

/// 轮询间隔的默认值。
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(2);

/// 内存里保存的发布记录（内置 Provider 用）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishRecord {
    /// 版本号。
    pub version: u64,
    /// 发布人。
    pub released_by: String,
    /// 发布时间。
    pub released_at: NaiveDateTime,
    /// 内容校验和。
    pub checksum: String,
}

/// 已发布快照的集合（按版本号）。
pub type SnapshotStore = HashMap<u64, ConfigSnapshot>;
