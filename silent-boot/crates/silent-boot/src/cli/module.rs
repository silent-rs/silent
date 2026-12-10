//! `generate module` 的第一步：从一张表生成 dto、service、api 三个文件，并登记到应用的 `mod.rs`。
//!
//! 生成的代码和脚手架里的"文章"示例模块是同一个写法：api 取参数、调 service、返回包络；service 管查询、
//! 写入、审计字段和软删除；dto 管校验和出参。文件的归属见 `docs/design.md` §4 和 §10：
//! 生成之后归应用所有，再生成时不覆盖已有的文件（除非 `--force`）。
//!
//! 约定（都来自迁移执行之后的库结构）：
//! - 主键是字符串（scru128）或者自增整数；
//! - 有 `deleted_at` 列的表按软删除处理：查询时过滤，删除时写 `deleted_at`；
//! - `created_at`、`updated_at`、`created_by`、`updated_by` 由 service 写入，不出现在入参里；
//! - 暂不支持生成 DTO 字段的列（二进制、定点数、数组等）不进入 DTO，留给人手写。
//!
//! 目前只支持 SQLite。只生成默认库的表。

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sea_schema::sea_query::ColumnType;
use sea_schema::sea_query::StringLen;
use sea_schema::sqlite::def::{ColumnInfo, DefaultType, TableDef};

use super::generate::rustfmt;

/// `src/dto/mod.rs`、`src/services/mod.rs`、`src/api/mod.rs` 里登记模块的受管区块。
pub const MODS_BEGIN: &str = "// <silent-boot:gen:mods>";
/// 登记模块的受管区块终点。
pub const MODS_END: &str = "// </silent-boot:gen:mods>";
/// `src/api/mod.rs` 里登记路由的受管区块起点。
pub const ROUTES_BEGIN: &str = "// <silent-boot:gen:routes>";
/// 登记路由的受管区块终点。
pub const ROUTES_END: &str = "// </silent-boot:gen:routes>";

/// `generate module` 的可选参数。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleOptions {
    /// 按哪张表生成，也是模块名。
    pub table: String,
    /// 已有的文件照样覆盖。默认不覆盖：生成出来的代码归应用所有。
    pub force: bool,
    /// 只列出会写出、会变化的文件，不写入。
    pub dry_run: bool,
    /// 模板覆盖目录：同名模板文件（dto.rs.tera 等）存在时优先用它。
    pub templates_dir: Option<PathBuf>,
}

/// 一次生成的结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeneratedModule {
    /// 模块名，也是表名。
    pub module: String,
    /// 写出或者将要写出的文件，相对于应用根目录。
    pub files: Vec<PathBuf>,
    /// 因为已经存在而没有动的文件。
    pub skipped: Vec<PathBuf>,
}

