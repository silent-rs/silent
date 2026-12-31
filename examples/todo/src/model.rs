use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use time::PrimitiveDateTime;

/// 内存数据库：线程安全的 HashMap
pub type Db = Arc<RwLock<HashMap<String, Todo>>>;

/// Todo 数据模型
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Todo {
    pub id: String,
    pub title: String,
    pub completed: bool,
    #[serde(with = "datetime")]
    pub created_at: PrimitiveDateTime,
    #[serde(with = "datetime")]
    pub updated_at: PrimitiveDateTime,
}

/// 创建 Todo 的请求体
#[derive(Debug, Deserialize)]
pub struct CreateTodo {
    pub title: String,
}

/// 更新 Todo 的请求体
#[derive(Debug, Deserialize)]
pub struct UpdateTodo {
    pub title: Option<String>,
    pub completed: Option<bool>,
}

/// 分页参数
#[derive(Debug, Deserialize)]
pub struct Pagination {
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

// 对外保留不带时区的本地日期时间字符串，避免 time 默认的元组编码。
time::serde::format_description!(
    datetime,
    PrimitiveDateTime,
    "[year]-[month]-[day]T[hour]:[minute]:[second][optional [.[subsecond]]]"
);

pub fn now_local() -> PrimitiveDateTime {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    PrimitiveDateTime::new(now.date(), now.time())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_dates_are_local_iso_strings() {
        let todo: Todo = serde_json::from_value(serde_json::json!({
            "id":"1", "title":"task", "completed":false,
            "created_at":"2026-01-02T03:04:05",
            "updated_at":"2026-01-02T03:04:05.123456789"
        }))
        .unwrap();
        let json = serde_json::to_value(&todo).unwrap();
        assert!(
            json["created_at"]
                .as_str()
                .unwrap()
                .starts_with("2026-01-02T03:04:05")
        );
        assert_eq!(json["updated_at"], "2026-01-02T03:04:05.123456789");
        assert_eq!(
            serde_json::from_value::<Todo>(json).unwrap().created_at,
            todo.created_at
        );
    }
}
