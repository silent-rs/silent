//! 全局工具把 `migrate`、`generate`、`healthcheck` 转发给应用自己的子命令。
//!
//! 用真实的二进制在现场生成的示例应用上验证：从子目录里执行能找到应用根目录；参数原样交过去；
//! `generate` 自动带上 `codegen` feature；应用的退出码原样返回；不在应用里时报错。
//! demo 不提交进仓库，测试开始时用 `silent-boot new` 生成一份到临时目录（相对路径按仓库布局算）。
//! 每次转发都要 `cargo run` 示例应用，第一次会编译，所以这个文件比别的测试慢。

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use silent_boot_cli::forward::{APP_FILE, app_root};

fn tool() -> Command {
    Command::new(env!("CARGO_BIN_EXE_silent-boot"))
}

/// 现场生成一份示例应用，返回应用根目录。
///
/// 生成目录放在仓库的 `silent-boot/examples/` 下（相对路径依赖才能解析），
/// 用进程号区分，避免并行测试互相覆盖；测试结束由调用方删除。
fn generate_example() -> PathBuf {
    // CARGO_MANIFEST_DIR 是 crates/silent-boot-cli，仓库根是它的上两级再上一级。
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let silent_boot_root = manifest_dir.join("../..");
    let repo_root = silent_boot_root.join("..");
    let examples = silent_boot_root.join("examples");
    std::fs::create_dir_all(&examples).expect("examples dir");
    let dir_name = format!("forwarding-check-{}", std::process::id());
    let app = examples.join(&dir_name);
    let _ = std::fs::remove_dir_all(&app);
    let silent_boot = silent_boot_root.join("crates/silent-boot");
    let silent = repo_root.join("silent");
    let output = tool()
        .current_dir(&examples)
        .args([
            "new",
            &dir_name,
            "--path-framework",
            silent_boot.to_str().expect("utf8 path"),
            "--path-silent",
            silent.to_str().expect("utf8 path"),
        ])
        .output()
        .expect("run silent-boot new");
    assert!(
        output.status.success(),
        "generate example app:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    app
}

/// 在示例应用的 `sub` 子目录里执行全局工具。
fn forward_in_example(example: &Path, sub: &str, args: &[&str]) -> Output {
    tool()
        .current_dir(example.join(sub))
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("run silent-boot")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn help_lists_the_forwarded_commands_and_unknown_ones_are_rejected() {
    let output = tool().arg("--help").output().expect("help");
    assert!(output.status.success());
    let help = stdout(&output);
    for word in [
        "new",
        "dev",
        "migrate",
        "generate",
        "healthcheck",
        "start",
        "stop",
        "--bin",
    ] {
        assert!(help.contains(word), "{word} is listed:\n{help}");
    }
    let output = tool().arg("bogus").output().expect("bogus");
    assert_eq!(
        output.status.code(),
        Some(2),
        "clap rejects unknown subcommands"
    );
}

#[test]
fn outside_an_app_the_tool_explains_what_to_do() {
    let dir = tempfile::tempdir().expect("temp dir");
    let output = tool()
        .current_dir(dir.path())
        .args(["migrate", "status"])
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(1));
    let text = stderr(&output);
    assert!(text.contains(APP_FILE), "{text}");
    assert!(text.contains("silent-boot new"), "{text}");
    assert!(app_root(dir.path()).is_none());
}

#[test]
fn migrate_is_forwarded_from_a_nested_directory_with_its_arguments() {
    let example = generate_example();
    let db = tempfile::tempdir().expect("temp dir");
    let url = format!("sqlite://{}/data/app.db", db.path().display());
    let up = forward_in_example(
        &example,
        "src/api",
        &["migrate", "up", "--database-url", &url],
    );
    assert!(up.status.success(), "{}\n{}", stdout(&up), stderr(&up));
    assert!(
        stdout(&up).contains("framework: 2 applied"),
        "{}",
        stdout(&up)
    );
    // 从子目录里执行，提示里写的是找到的应用根目录。
    assert!(stderr(&up).contains("[silent-boot] 在 "), "{}", stderr(&up));
    assert!(stderr(&up).contains("cargo run -- migrate up --database-url"));

    let status = forward_in_example(
        &example,
        "migration/src",
        &["migrate", "status", "--json", "--database-url", &url],
    );
    assert!(status.status.success(), "{}", stderr(&status));
    let json: serde_json::Value = serde_json::from_str(&stdout(&status)).unwrap_or_else(|e| {
        panic!(
            "status --json must be plain JSON on stdout ({e}): {}",
            stdout(&status)
        )
    });
    assert_eq!(json[1]["scope"], "app");
    assert_eq!(json[1]["applied"].as_array().map(Vec::len), Some(1));

    let lint = forward_in_example(&example, ".", &["migrate", "lint"]);
    assert!(lint.status.success(), "{}", stdout(&lint));
    assert!(stdout(&lint).contains("没有问题"), "{}", stdout(&lint));
    let _ = std::fs::remove_dir_all(&example);
}

#[test]
fn generate_is_forwarded_with_the_codegen_feature_and_exit_codes_are_kept() {
    let example = generate_example();
    let db = tempfile::tempdir().expect("temp dir");
    let url = format!("sqlite://{}/data/app.db", db.path().display());
    let up = forward_in_example(&example, ".", &["migrate", "up", "--database-url", &url]);
    assert!(up.status.success(), "{}", stderr(&up));

    // 应用要在带 codegen feature 的情况下编译得过，实体模板和生成器的输出一致。
    let entity = forward_in_example(
        &example,
        ".",
        &["generate", "entity", "--dry-run", "--database-url", &url],
    );
    assert!(
        entity.status.success(),
        "{}\n{}",
        stdout(&entity),
        stderr(&entity)
    );
    assert!(stdout(&entity).contains("3 files"), "{}", stdout(&entity));
    assert!(
        !stdout(&entity).contains("would change"),
        "{}",
        stdout(&entity)
    );
    assert!(stderr(&entity).contains("-- generate entity --dry-run"));

    // 应用的退出码原样返回：没人监听的端口上 healthcheck 以 1 退出。
    let closed = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = closed.local_addr().expect("addr").port();
    drop(closed);
    let probe = forward_in_example(
        &example,
        ".",
        &[
            "healthcheck",
            "--url",
            &format!("http://127.0.0.1:{port}/healthz"),
            "--timeout",
            "1s",
        ],
    );
    assert_eq!(probe.status.code(), Some(1), "{}", stdout(&probe));
    assert!(stderr(&probe).contains("连不上"), "{}", stderr(&probe));
    let _ = std::fs::remove_dir_all(&example);
}
