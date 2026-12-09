//! 通用数据管理：按库结构对业务表做动态增删改查（`/api/data/*`）。
//!
//! 表结构用 `sea-schema` 的 SQLite 发现（与 `generate entity` 同一套），
//! 数据操作用 `sea-query` 拼动态语句、经 SeaORM 的 `DatabaseConnection` 执行。
//! 排除的表：迁移跟踪表，以及全部 `sys_*` 系统表和 `rbac_version`——
//! 那些有专用管理页（用户/角色/菜单/组/字典/参数/日志/在线用户），不在这里重复出现。
//!
//! 权限码沿用 `system:<资源>:<动作>` 风格：
//! - 列表结构：`system:data:list`（表清单、表结构、行列表、行详情）
//! - 新建行：`system:data:create`
//! - 更新行：`system:data:update`
//! - 删除行：`system:data:delete`
//!
//! 约束：
//! - 只支持 SQLite（与 `generate entity` 一致）；
//! - 表必须有主键（单列或复合）；无主键的表只读展示结构、行操作返回 400；
//! - 有 `deleted_at` 列的表按软删除处理（列表过滤、删除写时间戳）；
//! - `created_at`/`updated_at`/`created_by`/`updated_by` 由服务端写入，不接受客户端传值；
//! - 自增主键列不接受客户端传值（新建时由数据库生成，更新时忽略）。
use crate::cli::generate::discover;
use crate::web::error::{AppError, AppResult, Envelope};
use crate::web::extract::ValidatedJson;
use crate::web::pagination::{Page, PageResult};
use chrono::NaiveDateTime;
use sea_orm::sea_query::{Alias, ColumnType, Expr, ExprTrait, Order, Query};
use sea_orm::{ConnectionTrait, DatabaseConnection, QueryResult};
use sea_schema::sqlite::def::{ColumnInfo, TableDef};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as JsonValue};
use silent::Result;
use silent::extractor::{Path, State};
use silent::prelude::Route;
use std::sync::Arc;

/// 不出现在数据管理里的表：迁移跟踪表 + 系统表（已有专用管理页）。
const EXCLUDED_TABLES: &[&str] = &[
    "seaql_migrations",
    "sb_migrations",
    "sb_migration_log",
    "sb_locks",
    "sys_user",
    "sys_role",
    "sys_menu",
    "sys_group",
    "sys_user_role",
    "sys_role_menu",
    "sys_role_group",
    "sys_user_group",
    "sys_dict_type",
    "sys_dict_data",
    "sys_config",
    "sys_operation_log",
    "sys_login_log",
    "sys_job",
    "sys_job_log",
    "sys_user_token",
    "sys_user_identity",
    "rbac_version",
];

/// 服务端写入、不接受客户端传值的列。
const SERVER_MANAGED_COLUMNS: &[&str] = &["created_at", "updated_at", "created_by", "updated_by"];

/// 数据管理服务：持有默认连接、数据库地址（结构发现用）和展示名配置。
#[derive(Clone)]
pub struct DataAdminService {
    db: DatabaseConnection,
    database_url: String,
    labels: crate::config::DataAdminConfig,
}

impl std::fmt::Debug for DataAdminService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataAdminService").finish_non_exhaustive()
    }
}

impl DataAdminService {
    /// 用默认连接、数据库地址和展示名配置建服务。
    pub fn new(
        db: DatabaseConnection,
        database_url: String,
        labels: crate::config::DataAdminConfig,
    ) -> Self {
        Self {
            db,
            database_url,
            labels,
        }
    }

    /// 全部可管理的表结构（已排除系统表与跟踪表）。
    pub async fn list_tables(&self) -> AppResult<Vec<TableDef>> {
        let tables = discover(&self.database_url)
            .await
            .map_err(|e| AppError::internal(anyhow::anyhow!("读取库结构失败：{e}")))?;
        Ok(tables
            .into_iter()
            .filter(|t| !EXCLUDED_TABLES.contains(&t.name.as_str()))
            .collect())
    }

    /// 找一张可管理的表；不存在或被排除返回 404。
    async fn find_table(&self, name: &str) -> AppResult<TableDef> {
        if EXCLUDED_TABLES.contains(&name) {
            return Err(AppError::not_found("表"));
        }
        self.list_tables()
            .await?
            .into_iter()
            .find(|t| t.name == name)
            .ok_or_else(|| AppError::not_found("表"))
    }

