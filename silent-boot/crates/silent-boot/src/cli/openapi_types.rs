//! `generate openapi-types`：把运行中服务的 OpenAPI 文档导出成前端 TS 类型。
//!
//! 流程：从 `http://<listen><openapi.path>/openapi.json` 拉文档 → 写到
//! `web/openapi.json` → 调用前端的 `openapi-typescript` 生成 `web/src/api/schema.d.ts`。
//! 服务没起时报错并提示先启动。`--dry-run` 只打印将要拉的地址，不写文件、不调前端工具。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `generate openapi-types` 的可选参数。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenapiTypesOptions {
    /// 服务地址（例如 `http://127.0.0.1:8080`）。不写时取配置里的 `server.listen`。
    pub url: Option<String>,
    /// openapi.json 写到哪个文件（相对于应用根目录）。默认 `web/openapi.json`。
    pub output: Option<PathBuf>,
    /// TS 类型写到哪个文件（相对于应用根目录）。默认 `web/src/api/schema.d.ts`。
    pub types_output: Option<PathBuf>,
    /// 只打印将要拉的地址，不写文件、不调前端工具。
    pub dry_run: bool,
}

/// 一次生成的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedTypes {
    /// 拉取的 openapi.json 地址。
    pub source_url: String,
    /// 写出的 openapi.json 文件（相对路径）。
    pub json_file: PathBuf,
    /// 写出的 TS 类型文件（相对路径）。
    pub types_file: PathBuf,
}

/// 生成 TS 类型时的错误。
#[derive(Debug, thiserror::Error)]
pub enum OpenapiTypesError {
    /// 连不上服务（没启动或地址不对）。
    #[error("连不上 {url}：{source}。先启动服务（cargo run 或 start --daemon）再生成类型")]
    Unreachable {
        /// 尝试连接的地址。
        url: String,
        /// 连接错误。
        source: reqwest::Error,
    },
    /// 服务返回了非 200。
    #[error("拉取 {url} 返回 {status}，确认服务已启动且 [openapi] 已启用")]
    BadStatus {
        /// 请求的地址。
        url: String,
        /// HTTP 状态码。
        status: u16,
    },
    /// 响应不是合法的 OpenAPI JSON。
    #[error("拉到的内容不是合法的 OpenAPI JSON：{0}")]
    BadJson(String),
    /// 调用前端工具失败（没装 openapi-typescript 时提示装法）。
    #[error("调用 openapi-typescript 失败：{0}。先在 web/ 下执行 yarn add -D openapi-typescript")]
    ToolFailed(String),
    /// 读写文件失败。
    #[error("读写 {path} 失败：{source}")]
    Io {
        /// 出问题的路径。
        path: PathBuf,
        /// 文件系统的错误。
        source: io::Error,
    },
}

/// 拉 openapi.json 并生成 TS 类型。
pub async fn generate_openapi_types(
    app_root: &Path,
    options: &OpenapiTypesOptions,
) -> Result<GeneratedTypes, OpenapiTypesError> {
    let config = crate::config::AppConfig::load_from(app_root, std::env::vars())
        .map_err(|e| OpenapiTypesError::ToolFailed(e.to_string()))?;
    let base = options
        .url
        .clone()
        .unwrap_or_else(|| format!("http://{}", config.server.listen));
    let source_url = format!(
        "{}{}/openapi.json",
        base.trim_end_matches('/'),
        config.openapi.path
    );
    let json_file = options
        .output
        .clone()
        .unwrap_or_else(|| PathBuf::from("web/openapi.json"));
    let types_file = options
        .types_output
        .clone()
        .unwrap_or_else(|| PathBuf::from("web/src/api/schema.d.ts"));

    if options.dry_run {
        return Ok(GeneratedTypes {
            source_url,
            json_file,
            types_file,
        });
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| OpenapiTypesError::ToolFailed(e.to_string()))?;
    let resp =
        client
            .get(&source_url)
            .send()
            .await
            .map_err(|source| OpenapiTypesError::Unreachable {
                url: source_url.clone(),
                source,
            })?;
    let status = resp.status().as_u16();
    if status != 200 {
        return Err(OpenapiTypesError::BadStatus {
            url: source_url,
            status,
        });
    }
    let text = resp
        .text()
        .await
        .map_err(|e| OpenapiTypesError::ToolFailed(e.to_string()))?;
    // 必须是合法 JSON 且带 openapi 字段，才写文件。
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| OpenapiTypesError::BadJson(e.to_string()))?;
    if value.get("openapi").is_none() {
        return Err(OpenapiTypesError::BadJson(
            "响应里没有 openapi 字段".to_owned(),
        ));
    }

    let json_path = app_root.join(&json_file);
    if let Some(parent) = json_path.parent() {
        fs::create_dir_all(parent).map_err(|source| OpenapiTypesError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(&json_path, &text).map_err(|source| OpenapiTypesError::Io {
        path: json_path.clone(),
        source,
    })?;

    // 调用前端的 openapi-typescript 生成 TS 类型。
    let types_path = app_root.join(&types_file);
    if let Some(parent) = types_path.parent() {
        fs::create_dir_all(parent).map_err(|source| OpenapiTypesError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let web_dir = app_root.join("web");
    let status = Command::new("yarn")
        .args([
            "openapi-typescript",
            json_path.to_str().unwrap_or("web/openapi.json"),
            "-o",
            types_path.to_str().unwrap_or("web/src/api/schema.d.ts"),
        ])
        .current_dir(&web_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| OpenapiTypesError::ToolFailed(e.to_string()))?;
    if !status.success() {
        return Err(OpenapiTypesError::ToolFailed(format!(
            "openapi-typescript 退出码 {}",
            status.code().unwrap_or(-1)
        )));
    }

    Ok(GeneratedTypes {
        source_url,
        json_file,
        types_file,
    })
}
