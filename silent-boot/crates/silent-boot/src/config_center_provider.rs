//! 配置中心 Provider 实现：内置数据库、本地文件、HTTP 拉取。
//!
//! - [`BuiltinProvider`]：快照存 `sys_config_snapshot` 表，带版本号与发布记录，
//!   零外部依赖，首选；
//! - [`FileProvider`]：监听本地配置文件，改文件即热更新（开发用）；
//! - [`HttpProvider`]：从 HTTP 接口拉快照，对接任意配置服务
//!   （如 Nacos 的 HTTP API、自建配置服务），轮询版本号。

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, Set,
};

use crate::auth::entity::sys_config_snapshot;
use crate::config_center::{ConfigCenterError, ConfigFormat, ConfigProvider, ConfigSnapshot};

/// 内置 Provider：快照存数据库。
///
/// 表结构见框架迁移 `m20261210_000001_create_config_snapshot`：
/// 一行一个版本，`version` 单调递增，`content` 是整份配置快照的 TOML 原文。
pub struct BuiltinProvider {
    db: DatabaseConnection,
    namespace: String,
    env: String,
}

impl BuiltinProvider {
    /// 用默认连接和命名空间建 Provider。
    pub fn new(db: DatabaseConnection, namespace: String, env: String) -> Self {
        Self { db, namespace, env }
    }

    /// 发布一份新快照：版本号 = 当前最大版本 + 1，写一行并返回。
    pub async fn publish(
        &self,
        content: &str,
        released_by: &str,
    ) -> Result<ConfigSnapshot, ConfigCenterError> {
        let current = self.latest_version().await?;
        let version = current + 1;
        let now = chrono::Local::now().naive_local();
        let snapshot = ConfigSnapshot {
            namespace: self.namespace.clone(),
            env: self.env.clone(),
            version,
            format: ConfigFormat::Toml,
            content: content.to_owned(),
            checksum: ConfigSnapshot::checksum_of(content),
            released_at: now,
        };
        sys_config_snapshot::ActiveModel {
            id: Set(scru128::new_string()),
            namespace: Set(self.namespace.clone()),
            env: Set(self.env.clone()),
            version: Set(version as i64),
            format: Set("toml".to_owned()),
            content: Set(content.to_owned()),
            checksum: Set(snapshot.checksum.clone()),
            released_by: Set(Some(released_by.to_owned())),
            released_at: Set(now),
        }
        .insert(&self.db)
        .await
        .map_err(|e| ConfigCenterError::Fetch(e.to_string()))?;
        Ok(snapshot)
    }

    /// 当前最大版本号。没有快照时是 0。
    pub async fn latest_version(&self) -> Result<u64, ConfigCenterError> {
        let row = sys_config_snapshot::Entity::find()
            .filter(sys_config_snapshot::Column::Namespace.eq(self.namespace.clone()))
            .filter(sys_config_snapshot::Column::Env.eq(self.env.clone()))
            .order_by_desc(sys_config_snapshot::Column::Version)
            .one(&self.db)
            .await
            .map_err(|e| ConfigCenterError::Fetch(e.to_string()))?;
        Ok(row.map(|r| r.version.max(0) as u64).unwrap_or(0))
    }

    /// 按版本号取快照（回滚用）。
    pub async fn get_by_version(
        &self,
        version: u64,
    ) -> Result<Option<ConfigSnapshot>, ConfigCenterError> {
        let row = sys_config_snapshot::Entity::find()
            .filter(sys_config_snapshot::Column::Namespace.eq(self.namespace.clone()))
            .filter(sys_config_snapshot::Column::Env.eq(self.env.clone()))
            .filter(sys_config_snapshot::Column::Version.eq(version as i64))
            .one(&self.db)
            .await
            .map_err(|e| ConfigCenterError::Fetch(e.to_string()))?;
        Ok(row.map(|r| snapshot_from_row(&r)))
    }

    /// 发布记录列表（按版本倒序）。
    pub async fn list_versions(
        &self,
    ) -> Result<Vec<sys_config_snapshot::Model>, ConfigCenterError> {
        sys_config_snapshot::Entity::find()
            .filter(sys_config_snapshot::Column::Namespace.eq(self.namespace.clone()))
            .filter(sys_config_snapshot::Column::Env.eq(self.env.clone()))
            .order_by_desc(sys_config_snapshot::Column::Version)
            .all(&self.db)
            .await
            .map_err(|e| ConfigCenterError::Fetch(e.to_string()))
    }
}

fn snapshot_from_row(row: &sys_config_snapshot::Model) -> ConfigSnapshot {
    ConfigSnapshot {
        namespace: row.namespace.clone(),
        env: row.env.clone(),
        version: row.version.max(0) as u64,
        format: if row.format == "json" {
            ConfigFormat::Json
        } else {
            ConfigFormat::Toml
        },
        content: row.content.clone(),
        checksum: row.checksum.clone(),
        released_at: row.released_at,
    }
}

#[async_trait]
impl ConfigProvider for BuiltinProvider {
    async fn version(&self) -> Result<u64, ConfigCenterError> {
        self.latest_version().await
    }
    async fn fetch(&self) -> Result<Option<ConfigSnapshot>, ConfigCenterError> {
        let version = self.latest_version().await?;
        if version == 0 {
            return Ok(None);
        }
        self.get_by_version(version).await
    }
    fn name(&self) -> &'static str {
        "builtin"
    }
}

/// 本地文件 Provider：监听一个 TOML 文件，改文件即热更新（开发用）。
///
/// 版本号用文件修改时间（秒级）+ 内容校验和派生：内容变了版本就变。
pub struct FileProvider {
    path: PathBuf,
    namespace: String,
    env: String,
    /// 上次读到的内容校验和，避免重复解析。
    last_checksum: Mutex<String>,
}

impl FileProvider {
    /// 用文件路径和命名空间建 Provider。
    pub fn new(path: PathBuf, namespace: String, env: String) -> Self {
        Self {
            path,
            namespace,
            env,
            last_checksum: Mutex::new(String::new()),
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
        let mut last = self.last_checksum.lock().unwrap_or_else(|e| e.into_inner());
        if *last == checksum {
            return Ok(None);
        }
        *last = checksum.clone();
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
        // 文件 Provider 没有独立版本号：用修改时间当版本，内容变了就变。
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

/// 发布记录（管理页用）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct PublishInfo {
    /// 版本号。
    pub version: u64,
    /// 发布人。
    pub released_by: Option<String>,
    /// 发布时间。
    pub released_at: NaiveDateTime,
    /// 内容校验和。
    pub checksum: String,
}

impl From<&sys_config_snapshot::Model> for PublishInfo {
    fn from(row: &sys_config_snapshot::Model) -> Self {
        Self {
            version: row.version.max(0) as u64,
            released_by: row.released_by.clone(),
            released_at: row.released_at,
            checksum: row.checksum.clone(),
        }
    }
}