    /// 行列表（分页）。有 `deleted_at` 列时过滤已软删除的行。
    pub async fn list_rows(
        &self,
        table_name: &str,
        page: &crate::web::pagination::PageQuery,
    ) -> AppResult<PageResult<JsonValue>> {
        let table = self.find_table(table_name).await?;
        let columns: Vec<String> = table.columns.iter().map(|c| c.name.clone()).collect();
        let mut select = Query::select();
        select.columns(columns.iter().map(|c| Alias::new(c.as_str())));
        select.from(Alias::new(table_name));
        if has_column(&table, "deleted_at") {
            select.and_where(Expr::col(Alias::new("deleted_at")).is_null());
        }
        if let Some(pk) = primary_key_columns(&table).first() {
            select.order_by(Alias::new(pk.as_str()), Order::Desc);
        }
        select.limit(page.page_size()).offset(page.offset());
        let stmt = select.to_owned();
        let rows = self.db.query_all(&stmt).await.map_err(AppError::from)?;
        let items: Vec<JsonValue> = rows.iter().map(|r| row_to_json(r, &table)).collect();
        // 总数：单独查一次 COUNT（数据管理页规模小，不做窗口函数）。
        let total = self.count_rows(&table).await?;
        Ok(PageResult {
            page: page.page(),
            page_size: page.page_size(),
            total,
            items,
        })
    }

    async fn count_rows(&self, table: &TableDef) -> AppResult<u64> {
        let mut select = Query::select();
        select
            .expr(Expr::cust("COUNT(*)"))
            .from(Alias::new(&table.name));
        if has_column(table, "deleted_at") {
            select.and_where(Expr::col(Alias::new("deleted_at")).is_null());
        }
        let stmt = select.to_owned();
        let row = self.db.query_one(&stmt).await.map_err(AppError::from)?;
        match row {
            Some(r) => {
                let n: i64 = r
                    .try_get_by_index(0)
                    .map_err(|_| AppError::internal(anyhow::anyhow!("COUNT 结果不是整数")))?;
                Ok(std::cmp::max(n, 0) as u64)
            }
            None => Ok(0),
        }
    }

