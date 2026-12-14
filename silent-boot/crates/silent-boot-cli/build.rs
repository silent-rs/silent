//! 编译时扫描 `templates/app/` 目录，生成模板文件登记代码（`templates_gen.rs`）。
//!
//! 以前登记列表手工写在 `templates.rs` 里，前端每次重建产生新 hash 文件名都要改一遍，
//! 漏登记或重复登记都会让生成出来的应用缺文件（页面没样式）。改成自动发现后，
//! 新增/删除模板文件只需放进目录，cargo 会重新生成登记。
//!
//! 路径映射：模板路径去掉 `templates/app/` 前缀即生成路径，唯一例外是
//! `config/app.toml.template` 生成为 `config/app.toml`（模板文件本身不进 git，
//! 生成时才改名）。排序按路径字典序，保证生成代码稳定。
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let template_root = manifest_dir.join("templates/app");
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    collect(&template_root, &template_root, &mut files);
    // 模板文件增删时重新生成登记代码。
    println!("cargo:rerun-if-changed={}", template_root.display());

    let mut out = String::from("// 本文件由 build.rs 自动生成，不要手工编辑。\n");
    out.push_str("pub(crate) const APP_TEMPLATES: &[(&str, &str)] = &[\n");
    for (generated_path, source_path) in &files {
        out.push_str(&format!(
            "    ({generated_path:?}, include_str!({source_path:?})),\n",
            generated_path = generated_path,
            source_path = source_path.display().to_string(),
        ));
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out_dir.join("templates_gen.rs"), out).expect("write templates_gen.rs");
}

/// 递归收集模板文件：相对路径 → 源文件绝对路径。
fn collect(dir: &Path, root: &Path, out: &mut BTreeMap<String, PathBuf>) {
    let entries = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read template dir {}: {e}", dir.display()));
    let mut paths: Vec<PathBuf> = entries
        .map(|entry| entry.expect("template entry").path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect(&path, root, out);
        } else {
            let rel = path
                .strip_prefix(root)
                .expect("template under root")
                .to_string_lossy()
                .replace('\\', "/");
            // 唯一例外：config/app.toml.template 生成为 config/app.toml。
            let generated = if rel == "config/app.toml.template" {
                "config/app.toml".to_owned()
            } else {
                rel
            };
            out.insert(generated, path);
        }
    }
}
