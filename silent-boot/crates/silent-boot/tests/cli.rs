//! M0 验证 V17：命令行子命令的入口。
//!
//! - 第一个参数不是框架的子命令时，`parse_from` 返回 `None`，应用照常启动服务。
//! - 帮助信息和用法错误如实上报，不会被当成"不是子命令"。
//!
//! 子命令的执行和真实二进制的启动在 `tests/cli_dispatch.rs` 里验证。
//!
//! 命令行在 `cli` feature 里，其中 `generate` 还需要 `codegen` feature。
#![cfg(feature = "cli")]

mod common;

use std::fs;

use chrono::NaiveDateTime;
use clap::error::ErrorKind;
#[cfg(feature = "codegen")]
use silent_boot::cli::Generate;
use silent_boot::cli::{Command as CliCommand, Migrate, parse_from};

#[test]
fn v17_unknown_first_argument_means_start_the_server() {
    assert!(parse_from(["app"]).unwrap().is_none());
    assert!(
        parse_from(["app", "serve", "--port", "8080"])
            .unwrap()
            .is_none()
    );
}

#[test]
fn v17_known_subcommands_are_parsed() {
    let cli = parse_from(["app", "migrate", "up", "--steps", "1", "--dry-run"])
        .unwrap()
        .expect("cli");
    assert!(matches!(
        cli.command,
        CliCommand::Migrate {
            action: Migrate::Up {
                steps: Some(1),
                dry_run: true,
                ..
            }
        }
    ));
}

#[test]
#[cfg(feature = "codegen")]
fn v17_generate_subcommand_is_parsed_with_the_codegen_feature() {
    let cli = parse_from([
        "app",
        "generate",
        "entity",
        "--tables",
        "a,b",
        "--ignore-tables",
        "c",
        "--dry-run",
    ])
    .unwrap()
    .expect("cli");
    assert!(matches!(
        cli.command,
        CliCommand::Generate {
            action: Generate::Entity {
                ref tables,
                ref ignore_tables,
                dry_run: true,
                ..
            }
        } if tables == &["a".to_owned(), "b".to_owned()]
            && ignore_tables == &["c".to_owned()]
    ));
}

#[test]
fn v17_help_and_usage_errors_are_reported() {
    // 缺少子命令时 clap 给出的是"显示帮助"，parse() 会把它打印到标准错误并以 2 退出。
    let err = parse_from(["app", "migrate"]).unwrap_err();
    assert_eq!(
        err.kind(),
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    let err = parse_from(["app", "migrate", "up", "--nope"]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::UnknownArgument);
    let err = parse_from(["app", "--help"]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::DisplayHelp);
    let err = parse_from(["app", "--version"]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::DisplayVersion);
}

/// 脚手架生成的迁移器 `src/lib.rs`：两个受管区块由 `migrate generate` 维护，其余部分归应用。
const MIGRATOR_TEMPLATE: &str = "\
//! 应用的迁移器。
use silent_boot::db::migrate::*;

#[derive(Debug, Default, Clone, Copy)]
pub struct Migrator;

impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            // <silent-boot:gen:list>
            // </silent-boot:gen:list>
        ]
    }
}

// <silent-boot:gen:mods>
// </silent-boot:gen:mods>
";