    /// 行详情（按主键查一行）。
    pub async fn get_row(&self, table_name: &str, pk: &PkInput) -> AppResult<JsonValue> {
        let table = self.find_table(table_name).await?;
        let pk_cols = require_pk(&table)?;
        let values = pk.values(&pk_cols)?;
        let columns: Vec<String> = table.columns.iter().map(|c| c.name.clone()).collect();
        let mut select = Query::select();
        select.columns(columns.iter().map(|c| Alias::new(c.as_str())));
        select.from(Alias::new(table_name));
        for (col, val) in &values {
            select.and_where(Expr::col(Alias::new(col.as_str())).eq(val.clone()));
        }
        if has_column(&table, "deleted_at") {
            select.and_where(Expr::col(Alias::new("deleted_at")).is_null());
        }
        let stmt = select.to_owned();
        let row = self
            .db
            .query_one(&stmt)
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| AppError::not_found("数据行"))?;
        Ok(row_to_json(&row, &table))
    }

    /// 新建一行。服务端管理的列和自增主键列不接受客户端传值。
    pub async fn create_row(
        &self,
        table_name: &str,
        input: &Map<String, JsonValue>,
        operator: &str,
    ) -> AppResult<JsonValue> {
        let table = self.find_table(table_name).await?;
        let pk_cols = require_pk(&table)?;
        let writable = writable_columns(&table, true);
        let mut cols: Vec<String> = Vec::new();
        let mut vals: Vec<sea_orm::sea_query::Value> = Vec::new();
        for col in &writable {
            if let Some(v) = input.get(&col.name) {
                if v.is_null() && col.not_null {
                    return Err(AppError::bad_request(format!("列 {} 不能为空", col.name)));
                }
                cols.push(col.name.clone());
                vals.push(json_to_sea_value(v, &col.r#type)?);
            }
        }
        // 审计列：有就写。
        let now = chrono::Local::now().naive_local();
        for (name, value) in audit_values(&table, operator, now) {
            if !cols.contains(&name) {
                cols.push(name);
                vals.push(value);
            }
        }
        if cols.is_empty() {
            return Err(AppError::bad_request("没有可写入的列"));
        }
        let mut insert = Query::insert();
        insert
            .into_table(Alias::new(table_name))
            .columns(cols.iter().map(|c| Alias::new(c.as_str())))
            .values_panic(vals.into_iter().map(Expr::val));
        let stmt = insert.to_owned();
        self.db.execute(&stmt).await.map_err(AppError::from)?;
        // 回读新建行：单列主键时按主键查；自增主键用 last_insert_id 兜底。
        let pk_input = if pk_cols.len() == 1 {
            let pk_name = &pk_cols[0];
            match input.get(pk_name) {
                Some(v) if !v.is_null() => PkInput::Single(v.clone()),
                _ => {
                    // 自增主键：execute 的 last_insert_id 在 SQLite 下可用，但 sea-query 的
                    // ExecResult 不直接暴露；退而求其次按审计时间+主键倒序取第一行。
                    PkInput::Latest
                }
            }
        } else {
            PkInput::FromInput(input.clone())
        };
        match pk_input {
            PkInput::Single(_) | PkInput::FromInput(_) => self.get_row(table_name, &pk_input).await,
            PkInput::Latest => self.latest_row(&table).await,
        }
    }

    async fn latest_row(&self, table: &TableDef) -> AppResult<JsonValue> {
        let columns: Vec<String> = table.columns.iter().map(|c| c.name.clone()).collect();
        let mut select = Query::select();
        select.columns(columns.iter().map(|c| Alias::new(c.as_str())));
        select.from(Alias::new(&table.name));
        if has_column(table, "deleted_at") {
            select.and_where(Expr::col(Alias::new("deleted_at")).is_null());
        }
        if let Some(pk) = primary_key_columns(table).first() {
            select.order_by(Alias::new(pk.as_str()), Order::Desc);
        }
        select.limit(1);
        let stmt = select.to_owned();
        let row = self
            .db
            .query_one(&stmt)
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| AppError::not_found("数据行"))?;
        Ok(row_to_json(&row, table))
    }

    /// 更新一行（按主键定位）。只更新客户端传了的列；审计列服务端写。
    pub async fn update_row(
        &self,
        table_name: &str,
        pk: &PkInput,
        input: &Map<String, JsonValue>,
        operator: &str,
    ) -> AppResult<JsonValue> {
        let table = self.find_table(table_name).await?;
        let pk_cols = require_pk(&table)?;
        let pk_values = pk.values(&pk_cols)?;
        let writable = writable_columns(&table, false);
        let mut pairs: Vec<(String, sea_orm::sea_query::Value)> = Vec::new();
        for col in &writable {
            if pk_cols.contains(&col.name) {
                continue;
            }
            if let Some(v) = input.get(&col.name) {
                if v.is_null() && col.not_null {
                    return Err(AppError::bad_request(format!("列 {} 不能为空", col.name)));
                }
                pairs.push((col.name.clone(), json_to_sea_value(v, &col.r#type)?));
            }
        }
        let now = chrono::Local::now().naive_local();
        for (name, value) in audit_values(&table, operator, now) {
            if name == "updated_at" || name == "updated_by" {
                pairs.push((name, value));
            }
        }
        if pairs.is_empty() {
            return Err(AppError::bad_request("没有可更新的列"));
        }
        let mut update = Query::update();
        update.table(Alias::new(table_name));
        for (col, val) in &pairs {
            update.value(Alias::new(col.as_str()), val.clone());
        }
        for (col, val) in &pk_values {
            update.and_where(Expr::col(Alias::new(col.as_str())).eq(val.clone()));
        }
        if has_column(&table, "deleted_at") {
            update.and_where(Expr::col(Alias::new("deleted_at")).is_null());
        }
        let stmt = update.to_owned();
        let result = self.db.execute(&stmt).await.map_err(AppError::from)?;
        if result.rows_affected() == 0 {
            return Err(AppError::not_found("数据行"));
        }
        self.get_row(table_name, pk).await
    }

    /// 删除一行（按主键）。有 `deleted_at` 列时软删除，否则物理删除。
    pub async fn delete_row(
        &self,
        table_name: &str,
        pk: &PkInput,
        operator: &str,
    ) -> AppResult<()> {
        let table = self.find_table(table_name).await?;
        let pk_cols = require_pk(&table)?;
        let pk_values = pk.values(&pk_cols)?;
        if has_column(&table, "deleted_at") {
            let now = chrono::Local::now().naive_local();
            let mut update = Query::update();
            update.table(Alias::new(table_name));
            update.value(
                Alias::new("deleted_at"),
                sea_orm::sea_query::Value::ChronoDateTime(Some(now)),
            );
            if has_column(&table, "updated_by") {
                update.value(
                    Alias::new("updated_by"),
                    sea_orm::sea_query::Value::String(Some(operator.to_owned())),
                );
            }
            if has_column(&table, "updated_at") {
                update.value(
                    Alias::new("updated_at"),
                    sea_orm::sea_query::Value::ChronoDateTime(Some(now)),
                );
            }
            for (col, val) in &pk_values {
                update.and_where(Expr::col(Alias::new(col.as_str())).eq(val.clone()));
            }
            update.and_where(Expr::col(Alias::new("deleted_at")).is_null());
            let stmt = update.to_owned();
            let result = self.db.execute(&stmt).await.map_err(AppError::from)?;
            if result.rows_affected() == 0 {
                return Err(AppError::not_found("数据行"));
            }
            Ok(())
        } else {
            let mut delete = Query::delete();
            delete.from_table(Alias::new(table_name));
            for (col, val) in &pk_values {
                delete.and_where(Expr::col(Alias::new(col.as_str())).eq(val.clone()));
            }
            let stmt = delete.to_owned();
            let result = self.db.execute(&stmt).await.map_err(AppError::from)?;
            if result.rows_affected() == 0 {
                return Err(AppError::not_found("数据行"));
            }
            Ok(())
        }
    }
}

/// 主键入参：单列主键直接给值，复合主键给对象。
#[derive(Debug, Clone)]
pub enum PkInput {
    /// 单列主键的值（JSON 标量）。
    Single(JsonValue),
    /// 复合主键：列名 -> 值。
    FromInput(Map<String, JsonValue>),
    /// 自增主键新建后回读最新一行（内部用）。
    Latest,
}

impl PkInput {
    /// 按主键列把入参转成 (列名, sea-query 值) 列表。
    fn values(&self, pk_cols: &[String]) -> AppResult<Vec<(String, sea_orm::sea_query::Value)>> {
        match self {
            PkInput::Single(v) => {
                if pk_cols.len() != 1 {
                    return Err(AppError::bad_request("复合主键需要传对象"));
                }
                Ok(vec![(
                    pk_cols[0].clone(),
                    json_to_sea_value(v, &ColumnType::String(sea_orm::sea_query::StringLen::None))?,
                )])
            }
            PkInput::FromInput(map) => {
                let mut out = Vec::new();
                for col in pk_cols {
                    let v = map
                        .get(col)
                        .ok_or_else(|| AppError::bad_request(format!("缺少主键列 {col}")))?;
                    out.push((
                        col.clone(),
                        json_to_sea_value(
                            v,
                            &ColumnType::String(sea_orm::sea_query::StringLen::None),
                        )?,
                    ));
                }
                Ok(out)
            }
            PkInput::Latest => Err(AppError::bad_request("缺少主键")),
        }
    }
}

fn has_column(table: &TableDef, name: &str) -> bool {
    table.columns.iter().any(|c| c.name == name)
}

fn primary_key_columns(table: &TableDef) -> Vec<String> {
    table
        .columns
        .iter()
        .filter(|c| c.primary_key)
        .map(|c| c.name.clone())
        .collect()
}

fn require_pk(table: &TableDef) -> AppResult<Vec<String>> {
    let pk = primary_key_columns(table);
    if pk.is_empty() {
        return Err(AppError::bad_request(format!(
            "表 {} 没有主键，不支持行操作",
            table.name
        )));
    }
    Ok(pk)
}

/// 可写列：排除服务端管理的列；新建时还排除自增主键列。
fn writable_columns(table: &TableDef, for_create: bool) -> Vec<ColumnInfo> {
    table
        .columns
        .iter()
        .filter(|c| !SERVER_MANAGED_COLUMNS.contains(&c.name.as_str()))
        .filter(|c| !(for_create && c.primary_key && table.auto_increment))
        .cloned()
        .collect()
}

/// 审计列的值：表里有哪列写哪列。
fn audit_values(
    table: &TableDef,
    operator: &str,
    now: NaiveDateTime,
) -> Vec<(String, sea_orm::sea_query::Value)> {
    let mut out = Vec::new();
    if has_column(table, "created_at") {
        out.push((
            "created_at".to_owned(),
            sea_orm::sea_query::Value::ChronoDateTime(Some(now)),
        ));
    }
    if has_column(table, "updated_at") {
        out.push((
            "updated_at".to_owned(),
            sea_orm::sea_query::Value::ChronoDateTime(Some(now)),
        ));
    }
    if has_column(table, "created_by") {
        out.push((
            "created_by".to_owned(),
            sea_orm::sea_query::Value::String(Some(operator.to_owned())),
        ));
    }
    if has_column(table, "updated_by") {
        out.push((
            "updated_by".to_owned(),
            sea_orm::sea_query::Value::String(Some(operator.to_owned())),
        ));
    }
    out
}

/// JSON 值按列类型转成 sea-query 值。类型对不上时按字符串存，数据库会自己报错转 500，
/// 这里先做常见类型的显式转换（整数、浮点、布尔、时间字符串）。
fn json_to_sea_value(
    v: &JsonValue,
    _col_type: &ColumnType,
) -> AppResult<sea_orm::sea_query::Value> {
    use sea_orm::sea_query::Value;
    Ok(match v {
        JsonValue::Null => Value::String(None),
        JsonValue::Bool(b) => Value::Bool(Some(*b)),
        JsonValue::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::BigInt(Some(i))
            } else if let Some(u) = n.as_u64() {
                if u <= i64::MAX as u64 {
                    Value::BigInt(Some(u as i64))
                } else {
                    Value::String(Some(u.to_string()))
                }
            } else if let Some(f) = n.as_f64() {
                Value::Double(Some(f))
            } else {
                Value::String(Some(n.to_string()))
            }
        }
        JsonValue::String(s) => Value::String(Some(s.clone())),
        JsonValue::Array(_) | JsonValue::Object(_) => Value::String(Some(v.to_string())),
    })
}

/// 把一行查询结果转成 JSON 对象（列名 -> 值）。
///
/// 不能直接取 `serde_json::Value`：SeaORM 对 SQLite 的 Value 解码走 JSON 文本路径，
/// 普通列会解码失败。按列的声明类型分别取常见类型，取不到再退回字符串。
fn row_to_json(row: &QueryResult, table: &TableDef) -> JsonValue {
    let mut map = Map::new();
    for col in &table.columns {
        let value = cell_to_json(row, col);
        map.insert(col.name.clone(), value);
    }
    JsonValue::Object(map)
}

fn cell_to_json(row: &QueryResult, col: &ColumnInfo) -> JsonValue {
    // 先判空：取 Option<String> 成功且为 None 就是 NULL。
    // 类型化取值失败（类型不匹配）时退回字符串，字符串也失败就给 Null。
    match &col.r#type {
        ColumnType::TinyInteger
        | ColumnType::SmallInteger
        | ColumnType::Integer
        | ColumnType::BigInteger
        | ColumnType::TinyUnsigned
        | ColumnType::SmallUnsigned
        | ColumnType::Unsigned
        | ColumnType::BigUnsigned => match row.try_get::<Option<i64>>("", &col.name) {
            Ok(Some(v)) => JsonValue::Number(v.into()),
            Ok(None) => JsonValue::Null,
            Err(_) => match row.try_get::<Option<String>>("", &col.name) {
                Ok(Some(s)) => JsonValue::String(s),
                _ => JsonValue::Null,
            },
        },
        ColumnType::Float | ColumnType::Double | ColumnType::Decimal(_) => {
            match row.try_get::<Option<f64>>("", &col.name) {
                Ok(Some(v)) => serde_json::Number::from_f64(v)
                    .map(JsonValue::Number)
                    .unwrap_or(JsonValue::Null),
                Ok(None) => JsonValue::Null,
                Err(_) => match row.try_get::<Option<String>>("", &col.name) {
                    Ok(Some(s)) => JsonValue::String(s),
                    _ => JsonValue::Null,
                },
            }
        }
        ColumnType::Boolean => match row.try_get::<Option<bool>>("", &col.name) {
            Ok(Some(v)) => JsonValue::Bool(v),
            Ok(None) => JsonValue::Null,
            Err(_) => match row.try_get::<Option<i64>>("", &col.name) {
                Ok(Some(v)) => JsonValue::Bool(v != 0),
                _ => JsonValue::Null,
            },
        },
        ColumnType::DateTime | ColumnType::Timestamp | ColumnType::TimestampWithTimeZone => {
            match row.try_get::<Option<NaiveDateTime>>("", &col.name) {
                Ok(Some(v)) => JsonValue::String(v.format("%Y-%m-%d %H:%M:%S").to_string()),
                Ok(None) => JsonValue::Null,
                Err(_) => match row.try_get::<Option<String>>("", &col.name) {
                    Ok(Some(s)) => JsonValue::String(s),
                    _ => JsonValue::Null,
                },
            }
        }
        ColumnType::Date => match row.try_get::<Option<chrono::NaiveDate>>("", &col.name) {
            Ok(Some(v)) => JsonValue::String(v.format("%Y-%m-%d").to_string()),
            Ok(None) => JsonValue::Null,
            Err(_) => match row.try_get::<Option<String>>("", &col.name) {
                Ok(Some(s)) => JsonValue::String(s),
                _ => JsonValue::Null,
            },
        },
        ColumnType::Json | ColumnType::JsonBinary => {
            match row.try_get::<Option<String>>("", &col.name) {
                Ok(Some(s)) => serde_json::from_str(&s).unwrap_or(JsonValue::String(s)),
                Ok(None) => JsonValue::Null,
                Err(_) => JsonValue::Null,
            }
        }
        _ => match row.try_get::<Option<String>>("", &col.name) {
            Ok(Some(s)) => JsonValue::String(s),
            Ok(None) => JsonValue::Null,
            Err(_) => match row.try_get::<Option<Vec<u8>>>("", &col.name) {
                Ok(Some(bytes)) => JsonValue::String(base64_encode(&bytes)),
                _ => JsonValue::Null,
            },
        },
    }
}

