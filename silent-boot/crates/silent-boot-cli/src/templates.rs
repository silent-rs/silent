//! 脚手架的模板文件，编译时嵌进工具。
//!
//! 登记列表由 `build.rs` 在编译时扫描 `templates/app/` 目录自动生成
//! （见 `OUT_DIR/templates_gen.rs`）：新增/删除模板文件只需放进目录，
//! 不再手工维护文件名（前端重建产生新 hash 时尤其容易漏登记）。
//!
//! 占位符写成 `{{ name }}`，由 [`crate::new::render`] 替换。模板里只有占位符，没有条件和循环：
//! 需要按选项变化的内容（比如依赖的写法）在 Rust 里算好再传进来。
include!(concat!(env!("OUT_DIR"), "/templates_gen.rs"));

/// 一个模板文件。`path` 相对于应用的根目录。
pub(crate) struct Template {
    pub(crate) path: &'static str,
    pub(crate) body: &'static str,
}

/// 生成一个应用要写的全部文件。
pub(crate) fn app() -> Vec<Template> {
    APP_TEMPLATES
        .iter()
        .map(|(path, body)| Template { path, body })
        .collect()
}