#[test]
fn v5_migrate_generate_writes_the_file_and_registers_it() {
    use silent_boot::cli::migrate::{self, GenerateError};

    let crate_dir = tempfile::tempdir().expect("temp dir");
    let src = crate_dir.path().join("src");
    fs::create_dir_all(&src).expect("src dir");
    fs::write(src.join("lib.rs"), MIGRATOR_TEMPLATE).expect("lib.rs");
    let at =
        NaiveDateTime::parse_from_str("2026-11-26 09:30:00", "%Y-%m-%d %H:%M:%S").expect("time");

    let first = migrate::generate("create article", at, crate_dir.path()).expect("generate");
    assert_eq!(first.module, "m20261126_093000_create_article");
    // 骨架与参与编译的那份逐字相同，只差说明文字。
    let body = fs::read_to_string(&first.file).expect("migration file");
    let compiled = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/common/skeleton/m20261125_120000_skeleton.rs"
    ))
    .expect("skeleton fixture");
    assert_eq!(body.replace("/// create article", "/// skeleton"), compiled);

    // 时间更早的迁移排在前面，先执行。
    let second = migrate::generate(
        "add extra column",
        at - chrono::Duration::seconds(30),
        crate_dir.path(),
    )
    .expect("generate");
    assert_eq!(second.module, "m20261126_092930_add_extra_column");
    let lib = fs::read_to_string(src.join("lib.rs")).expect("lib.rs");
    let position = |needle: &str| {
        lib.find(needle)
            .unwrap_or_else(|| panic!("{needle} is not registered"))
    };
    assert!(
        position("pub mod m20261126_092930_add_extra_column;")
            < position("pub mod m20261126_093000_create_article;")
    );
    assert!(
        position("Box::new(m20261126_092930_add_extra_column::Migration),")
            < position("Box::new(m20261126_093000_create_article::Migration),")
    );
    // 区块之外的内容原样保留。
    assert!(lib.starts_with("//! 应用的迁移器。"));
    assert!(lib.contains("pub struct Migrator;"));
    assert!(lib.ends_with("// </silent-boot:gen:mods>\n"));

    // 名称不合法；同一秒已有同名文件。
    assert!(matches!(
        migrate::generate("bad-name", at, crate_dir.path()),
        Err(GenerateError::InvalidName(_))
    ));
    assert!(matches!(
        migrate::generate("create article", at, crate_dir.path()),
        Err(GenerateError::AlreadyExists(_))
    ));

    // 迁移器里没有受管区块：报错，而且不留下任何迁移文件。
    let bare = tempfile::tempdir().expect("temp dir");
    fs::create_dir_all(bare.path().join("src")).expect("src dir");
    fs::write(bare.path().join("src/lib.rs"), "pub struct Migrator;\n").expect("lib.rs");
    assert!(matches!(
        migrate::generate("x", at, bare.path()),
        Err(GenerateError::MissingMarkers(_))
    ));
    assert_eq!(
        fs::read_dir(bare.path().join("src"))
            .expect("read_dir")
            .count(),
        1,
        "only lib.rs should exist"
    );
}

#[test]
fn v5_migrate_generate_table_writes_a_create_table_migration() {
    use silent_boot::cli::migrate::{self, GenerateError};

    let crate_dir = tempfile::tempdir().expect("temp dir");
    let src = crate_dir.path().join("src");
    fs::create_dir_all(&src).expect("src dir");
    fs::write(src.join("lib.rs"), MIGRATOR_TEMPLATE).expect("lib.rs");
    let at =
        NaiveDateTime::parse_from_str("2026-11-26 09:30:00", "%Y-%m-%d %H:%M:%S").expect("time");

    let created = migrate::generate_table("article", at, crate_dir.path()).expect("generate");
    assert_eq!(created.module, "m20261126_093000_create_article");
    let body = fs::read_to_string(&created.file).expect("migration file");
    // 建表骨架：主键 + 审计列 + down 删表，业务列留 TODO。
    assert!(body.contains(".table(Article::Table)"), "{body}");
    assert!(body.contains("ColumnDef::new(Article::Id)"), "{body}");
    assert!(
        body.contains("ColumnDef::new(Article::CreatedBy)"),
        "{body}"
    );
    assert!(
        body.contains("ColumnDef::new(Article::DeletedAt)"),
        "{body}"
    );
    assert!(body.contains("async fn down"), "{body}");
    assert!(body.contains("TODO"), "{body}");
    // 登记进受管区块。
    let lib = fs::read_to_string(src.join("lib.rs")).expect("lib.rs");
    assert!(lib.contains("pub mod m20261126_093000_create_article;"));
    assert!(lib.contains("Box::new(m20261126_093000_create_article::Migration),"));

    // 表名不合法：大写、连字符、数字开头、空。
    for bad in ["Article", "my-table", "1article", ""] {
        assert!(
            matches!(
                migrate::generate_table(bad, at, crate_dir.path()),
                Err(GenerateError::InvalidName(_))
            ),
            "{bad:?} should be rejected"
        );
    }
    // 同一秒重复生成：报错。
    assert!(matches!(
        migrate::generate_table("article", at, crate_dir.path()),
        Err(GenerateError::AlreadyExists(_))
    ));
}