/// 标准 base64 编码（带填充），给二进制列展示用。
fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// 列结构视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnDto {
    pub name: String,
    /// 展示名（中文名，配置里没配时等于列名）。
    pub label: String,
    pub column_type: String,
    pub not_null: bool,
    pub primary_key: bool,
    pub server_managed: bool,
}

impl ColumnDto {
    fn from_info(table: &str, c: &ColumnInfo, labels: &crate::config::DataAdminConfig) -> Self {
        Self {
            name: c.name.clone(),
            label: labels.column_label(table, &c.name),
            column_type: format!("{:?}", c.r#type),
            not_null: c.not_null,
            primary_key: c.primary_key,
            server_managed: SERVER_MANAGED_COLUMNS.contains(&c.name.as_str()),
        }
    }
}

/// 表结构视图。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableDto {
    pub name: String,
    /// 展示名（中文名，配置里没配时等于表名）。
    pub label: String,
    pub auto_increment: bool,
    pub primary_key: Vec<String>,
    pub columns: Vec<ColumnDto>,
}

impl TableDto {
    fn from_def(t: &TableDef, labels: &crate::config::DataAdminConfig) -> Self {
        Self {
            name: t.name.clone(),
            label: labels.table_label(&t.name),
            auto_increment: t.auto_increment,
            primary_key: primary_key_columns(t),
            columns: t
                .columns
                .iter()
                .map(|c| ColumnDto::from_info(&t.name, c, labels))
                .collect(),
        }
    }
}

