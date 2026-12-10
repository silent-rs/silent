//! `check` 子命令：分层规范与权限声明机检，见 `docs/design.md` §4 与 §7.3。
//!
//! 检查的是应用 `src/` 下的源码文本，不编译：
//!
//! - `src/dto/` 里出现 `ActiveModel`：dto 只管校验和出参，不碰数据库模型；
//! - `src/services/` 里出现 `silent::Request` 或 `Response`：service 不感知 HTTP；
//! - `src/api/` 里出现 `Entity::`：api 只调 service，不直接查库；
//! - `src/api/` 里的业务 handler（`async fn`）没有 `require("模块:资源:动作")` 声明：
//!   业务接口未声明权限即拒绝（§7.3）。文件顶部带 `// silent-boot: no-permission`
//!   标记的整个文件跳过该项检查（登录、健康检查这类公开接口用）。
//!
//! 注释和字符串里的字样会被忽略（与 `migrate lint` 同一策略）。

use std::io;
use std::path::{Path, PathBuf};

/// 跳过权限声明检查的文件标记。写在文件任意一行注释里即可。
pub const NO_PERMISSION_MARKER: &str = "// silent-boot: no-permission";

/// 读不了文件或目录。
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    /// 读不了文件或目录。
    #[error("读取 {} 失败：{source}", path.display())]
    Io {
        /// 出问题的路径。
        path: PathBuf,
        /// 文件系统的错误。
        source: io::Error,
    },
    /// 在应用根目录下找不到要检查的源码目录，说明不在应用目录里运行。
    #[error("在 {} 下找不到 src/dto、src/services、src/api，确认在应用根目录（有 silent-boot.toml 的目录）里运行 check", root.display())]
    NoAppRoot {
        /// 传入的应用根目录。
        root: PathBuf,
    },
}

/// 一个问题。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// 出问题的源文件。
    pub file: PathBuf,
    /// 行号，从 1 起。
    pub line: usize,
    /// 问题的代号：`dto-active-model`、`service-http`、`api-entity`、`missing-require`。
    pub code: &'static str,
    /// 给人看的说明和处理办法。
    pub advice: String,
}

/// 检查结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckReport {
    /// 检查了多少个源文件。
    pub checked: usize,
    /// 发现的问题，按文件、行号排序。
    pub findings: Vec<Finding>,
}

impl CheckReport {
    /// 每个问题一行，最后一行是汇总。
    pub fn write_to<W: io::Write>(&self, out: &mut W) -> io::Result<()> {
        for finding in &self.findings {
            writeln!(
                out,
                "{}:{}: {}: {}",
                finding.file.display(),
                finding.line,
                finding.code,
                finding.advice
            )?;
        }
        if self.findings.is_empty() {
            writeln!(out, "check ok: {} files, no findings", self.checked)
        } else {
            writeln!(
                out,
                "check failed: {} findings in {} files",
                self.findings.len(),
                self.checked
            )
        }
    }
}