#[test]
fn check_reports_layer_violations_and_missing_require() {
    use silent_boot::cli::check::check;

    let root = tempfile::tempdir().expect("temp dir");
    let write = |rel: &str, body: &str| {
        let path = root.path().join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(&path, body).expect("write");
    };
    // dto 里出现 ActiveModel。
    write(
        "src/dto/article.rs",
        "pub struct ArticleDto;\n// ActiveModel 只在注释里，不算\n",
    );
    write(
        "src/dto/bad.rs",
        "use sea_orm::ActiveModelTrait;\npub struct Bad;\n",
    );
    // service 里出现 HTTP 类型。
    write(
        "src/services/article.rs",
        "pub fn f(req: silent::Request) {}\n",
    );
    // api 里直接用 Entity::，且 handler 没有 require。
    write(
        "src/api/article.rs",
        "async fn page() { let _ = article::Entity::find(); }\n         async fn create(user: CurrentUser) { user.require(\"article:create\")?; }\n",
    );
    // 带 no-permission 标记的文件跳过 require 检查。
    write(
        "src/api/public.rs",
        "// silent-boot: no-permission\nasync fn login() {}\n",
    );

    let report = check(root.path()).expect("check");
    let codes: Vec<(&str, usize)> = report.findings.iter().map(|f| (f.code, f.line)).collect();
    assert_eq!(
        codes,
        vec![
            ("api-entity", 1),
            ("missing-require", 1),
            ("dto-active-model", 1),
            ("service-http", 1),
        ],
        "{:?}",
        report.findings
    );
    assert_eq!(report.checked, 5);
}

#[test]
fn check_passes_on_clean_tree() {
    use silent_boot::cli::check::check;

    let root = tempfile::tempdir().expect("temp dir");
    let write = |rel: &str, body: &str| {
        let path = root.path().join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(&path, body).expect("write");
    };
    write("src/dto/article.rs", "pub struct ArticleDto;\n");
    write("src/services/article.rs", "pub fn f() {}\n");
    write(
        "src/api/article.rs",
        "async fn page(user: CurrentUser) { user.require(\"article:list\")?; }\n",
    );

    let report = check(root.path()).expect("check");
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!(report.checked, 3);
}

#[test]
fn check_errors_when_not_in_an_app_directory() {
    use silent_boot::cli::check::{CheckError, check};

    let root = tempfile::tempdir().expect("temp dir");
    // 没有 src/dto|services|api：报错，而不是报 0 文件 ok。
    let err = check(root.path()).expect_err("no app dirs");
    assert!(matches!(err, CheckError::NoAppRoot { .. }), "{err:?}");
}

#[test]
fn start_and_stop_are_parsed() {
    let cli = parse_from(["app", "start", "--daemon"])
        .unwrap()
        .expect("cli");
    assert!(matches!(cli.command, CliCommand::Start { daemon: true }));
    let cli = parse_from(["app", "start"]).unwrap().expect("cli");
    assert!(matches!(cli.command, CliCommand::Start { daemon: false }));
    let cli = parse_from(["app", "stop"]).unwrap().expect("cli");
    assert!(matches!(cli.command, CliCommand::Stop));
}

#[test]
fn daemon_pid_file_roundtrip_and_errors() {
    use silent_boot::cli::daemon::{self, DaemonError};

    let root = tempfile::tempdir().expect("temp dir");
    // 没有 pid 文件：None。
    assert_eq!(daemon::read_pid(root.path()).unwrap(), None);
    // 写了能读回。
    daemon::write_pid(root.path(), 4242).unwrap();
    assert_eq!(daemon::read_pid(root.path()).unwrap(), Some(4242));
    // 内容不是数字：报错。
    fs::write(daemon::pid_path(root.path()), "abc\n").unwrap();
    assert!(matches!(
        daemon::read_pid(root.path()),
        Err(DaemonError::BadPidFile { .. })
    ));
    // stop 时没在运行：报错。
    fs::remove_file(daemon::pid_path(root.path())).unwrap();
    assert!(matches!(
        daemon::stop_daemon(root.path(), std::time::Duration::from_millis(10)),
        Err(DaemonError::NotRunning { .. })
    ));
    // start 时已在运行（用当前进程 pid 假装）：报错。
    daemon::write_pid(root.path(), std::process::id()).unwrap();
    let exe = std::env::current_exe().unwrap();
    assert!(matches!(
        daemon::start_daemon(root.path(), &exe, &[]),
        Err(DaemonError::AlreadyRunning { .. })
    ));
}

#[test]
#[cfg(feature = "codegen")]
fn generate_openapi_types_is_parsed() {
    let cli = parse_from(["app", "generate", "openapi-types", "--dry-run"])
        .unwrap()
        .expect("cli");
    assert!(matches!(
        cli.command,
        CliCommand::Generate {
            action: Generate::OpenapiTypes { dry_run: true, .. }
        }
    ));
}