/// 行数据入参：任意 JSON 对象（列名 -> 值）。
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct RowInput(pub Map<String, JsonValue>);

impl validator::Validate for RowInput {
    fn validate(&self) -> std::result::Result<(), validator::ValidationErrors> {
        Ok(())
    }
}

/// 路径参数：表名 + 主键段。
#[derive(Debug, Deserialize)]
pub struct TablePkPath {
    pub table: String,
    pub pk: String,
}

/// `/api/data` 路由：通用数据管理。
pub fn routes(service: Arc<DataAdminService>) -> Route {
    Route::new("api")
        .append(
            Route::new("data").get(list_tables).append(
                Route::new("<table>")
                    .get(list_rows)
                    .post(create_row)
                    .append(
                        Route::new("<pk>")
                            .get(get_row)
                            .put(update_row)
                            .delete(delete_row),
                    ),
            ),
        )
        .with_state(service)
}

#[cfg(feature = "auth")]
fn require_perm(user: &crate::auth::CurrentUser, perm: &str) -> Result<()> {
    user.require(perm).map_err(Into::into)
}

/// 表清单：`GET /api/data`。
async fn list_tables(
    (State(service), user): (State<Arc<DataAdminService>>, crate::auth::CurrentUser),
) -> Result<Envelope<Vec<TableDto>>> {
    require_perm(&user, "system:data:list")?;
    let tables = service.list_tables().await?;
    Ok(Envelope::ok(
        tables
            .iter()
            .map(|t| TableDto::from_def(t, &service.labels))
            .collect(),
    ))
}

