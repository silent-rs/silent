# demo：本地生成与验证

仓库里**不提交** demo 应用。demo 是用 `silent-boot new` 从脚手架模板生成的，提交一份副本只会和模板漂移，还要额外维护“副本与模板逐字一致”的检查。需要验证时在本地按下面的步骤生成，验证通过后再决定是否把生成结果作为真实示例提交。

## 生成 demo

在仓库根目录执行（相对路径按 demo 所在位置计算，所以要在 `silent-boot/examples/` 下生成）：

```bash
cd silent-boot/examples
cargo run -q -p silent-boot-cli -- new demo \
  --path-framework ../crates/silent-boot \
  --path-silent ../../silent
cd demo
```

生成结果是一个完整应用：`src/`（api/dto/services 分层 + 文章示例模块）、`migration/`、`entity/`、`web/`（管理前端源码与 `dist` 构建产物）、`config/app.toml`、`tests/api.rs`。

## 本地验证

```bash
cargo run -q -- migrate up                       # 建库、建表（框架迁移 + 应用迁移）
cargo run -q --features codegen -- generate entity --dry-run   # 实体应与库结构一致，无 would change
cargo clippy --all-targets -- -D warnings        # 生成代码 lint 干净
cargo nextest run                                # 接口测试（4 个）
cargo run -q -- check                            # 分层规范与权限声明机检
cargo run -q                                     # 启动服务：http://127.0.0.1:8080
```

注意：`migrate`、`generate`、`check` 等子命令靠当前目录向上找 `silent-boot.toml` 定位应用根目录，所以要在 demo 目录（或其子目录）里执行；用 `--manifest-path` 从仓库根运行会找不到应用，`check` 会直接报错。

## CI 怎么验证

CI 的 `example` 作业不再依赖已提交的 demo，而是在作业里现场生成：

1. `cargo run -p silent-boot-cli -- new demo --path-framework ... --path-silent ...` 生成到 `examples/demo`
2. `cargo clippy`、`cargo nextest run` 跑生成应用的 lint 与接口测试
3. `migrate up` + `generate entity --dry-run`，确认实体与库结构一致

这样模板腐化会在 CI 里立刻暴露，同时仓库里不留一份需要同步的副本。

## 什么时候把 demo 提交进仓库

本地验证通过、需要给评审者一个可直接运行的真实示例时，再把生成结果提交：

1. 按上面的命令生成 `silent-boot/examples/demo`
2. 跑完上面的本地验证（clippy、测试、check、实体一致性）
3. 把 `examples/demo` 加入版本控制，并在 PR 说明里附上生成命令和验证结果

在那之前，`silent-boot/.gitignore` 已忽略 `/demo/` 和 `/examples/`，本地生成不会误提交。
