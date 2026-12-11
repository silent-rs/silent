//! `start` / `stop` 子命令：守护进程模式启停应用。
//!
//! - `start --daemon`：把自己再拉起一份（去掉 `start` 参数）后台运行，
//!   stdout/stderr 重定向到 `logs/app.log`，pid 写到 `run/app.pid`，然后退出；
//! - `stop`：读 pid 文件，发 SIGTERM 优雅关停（应用收到信号后在
//!   `server.graceful_shutdown` 内排空在途请求），超时未退出再发 SIGKILL。
//!
//! pid 文件和日志都在应用根目录下（`run/`、`logs/`），和 `data/`、`config/` 一样是本地运行产物，不进仓库。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// pid 文件的相对路径（相对于应用根目录）。
pub const PID_FILE: &str = "run/app.pid";
/// 守护进程日志的相对路径。
pub const LOG_FILE: &str = "logs/app.log";
/// `stop` 发 SIGTERM 后等待退出的时间，超时再强杀。
pub const STOP_GRACE: Duration = Duration::from_secs(30);

/// 守护进程启停失败的原因。
#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    /// 读写 pid 文件或日志失败。
    #[error("读写 {} 失败：{source}", path.display())]
    Io {
        /// 出问题的路径。
        path: PathBuf,
        /// 文件系统的错误。
        source: io::Error,
    },
    /// 已经在运行（pid 文件存在且进程还活着）。
    #[error("应用已经在运行（pid {pid}，见 {}）", pid_path.display())]
    AlreadyRunning {
        /// 已运行进程的 pid。
        pid: u32,
        /// pid 文件路径。
        pid_path: PathBuf,
    },
    /// 没有在运行（没有 pid 文件，或 pid 文件里的进程已经不在了）。
    #[error("应用没有在运行（{} 不存在或进程已退出）", pid_path.display())]
    NotRunning {
        /// pid 文件路径。
        pid_path: PathBuf,
    },
    /// pid 文件内容不是数字。
    #[error("{} 里的内容不是 pid：{content:?}", pid_path.display())]
    BadPidFile {
        /// pid 文件路径。
        pid_path: PathBuf,
        /// 文件里的原始内容。
        content: String,
    },
    /// 拉起守护进程失败。
    #[error("拉起守护进程失败：{0}")]
    Spawn(String),
    /// 等待进程退出超时后强杀仍失败。
    #[error("停止 pid {pid} 失败：{message}")]
    StopFailed {
        /// 目标进程 pid。
        pid: u32,
        /// 失败原因。
        message: String,
    },
}

/// pid 文件的完整路径。
pub fn pid_path(app_root: &Path) -> PathBuf {
    app_root.join(PID_FILE)
}

/// 日志文件的完整路径。
pub fn log_path(app_root: &Path) -> PathBuf {
    app_root.join(LOG_FILE)
}

/// 读 pid 文件。文件不存在返回 `None`。
pub fn read_pid(app_root: &Path) -> Result<Option<u32>, DaemonError> {
    let path = pid_path(app_root);
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(DaemonError::Io { path, source });
        }
    };
    let trimmed = content.trim();
    trimmed
        .parse::<u32>()
        .map(Some)
        .map_err(|_| DaemonError::BadPidFile {
            pid_path: path,
            content: trimmed.to_owned(),
        })
}

/// 进程是否还活着。Unix 上用 `kill(pid, 0)`：信号 0 只探活，不发信号。
#[cfg(unix)]
pub fn is_alive(pid: u32) -> bool {
    // SAFETY: kill(2) 的信号 0 只做存在性检查，不改变目标进程状态。
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

#[cfg(not(unix))]
pub fn is_alive(_pid: u32) -> bool {
    false
}

/// 把 pid 写进 pid 文件（先建 `run/` 目录）。
pub fn write_pid(app_root: &Path, pid: u32) -> Result<(), DaemonError> {
    let path = pid_path(app_root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| DaemonError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(&path, format!("{pid}\n")).map_err(|source| DaemonError::Io { path, source })
}

/// 删 pid 文件。文件不存在不算错。
pub fn remove_pid(app_root: &Path) -> Result<(), DaemonError> {
    let path = pid_path(app_root);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(DaemonError::Io { path, source }),
    }
}

/// `start --daemon`：检查没在运行后，把自己再拉起一份后台运行。
///
/// `exe` 是当前可执行文件路径，`args` 是要传给子进程的参数（已经去掉 `start`）。
/// 返回子进程 pid。日志追加到 `logs/app.log`。
pub fn start_daemon(
    app_root: &Path,
    exe: &Path,
    args: &[std::ffi::OsString],
) -> Result<u32, DaemonError> {
    if let Some(pid) = read_pid(app_root)? {
        if is_alive(pid) {
            return Err(DaemonError::AlreadyRunning {
                pid,
                pid_path: pid_path(app_root),
            });
        }
        // pid 文件还在但进程已经不在了：旧文件，清掉再启动。
        remove_pid(app_root)?;
    }
    let log = log_path(app_root);
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent).map_err(|source| DaemonError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let log_file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map_err(|source| DaemonError::Io {
            path: log.clone(),
            source,
        })?;
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .current_dir(app_root)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file.try_clone().map_err(|source| {
            DaemonError::Io {
                path: log.clone(),
                source,
            }
        })?))
        .stderr(Stdio::from(log_file));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // 新会话：关掉终端后子进程不跟着死。
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let child = cmd.spawn().map_err(|e| DaemonError::Spawn(e.to_string()))?;
    let pid = child.id();
    write_pid(app_root, pid)?;
    Ok(pid)
}