/// 行列表：`GET /api/data/<table>`。
async fn list_rows(
    (State(service), Path(table), page, user): (
        State<Arc<DataAdminService>>,
        Path<String>,
        Page,
        crate::auth::CurrentUser,
    ),
) -> Result<Envelope<PageResult<JsonValue>>> {
    require_perm(&user, "system:data:list")?;
    let result = service.list_rows(&table, &page.0).await?;
    Ok(Envelope::ok(result))
}

/// 行详情：`GET /api/data/<table>/<pk>`。
async fn get_row(
    (State(service), Path(path), user): (
        State<Arc<DataAdminService>>,
        Path<TablePkPath>,
        crate::auth::CurrentUser,
    ),
) -> Result<Envelope<JsonValue>> {
    require_perm(&user, "system:data:list")?;
    let row = service.get_row(&path.table, &parse_pk(&path.pk)).await?;
    Ok(Envelope::ok(row))
}

/// 新建行：`POST /api/data/<table>`。
async fn create_row(
    (State(service), Path(table), ValidatedJson(input), user): (
        State<Arc<DataAdminService>>,
        Path<String>,
        ValidatedJson<RowInput>,
        crate::auth::CurrentUser,
    ),
) -> Result<Envelope<JsonValue>> {
    require_perm(&user, "system:data:create")?;
    let row = service.create_row(&table, &input.0, &user.user_id).await?;
    Ok(Envelope::ok(row))
}