/// 生成模块时的错误。
#[derive(Debug, thiserror::Error)]
pub enum ModuleError {
    /// 暂不支持的数据库地址。
    #[error("暂不支持这个数据库地址，目前只支持 sqlite：{0}")]
    UnsupportedUrl(String),
    /// 连接或读取库结构失败。
    #[error("连接或读取库结构失败：{0}")]
    Discovery(String),
    /// 没有这张表。
    #[error("库里没有表 {table:?}。现有的表：{available:?}。先写迁移、执行迁移，再生成模块")]
    NoSuchTable {
        /// 要生成的表名。
        table: String,
        /// 库里现有的表。
        available: Vec<String>,
    },
    /// 表的结构不符合约定，第一步的生成器处理不了。
    #[error("表 {table} 的结构不符合约定：{reason}")]
    UnsupportedTable { table: String, reason: String },
    /// 没有 `mod.rs`：应用不是用脚手架生成的，或者目录结构变了。
    #[error("没有 {0}。按脚手架生成的目录结构，应用应该有这个文件")]
    MissingFile(PathBuf),
    /// `mod.rs` 里找不到受管区块的标记。
    #[error("{} 里找不到标记 {marker}。按脚手架生成的目录结构，这个文件应该带着受管区块", file.display())]
    MissingMarkers {
        /// 哪个文件。
        file: PathBuf,
        /// 缺的标记。
        marker: &'static str,
    },
    /// 生成或者格式化失败。
    #[error("生成模块失败：{0}")]
    Codegen(String),
    /// 模板渲染失败（内置模板或覆盖模板的语法错误）。
    #[error("模板渲染失败：{0}")]
    Template(String),
    /// 读写文件失败。
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// 按 `app_root` 下的约定生成一个模块：`src/dto/<表>.rs`、`src/services/<表>.rs`、`src/api/<表>.rs`，
/// 并在三个 `mod.rs` 里登记。
pub async fn generate_module(
    database_url: &str,
    app_root: &Path,
    options: &ModuleOptions,
) -> Result<GeneratedModule, ModuleError> {
    let tables = discover(database_url).await?;
    let available = tables.iter().map(|table| table.name.clone()).collect();
    let table = tables
        .into_iter()
        .find(|table| table.name == options.table)
        .ok_or(ModuleError::NoSuchTable {
            available,
            table: options.table.clone(),
        })?;
    let model = Model::from_table(&table)?;
    let files = model.render(options.templates_dir.as_deref())?;

    let mut generated = GeneratedModule {
        module: model.module.clone(),
        ..GeneratedModule::default()
    };
    // 先确认三个 `mod.rs` 都能登记，再写文件：登记不了时不留下没人引用的模块。
    let registrations = register(app_root, &model.module, options.dry_run)?;
    for (relative, content) in files {
        let path = app_root.join(&relative);
        let exists = path.exists();
        if exists && !options.force {
            generated.skipped.push(relative);
            continue;
        }
        generated.files.push(relative.clone());
        if options.dry_run {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        // Rust 文件过 rustfmt；SQL 和 Vue 文件原样写出。
        let is_rust = relative.extension().is_some_and(|ext| ext == "rs");
        let written = if is_rust {
            rustfmt(&content).map_err(|e| ModuleError::Codegen(e.to_string()))?
        } else {
            content
        };
        fs::write(&path, written)?;
    }
    for path in registrations {
        if !generated.files.contains(&path) {
            generated.files.push(path);
        }
    }
    Ok(generated)
}

/// 发现库结构，顺带把"没有这张表"时的提示补全。
async fn discover(database_url: &str) -> Result<Vec<TableDef>, ModuleError> {
    let all = super::generate::discover(database_url)
        .await
        .map_err(|e| match e {
            super::generate::GenerateError::UnsupportedUrl(url) => ModuleError::UnsupportedUrl(url),
            super::generate::GenerateError::Discovery(message) => ModuleError::Discovery(message),
            other => ModuleError::Discovery(other.to_string()),
        })?;
    Ok(all
        .into_iter()
        .filter(|table| !super::generate::DEFAULT_IGNORED_TABLES.contains(&table.name.as_str()))
        .collect())
}

/// 一张表里生成代码要用到的信息。
struct Model {
    module: String,
    name: String,
    columns: Vec<Column>,
    primary: Column,
    auto_increment: bool,
    soft_delete: bool,
    keyword: Option<String>,
    audit: AuditColumns,
}

/// 审计字段里有哪些：有的话 service 负责写入。
#[derive(serde::Serialize)]
struct AuditColumns {
    created_at: Option<String>,
    updated_at: Option<String>,
    created_by: Option<String>,
    updated_by: Option<String>,
}

#[derive(Debug, Clone)]
struct Column {
    name: String,
    rust: &'static str,
    /// 列允许为空：实体里是 `Option<T>`。
    nullable: bool,
    /// 列有默认值：入参里可以不传。
    default: Option<String>,
    /// 字符串列的长度上限，没有就是 `None`。
    max_length: Option<u32>,
}

impl Column {
    /// 入参里可以不传：列允许为空，或者有默认值。
    fn optional(&self) -> bool {
        self.nullable || self.default.is_some()
    }

    /// Rust 类型实现了 `Copy`：数字、布尔、日期时间。
    fn is_copy(&self) -> bool {
        !matches!(self.rust, "String" | "serde_json::Value")
    }

    /// 入参上的校验规则：必填的字符串不能是空的，有长度上限的不能超。
    fn validate_attr(&self) -> String {
        if self.rust != "String" {
            return String::new();
        }
        let (min, max) = match (self.optional(), self.max_length) {
            (true, None) => return String::new(),
            (true, Some(max)) => (None, Some(max)),
            (false, Some(max)) => (Some(1), Some(max)),
            (false, None) => (Some(1), None),
        };
        let mut rule = String::from("    #[validate(length(");
        if let Some(min) = min {
            let _ = write!(rule, "min = {min}");
        }
        if let Some(max) = max {
            if min.is_some() {
                rule.push_str(", ");
            }
            let _ = write!(rule, "max = {max}");
        }
        rule.push_str("))]\n");
        rule
    }
}

/// DTO 字段里的 Rust 类型。
fn rust_type(kind: &ColumnType) -> Option<&'static str> {
    use ColumnType as K;
    Some(match kind {
        K::TinyInteger => "i8",
        K::SmallInteger => "i16",
        K::Integer => "i32",
        K::BigInteger => "i64",
        K::TinyUnsigned => "u8",
        K::SmallUnsigned => "u16",
        K::Unsigned => "u32",
        K::BigUnsigned => "u64",
        K::Float => "f32",
        K::Double => "f64",
        K::Boolean => "bool",
        K::Char(_) | K::String(StringLen::N(_)) | K::String(StringLen::None) | K::Text => "String",
        K::Json | K::JsonBinary => "serde_json::Value",
        K::Date => "chrono::NaiveDate",
        K::DateTime | K::Timestamp => "chrono::NaiveDateTime",
        K::Enum { .. } => "String",
        _ => return None,
    })
}

/// 入参里的字段名。和 Rust 的关键字重名时用原始标识符。
fn field_name(column: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "as", "break", "const", "continue", "else", "enum", "extern", "false", "fn", "for", "if",
        "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
        "static", "struct", "trait", "true", "type", "unsafe", "use", "where", "while", "async",
        "await", "dyn", "abstract", "become", "box", "do", "final", "macro", "override", "priv",
        "typeof", "unsized", "virtual", "yield", "try",
    ];
    if KEYWORDS.contains(&column) {
        format!("r#{column}")
    } else {
        column.to_owned()
    }
}