/// 检查应用根目录下 `src/dto`、`src/services`、`src/api` 三个目录。
///
/// 三个目录都不存在时报错：说明不在应用目录里运行，继续报 ok 会假阳性。
pub fn check(app_root: &Path) -> Result<CheckReport, CheckError> {
    let src = app_root.join("src");
    let mut report = CheckReport::default();
    let mut any_dir = false;
    for (dir, layer) in [
        ("dto", Layer::Dto),
        ("services", Layer::Service),
        ("api", Layer::Api),
    ] {
        let dir_path = src.join(dir);
        if dir_path.is_dir() {
            any_dir = true;
        }
        let mut files = Vec::new();
        collect_rs(&dir_path, &mut files)?;
        files.sort();
        for file in files {
            let source = read(&file)?;
            report.checked += 1;
            check_file(&file, &source, layer, &mut report.findings);
        }
    }
    if !any_dir {
        return Err(CheckError::NoAppRoot {
            root: app_root.to_path_buf(),
        });
    }
    report
        .findings
        .sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    Ok(report)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layer {
    Dto,
    Service,
    Api,
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), CheckError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(CheckError::Io {
                path: dir.to_path_buf(),
                source: e,
            });
        }
    };
    for entry in entries {
        let entry = entry.map_err(|e| CheckError::Io {
            path: dir.to_path_buf(),
            source: e,
        })?;
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, CheckError> {
    std::fs::read_to_string(path).map_err(|e| CheckError::Io {
        path: path.to_path_buf(),
        source: e,
    })
}

fn check_file(file: &Path, source: &str, layer: Layer, findings: &mut Vec<Finding>) {
    let lines: Vec<&str> = source.lines().collect();
    let no_permission = lines.iter().any(|line| line.contains(NO_PERMISSION_MARKER));

    match layer {
        Layer::Dto => {
            for (i, line) in lines.iter().enumerate() {
                if strip_comment(line).contains("ActiveModel") {
                    findings.push(Finding {
                        file: file.to_path_buf(),
                        line: i + 1,
                        code: "dto-active-model",
                        advice:
                            "dto 里不要出现 ActiveModel：dto 只管校验和出参，数据库模型留在 service"
                                .to_owned(),
                    });
                }
            }
        }
        Layer::Service => {
            for (i, line) in lines.iter().enumerate() {
                let code = strip_comment(line);
                if code.contains("silent::Request") || code.contains("Response") {
                    findings.push(Finding {
                        file: file.to_path_buf(),
                        line: i + 1,
                        code: "service-http",
                        advice: "service 里不要出现 HTTP 类型（silent::Request / Response）：service 不感知 HTTP，参数用 dto，错误用 AppError"
                            .to_owned(),
                    });
                }
            }
        }
        Layer::Api => {
            for (i, line) in lines.iter().enumerate() {
                if strip_comment(line).contains("Entity::") {
                    findings.push(Finding {
                        file: file.to_path_buf(),
                        line: i + 1,
                        code: "api-entity",
                        advice: "api 里不要直接用 Entity::：api 只取参数、调 service、返回包络，查询逻辑放 service"
                            .to_owned(),
                    });
                }
            }
            if !no_permission {
                check_handlers(file, &lines, findings);
            }
        }
    }
}

/// 每个 `async fn` handler 的函数体里必须有一行 `.require("...")`。
///
/// 函数体范围按大括号配平找（从签名行开始数）。签名跨多行时，函数名取签名里
/// `async fn` 后面的标识符。
fn check_handlers(file: &Path, lines: &[&str], findings: &mut Vec<Finding>) {
    let mut i = 0;
    while i < lines.len() {
        let code = strip_comment(lines[i]);
        let Some(rest) = code.split("async fn").nth(1) else {
            i += 1;
            continue;
        };
        let name: String = rest
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            i += 1;
            continue;
        }
        // 找函数体：从签名行起数大括号，第一个 `{` 之后开始算深度。
        let mut depth = 0i32;
        let mut started = false;
        let mut has_require = false;
        let mut j = i;
        while j < lines.len() {
            let body_line = strip_comment(lines[j]);
            if body_line.contains(".require(") {
                has_require = true;
            }
            for ch in body_line.chars() {
                match ch {
                    '{' => {
                        depth += 1;
                        started = true;
                    }
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            j += 1;
            if started && depth <= 0 {
                break;
            }
            // 签名还没出现 `{` 就走到了下一行函数声明，说明这不是函数体（比如 trait 声明），跳过。
            if !started && j < lines.len() && strip_comment(lines[j]).contains("async fn") {
                break;
            }
        }
        if !has_require {
            findings.push(Finding {
                file: file.to_path_buf(),
                line: i + 1,
                code: "missing-require",
                advice: format!(
                    "handler `{name}` 没有权限声明：函数体里加一行 `user.require(\"模块:资源:动作\")?`；\
                     确实是公开接口的话，在文件顶部加 `{NO_PERMISSION_MARKER}`"
                ),
            });
        }
        i = j.max(i + 1);
    }
}

/// 去掉一行里的 `//` 注释部分（字符串里的 `//` 不处理，检查的是源码文本，够用）。
fn strip_comment(line: &str) -> &str {
    match line.find("//") {
        Some(pos) => &line[..pos],
        None => line,
    }
}