/// 更新行：`PUT /api/data/<table>/<pk>`。
async fn update_row(
    (State(service), Path(path), ValidatedJson(input), user): (
        State<Arc<DataAdminService>>,
        Path<TablePkPath>,
        ValidatedJson<RowInput>,
        crate::auth::CurrentUser,
    ),
) -> Result<Envelope<JsonValue>> {
    require_perm(&user, "system:data:update")?;
    let row = service
        .update_row(&path.table, &parse_pk(&path.pk), &input.0, &user.user_id)
        .await?;
    Ok(Envelope::ok(row))
}

/// 删除行：`DELETE /api/data/<table>/<pk>`。
async fn delete_row(
    (State(service), Path(path), user): (
        State<Arc<DataAdminService>>,
        Path<TablePkPath>,
        crate::auth::CurrentUser,
    ),
) -> Result<Envelope<serde_json::Value>> {
    require_perm(&user, "system:data:delete")?;
    service
        .delete_row(&path.table, &parse_pk(&path.pk), &user.user_id)
        .await?;
    Ok(Envelope::ok(serde_json::Value::Null))
}

/// 路径里的主键段：纯数字按整数、其余按字符串；复合主键用 JSON 对象（URL 编码后传入）。
fn parse_pk(raw: &str) -> PkInput {
    if let Ok(n) = raw.parse::<i64>() {
        return PkInput::Single(JsonValue::Number(n.into()));
    }
    if let Ok(map) = serde_json::from_str::<Map<String, JsonValue>>(raw) {
        return PkInput::FromInput(map);
    }
    PkInput::Single(JsonValue::String(raw.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_pk_handles_numbers_strings_and_objects() {
        assert!(matches!(
            parse_pk("42"),
            PkInput::Single(JsonValue::Number(_))
        ));
        assert!(matches!(
            parse_pk("abc-123"),
            PkInput::Single(JsonValue::String(_))
        ));
        assert!(matches!(
            parse_pk(r#"{"a":1,"b":"x"}"#),
            PkInput::FromInput(_)
        ));
    }

    #[test]
    fn json_values_convert() {
        use sea_orm::sea_query::Value;
        assert!(matches!(
            json_to_sea_value(&JsonValue::String("x".into()), &ColumnType::Text).unwrap(),
            Value::String(Some(_))
        ));
        assert!(matches!(
            json_to_sea_value(&JsonValue::Number(7.into()), &ColumnType::Integer).unwrap(),
            Value::BigInt(Some(7))
        ));
        assert!(matches!(
            json_to_sea_value(&JsonValue::Null, &ColumnType::Text).unwrap(),
            Value::String(None)
        ));
    }
}
