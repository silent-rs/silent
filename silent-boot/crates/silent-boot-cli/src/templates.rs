//! 脚手架的模板文件，编译时嵌进工具。
//!
//! 占位符写成 `{{ name }}`，由 [`crate::new::render`] 替换。模板里只有占位符，没有条件和循环：
//! 需要按选项变化的内容（比如依赖的写法）在 Rust 里算好再传进来。

/// 一个模板文件。`path` 相对于应用的根目录。
pub(crate) struct Template {
    pub(crate) path: &'static str,
    pub(crate) body: &'static str,
}

/// 生成一个应用要写的全部文件。
pub(crate) fn app() -> Vec<Template> {
    let files: Vec<(&'static str, &'static str)> = vec![
        ("Cargo.toml", include_str!("../templates/app/Cargo.toml")),
        ("Makefile", include_str!("../templates/app/Makefile")),
        ("README.md", include_str!("../templates/app/README.md")),
        ("AGENTS.md", include_str!("../templates/app/AGENTS.md")),
        (
            "rustfmt.toml",
            include_str!("../templates/app/rustfmt.toml"),
        ),
        (".gitignore", include_str!("../templates/app/.gitignore")),
        (
            "silent-boot.toml",
            include_str!("../templates/app/silent-boot.toml"),
        ),
        (
            "config/app.toml",
            include_str!("../templates/app/config/app.toml.template"),
        ),
        (
            "migration/Cargo.toml",
            include_str!("../templates/app/migration/Cargo.toml"),
        ),
        (
            "migration/src/lib.rs",
            include_str!("../templates/app/migration/src/lib.rs"),
        ),
        (
            "migration/src/m20261126_000001_create_article.rs",
            include_str!("../templates/app/migration/src/m20261126_000001_create_article.rs"),
        ),
        (
            "entity/Cargo.toml",
            include_str!("../templates/app/entity/Cargo.toml"),
        ),
        (
            "entity/src/lib.rs",
            include_str!("../templates/app/entity/src/lib.rs"),
        ),
        (
            "entity/src/prelude.rs",
            include_str!("../templates/app/entity/src/prelude.rs"),
        ),
        (
            "entity/src/article.rs",
            include_str!("../templates/app/entity/src/article.rs"),
        ),
        ("src/lib.rs", include_str!("../templates/app/src/lib.rs")),
        ("src/main.rs", include_str!("../templates/app/src/main.rs")),
        ("src/app.rs", include_str!("../templates/app/src/app.rs")),
        (
            "src/api/mod.rs",
            include_str!("../templates/app/src/api/mod.rs"),
        ),
        (
            "src/api/article.rs",
            include_str!("../templates/app/src/api/article.rs"),
        ),
        (
            "src/dto/mod.rs",
            include_str!("../templates/app/src/dto/mod.rs"),
        ),
        (
            "src/dto/article.rs",
            include_str!("../templates/app/src/dto/article.rs"),
        ),
        (
            "src/services/mod.rs",
            include_str!("../templates/app/src/services/mod.rs"),
        ),
        (
            "src/services/article.rs",
            include_str!("../templates/app/src/services/article.rs"),
        ),
        ("web/.gitignore", include_str!("../templates/app/web/.gitignore")),
        ("web/package.json", include_str!("../templates/app/web/package.json")),
        ("web/vite.config.ts", include_str!("../templates/app/web/vite.config.ts")),
        ("web/tsconfig.json", include_str!("../templates/app/web/tsconfig.json")),
        (
            "web/tsconfig.app.json",
            include_str!("../templates/app/web/tsconfig.app.json"),
        ),
        (
            "web/tsconfig.node.json",
            include_str!("../templates/app/web/tsconfig.node.json"),
        ),
        ("web/index.html", include_str!("../templates/app/web/index.html")),
        (
            "web/tailwind.config.js",
            include_str!("../templates/app/web/tailwind.config.js"),
        ),
        (
            "web/postcss.config.js",
            include_str!("../templates/app/web/postcss.config.js"),
        ),
        ("web/src/main.ts", include_str!("../templates/app/web/src/main.ts")),
        ("web/src/App.vue", include_str!("../templates/app/web/src/App.vue")),
        (
            "web/src/style.css",
            include_str!("../templates/app/web/src/style.css"),
        ),
        (
            "web/src/vite-env.d.ts",
            include_str!("../templates/app/web/src/vite-env.d.ts"),
        ),
        (
            "web/src/api/types.ts",
            include_str!("../templates/app/web/src/api/types.ts"),
        ),
        (
            "web/src/api/request.ts",
            include_str!("../templates/app/web/src/api/request.ts"),
        ),
        (
            "web/src/api/index.ts",
            include_str!("../templates/app/web/src/api/index.ts"),
        ),
        (
            "web/src/stores/auth.ts",
            include_str!("../templates/app/web/src/stores/auth.ts"),
        ),
        (
            "web/src/router/index.ts",
            include_str!("../templates/app/web/src/router/index.ts"),
        ),
        (
            "web/src/layouts/MainLayout.vue",
            include_str!("../templates/app/web/src/layouts/MainLayout.vue"),
        ),
        (
            "web/src/views/LoginView.vue",
            include_str!("../templates/app/web/src/views/LoginView.vue"),
        ),
        (
            "web/src/views/HomeView.vue",
            include_str!("../templates/app/web/src/views/HomeView.vue"),
        ),
        (
            "web/src/views/system/UserView.vue",
            include_str!("../templates/app/web/src/views/system/UserView.vue"),
        ),
        (
            "web/src/views/system/RoleView.vue",
            include_str!("../templates/app/web/src/views/system/RoleView.vue"),
        ),
        (
            "web/src/views/system/MenuView.vue",
            include_str!("../templates/app/web/src/views/system/MenuView.vue"),
        ),
        (
            "web/src/views/system/GroupView.vue",
            include_str!("../templates/app/web/src/views/system/GroupView.vue"),
        ),
        (
            "web/dist/index.html",
            include_str!("../templates/app/web/dist/index.html"),
        ),
        (
            "web/dist/assets/index-BixFWx9y.js",
            include_str!("../templates/app/web/dist/assets/index-BixFWx9y.js"),
        ),
        (
            "web/dist/assets/index-SrnXh_ck.css",
            include_str!("../templates/app/web/dist/assets/index-SrnXh_ck.css"),
        ),
        (
            "web/dist/assets/useMutation-f-GoR7qa.js",
            include_str!("../templates/app/web/dist/assets/useMutation-f-GoR7qa.js"),
        ),
        (
            "web/dist/assets/LoginView-7CGcFFgl.js",
            include_str!("../templates/app/web/dist/assets/LoginView-7CGcFFgl.js"),
        ),
        (
            "web/dist/assets/HomeView-BZbCkahf.js",
            include_str!("../templates/app/web/dist/assets/HomeView-BZbCkahf.js"),
        ),
        (
            "web/dist/assets/MainLayout-CEJmMkxL.js",
            include_str!("../templates/app/web/dist/assets/MainLayout-CEJmMkxL.js"),
        ),
        (
            "web/dist/assets/UserView-DfXGNV3p.js",
            include_str!("../templates/app/web/dist/assets/UserView-DfXGNV3p.js"),
        ),
        (
            "web/dist/assets/RoleView-BllcZOgY.js",
            include_str!("../templates/app/web/dist/assets/RoleView-BllcZOgY.js"),
        ),
        (
            "web/dist/assets/MenuView-CD90Rydu.js",
            include_str!("../templates/app/web/dist/assets/MenuView-CD90Rydu.js"),
        ),
        (
            "web/dist/assets/GroupView-HrmN2fnc.js",
            include_str!("../templates/app/web/dist/assets/GroupView-HrmN2fnc.js"),
        ),
        (
            "tests/api.rs",
            include_str!("../templates/app/tests/api.rs"),
        ),
    ];
    files
        .into_iter()
        .map(|(path, body)| Template { path, body })
        .collect()
}