/// `stop`：读 pid 发 SIGTERM，等 `grace` 还没退出再 SIGKILL，最后删 pid 文件。
///
/// 返回被停掉的 pid。
pub fn stop_daemon(app_root: &Path, grace: Duration) -> Result<u32, DaemonError> {
    let path = pid_path(app_root);
    let Some(pid) = read_pid(app_root)? else {
        return Err(DaemonError::NotRunning { pid_path: path });
    };
    if !is_alive(pid) {
        remove_pid(app_root)?;
        return Err(DaemonError::NotRunning { pid_path: path });
    }
    send_term(pid)?;
    let deadline = std::time::Instant::now() + grace;
    while std::time::Instant::now() < deadline {
        if !is_alive(pid) {
            remove_pid(app_root)?;
            return Ok(pid);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    send_kill(pid)?;
    // 强杀后等一小会儿确认退出，再删 pid 文件。
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if !is_alive(pid) {
            remove_pid(app_root)?;
            return Ok(pid);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(DaemonError::StopFailed {
        pid,
        message: "SIGKILL 后进程仍未退出".to_owned(),
    })
}

/// 发 SIGTERM（Unix）。非 Unix 平台没有信号语义，直接强杀。
#[cfg(unix)]
fn send_term(pid: u32) -> Result<(), DaemonError> {
    // SAFETY: kill(2) 只发信号，不读写目标进程内存。
    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    if rc == 0 {
        Ok(())
    } else {
        Err(DaemonError::StopFailed {
            pid,
            message: format!("SIGTERM 发送失败：{}", io::Error::last_os_error()),
        })
    }
}

#[cfg(not(unix))]
fn send_term(pid: u32) -> Result<(), DaemonError> {
    send_kill(pid)
}

/// 发 SIGKILL（Unix）。非 Unix 平台用 `taskkill`。
#[cfg(unix)]
fn send_kill(pid: u32) -> Result<(), DaemonError> {
    // SAFETY: kill(2) 只发信号，不读写目标进程内存。
    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
    if rc == 0 {
        Ok(())
    } else {
        Err(DaemonError::StopFailed {
            pid,
            message: format!("SIGKILL 发送失败：{}", io::Error::last_os_error()),
        })
    }
}

#[cfg(not(unix))]
fn send_kill(pid: u32) -> Result<(), DaemonError> {
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| DaemonError::StopFailed {
            pid,
            message: e.to_string(),
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(DaemonError::StopFailed {
            pid,
            message: "taskkill 失败".to_owned(),
        })
    }
}
/// `reload`：读 pid 发 SIGHUP，触发进程内重读配置。返回被通知的 pid。
pub fn reload_daemon(app_root: &Path) -> Result<u32, DaemonError> {
    let path = pid_path(app_root);
    let Some(pid) = read_pid(app_root)? else {
        return Err(DaemonError::NotRunning { pid_path: path });
    };
    if !is_alive(pid) {
        remove_pid(app_root)?;
        return Err(DaemonError::NotRunning { pid_path: path });
    }
    send_hup(pid)?;
    Ok(pid)
}

/// 发 SIGHUP（Unix）。非 Unix 平台没有 SIGHUP 语义，返回错误提示用 stop/start。
#[cfg(unix)]
fn send_hup(pid: u32) -> Result<(), DaemonError> {
    // SAFETY: kill(2) 只发信号，不读写目标进程内存。
    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGHUP) };
    if rc == 0 {
        Ok(())
    } else {
        Err(DaemonError::StopFailed {
            pid,
            message: format!("SIGHUP 发送失败：{}", io::Error::last_os_error()),
        })
    }
}

#[cfg(not(unix))]
fn send_hup(pid: u32) -> Result<(), DaemonError> {
    Err(DaemonError::StopFailed {
        pid,
        message: "当前平台不支持 SIGHUP，请用 stop + start 重启".to_owned(),
    })
}