/// 表名的帕斯卡写法：`sys_user` 变成 `SysUser`。
fn pascal(name: &str) -> String {
    name.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

impl Model {
    fn from_table(table: &TableDef) -> Result<Self, ModuleError> {
        let unsupported = |reason: String| ModuleError::UnsupportedTable {
            table: table.name.clone(),
            reason,
        };
        if !table
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
            || table.name.starts_with(|c: char| c.is_ascii_digit())
        {
            return Err(unsupported(format!(
                "表名 {:?} 不是合法的 Rust 标识符",
                table.name
            )));
        }
        let primaries: Vec<&ColumnInfo> =
            table.columns.iter().filter(|col| col.primary_key).collect();
        let [primary] = primaries[..] else {
            return Err(unsupported("需要恰好一个主键列".to_owned()));
        };
        let pk_type = rust_type(&primary.r#type);
        let auto_increment = table.auto_increment;
        let primary_rust = match pk_type {
            Some("String") if !auto_increment => "String",
            Some("i32") if auto_increment => "i32",
            _ => {
                return Err(unsupported(
                    "主键要么是不自增的字符串（scru128），要么是自增的 32 位整数".to_owned(),
                ));
            }
        };
        use sea_schema::sqlite::def::ColumnVisibility;
        if table.columns.iter().any(|col| {
            matches!(
                col.hidden,
                ColumnVisibility::GeneratedVirtual | ColumnVisibility::GeneratedStored
            )
        }) {
            return Err(unsupported("有生成列，第一步的生成器不处理".to_owned()));
        }

        let mut columns = Vec::new();
        for col in &table.columns {
            let Some(rust) = rust_type(&col.r#type) else {
                continue;
            };
            if col.primary_key {
                columns.push(Column {
                    name: col.name.clone(),
                    rust: primary_rust,
                    nullable: false,
                    default: None,
                    max_length: None,
                });
                continue;
            }
            let default = default_literal(&col.default_value, rust);
            columns.push(Column {
                name: col.name.clone(),
                rust,
                nullable: !col.not_null,
                default,
                max_length: max_length(&col.r#type),
            });
        }

        let find = |name: &str, rust: &str| {
            columns
                .iter()
                .find(|col| col.name == name && col.rust == rust)
                .map(|col| col.name.clone())
        };
        // 列表按第一个像"标题"的文本列做关键字过滤。
        let keyword = ["title", "name", "label"]
            .into_iter()
            .find(|candidate| {
                columns
                    .iter()
                    .any(|col| col.name == *candidate && col.rust == "String")
            })
            .map(str::to_owned);
        let audit = AuditColumns {
            created_at: find("created_at", "chrono::NaiveDateTime"),
            updated_at: find("updated_at", "chrono::NaiveDateTime"),
            created_by: find("created_by", "String"),
            updated_by: find("updated_by", "String"),
        };
        let primary = Column {
            name: primary.name.clone(),
            rust: primary_rust,
            nullable: false,
            default: None,
            max_length: None,
        };
        Ok(Self {
            module: table.name.clone(),
            name: pascal(&table.name),
            columns,
            primary,
            auto_increment,
            soft_delete: table.columns.iter().any(|col| col.name == "deleted_at"),
            keyword,
            audit,
        })
    }

    /// 入参里要填的列：除了主键和审计字段。
    fn inputs(&self) -> impl Iterator<Item = &Column> {
        const AUDIT: &[&str] = &[
            "created_at",
            "updated_at",
            "created_by",
            "updated_by",
            "deleted_at",
        ];
        self.columns
            .iter()
            .filter(|col| col.name != self.primary.name && !AUDIT.contains(&col.name.as_str()))
    }

    /// 出参里的列：除了软删除标记。
    fn outputs(&self) -> impl Iterator<Item = &Column> {
        self.columns.iter().filter(|col| col.name != "deleted_at")
    }

    fn render(&self, templates_dir: Option<&Path>) -> Result<Vec<(PathBuf, String)>, ModuleError> {
        let tera = load_templates(templates_dir)?;
        let ctx = self.context();
        let render = |name: &str| -> Result<String, ModuleError> {
            tera.render(name, &ctx)
                .map_err(|e| ModuleError::Template(e.to_string()))
        };
        let files = [
            (
                PathBuf::from(format!("src/dto/{}.rs", self.module)),
                render("dto.rs.tera")?,
            ),
            (
                PathBuf::from(format!("src/services/{}.rs", self.module)),
                render("service.rs.tera")?,
            ),
            (
                PathBuf::from(format!("src/api/{}.rs", self.module)),
                render("api.rs.tera")?,
            ),
            (
                PathBuf::from(format!("menu-{}.sql", self.module)),
                render("menu.sql.tera")?,
            ),
            (
                PathBuf::from(format!("web/src/views/{}View.vue", self.name)),
                render("page.vue.tera")?,
            ),
        ];
        Ok(files.into_iter().collect())
    }

    /// 模板上下文：表信息 + 每列的派生字段（字段名、类型、校验、文档）。
    fn context(&self) -> tera::Context {
        let mut ctx = tera::Context::new();
        ctx.insert("module", &self.module);
        ctx.insert("name", &self.name);
        ctx.insert("path", &self.path());
        ctx.insert("pk_field", &field_name(&self.primary.name));
        ctx.insert("pk_type", &self.primary.rust);
        ctx.insert("pk_column", &pascal(&self.primary.name));
        ctx.insert("auto_increment", &self.auto_increment);
        ctx.insert("soft_delete", &self.soft_delete);
        ctx.insert(
            "now_needed",
            &(self.audit.created_at.is_some()
                || self.audit.updated_at.is_some()
                || self.soft_delete),
        );
        ctx.insert("keyword", &self.keyword);
        ctx.insert(
            "params",
            &match &self.keyword {
                Some(_) => format!("{}QueryDto, PageQuery", self.name),
                None => "PageQuery".to_owned(),
            },
        );
        ctx.insert(
            "keyword_pascal",
            &self.keyword.as_deref().map(pascal).unwrap_or_default(),
        );
        ctx.insert("audit", &self.audit);
        ctx.insert(
            "actions",
            &[
                serde_json::json!({"code": "create", "label": "新建"}),
                serde_json::json!({"code": "update", "label": "编辑"}),
                serde_json::json!({"code": "delete", "label": "删除"}),
            ],
        );
        let inputs: Vec<serde_json::Value> = self
            .inputs()
            .map(|col| {
                serde_json::json!({
                    "name": col.name,
                    "field": field_name(&col.name),
                    "rust": col.rust,
                    "nullable": col.nullable,
                    "optional": col.optional(),
                    "is_copy": col.is_copy(),
                    "default": col.default,
                    "validate_attr": col.validate_attr(),
                    "doc_create": doc_text(col, "新建时"),
                    "doc_update": doc_text(col, "修改时"),
                    "ts_type": if col.nullable {
                        format!("{} | null", col.rust)
                    } else {
                        col.rust.to_owned()
                    },
                })
            })
            .collect();
        ctx.insert("colspan", &(inputs.len() + 1));
        ctx.insert("inputs", &inputs);
        let outputs: Vec<serde_json::Value> = self
            .outputs()
            .map(|col| {
                serde_json::json!({
                    "name": col.name,
                    "field": field_name(&col.name),
                    "rust": col.rust,
                    "output_type": self.output_type(col),
                })
            })
            .collect();
        ctx.insert("outputs", &outputs);
        ctx
    }

    /// 路由路径：表名加复数 s（已经以 s 结尾就不加），和示例模块一致。
    fn path(&self) -> String {
        if self.module.ends_with('s') {
            self.module.clone()
        } else {
            format!("{}s", self.module)
        }
    }

    fn output_type(&self, col: &Column) -> String {
        // 自增主键在插入之后才有值；其余按列的可空性。
        if col.nullable {
            format!("Option<{}>", col.rust)
        } else {
            col.rust.to_owned()
        }
    }
}
/// 字符串列的长度上限。
fn max_length(kind: &ColumnType) -> Option<u32> {
    match kind {
        ColumnType::String(StringLen::N(n)) | ColumnType::Char(Some(n)) => Some(*n),
        _ => None,
    }
}

/// 列的默认值写成 Rust 字面量；写不出来的返回 `None`。
fn default_literal(default: &DefaultType, rust: &str) -> Option<String> {
    match (default, rust) {
        (DefaultType::Integer(value), _) if rust.starts_with('i') || rust.starts_with('u') => {
            Some(value.to_string())
        }
        (DefaultType::Float(value), "f32") => Some(format!("{value}")),
        (DefaultType::Float(value), "f64") => Some(format!("{value}")),
        (DefaultType::String(value), "String") => Some(format!("{value:?}")),
        _ => None,
    }
}

/// 在三个 `mod.rs` 里登记模块。返回改动过（或者将要改动）的文件。
fn register(app_root: &Path, module: &str, dry_run: bool) -> Result<Vec<PathBuf>, ModuleError> {
    let mut changed = Vec::new();
    for relative in ["src/dto/mod.rs", "src/services/mod.rs", "src/api/mod.rs"] {
        let path = app_root.join(relative);
        let source = match fs::read_to_string(&path) {
            Ok(source) => source,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(ModuleError::MissingFile(PathBuf::from(relative)));
            }
            Err(e) => return Err(e.into()),
        };
        let mut next = insert_sorted(
            &source,
            MODS_BEGIN,
            MODS_END,
            &format!("pub mod {module};"),
            &path,
        )?;
        if relative == "src/api/mod.rs" {
            next = insert_sorted(
                &next,
                ROUTES_BEGIN,
                ROUTES_END,
                &format!(".append({module}::route())"),
                &path,
            )?;
        }
        if next != source {
            changed.push(PathBuf::from(relative));
            if !dry_run {
                fs::write(&path, next)?;
            }
        }
    }
    Ok(changed)
}

/// 在 `begin` 和 `end` 两行之间登记一条，保持区块内按名称排序，缩进沿用起点那一行。
fn insert_sorted(
    source: &str,
    begin: &'static str,
    end: &'static str,
    entry: &str,
    file: &Path,
) -> Result<String, ModuleError> {
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    let find = |marker: &'static str| {
        lines
            .iter()
            .position(|line| line.trim() == marker)
            .ok_or(ModuleError::MissingMarkers {
                file: file.to_path_buf(),
                marker,
            })
    };
    let start = find(begin)?;
    let stop = find(end)?;
    if stop <= start {
        return Err(ModuleError::MissingMarkers {
            file: file.to_path_buf(),
            marker: end,
        });
    }
    let indent = lines[start]
        .chars()
        .take_while(|c| c.is_whitespace())
        .collect::<String>();
    let mut entries: Vec<String> = lines[start + 1..stop]
        .iter()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect();
    if !entries.iter().any(|existing| existing == entry) {
        entries.push(entry.to_owned());
        entries.sort();
    }
    let formatted: Vec<String> = entries
        .iter()
        .map(|existing| format!("{indent}{existing}"))
        .collect();
    lines.splice(start + 1..stop, formatted);
    let mut content = lines.join("\n");
    content.push('\n');
    Ok(content)
}

/// 内置模板：编译进 crate。`--templates <dir>` 时同名文件覆盖。
const BUILTIN_TEMPLATES: [(&str, &str); 5] = [
    ("dto.rs.tera", include_str!("templates/dto.rs.tera")),
    ("service.rs.tera", include_str!("templates/service.rs.tera")),
    ("api.rs.tera", include_str!("templates/api.rs.tera")),
    ("menu.sql.tera", include_str!("templates/menu.sql.tera")),
    ("page.vue.tera", include_str!("templates/page.vue.tera")),
];

/// 加载模板：先内置，再用覆盖目录里的同名文件替换。
fn load_templates(dir: Option<&Path>) -> Result<tera::Tera, ModuleError> {
    let mut tera = tera::Tera::new();
    tera.add_raw_templates(BUILTIN_TEMPLATES.iter().map(|(n, c)| (*n, *c)))
        .map_err(|e| ModuleError::Template(e.to_string()))?;
    if let Some(dir) = dir {
        for (name, _) in BUILTIN_TEMPLATES {
            let path = dir.join(name);
            if path.exists() {
                let content = fs::read_to_string(&path)?;
                tera.add_raw_template(name, &content)
                    .map_err(|e| ModuleError::Template(e.to_string()))?;
            }
        }
    }
    Ok(tera)
}

/// 字段文档里"新建时/修改时"那句：必填还是可以不传。
fn doc_text(col: &Column, when: &str) -> String {
    let what = if col.optional() {
        match &col.default {
            Some(default) => format!("可以不传，不传时用默认值 {default}"),
            None => "可以不传".to_owned(),
        }
    } else {
        "必须给".to_owned()
    };
    format!("{when}{what}")
}
