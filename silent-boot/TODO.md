# TODO

## M0 验证与定稿（已完成）

验证项全部有结论，实测发现 F1–F15 在 `docs/m0-verification.md`。

## M1 核心底座（已开草稿 PR，等 CI）

完成标准见 `PLAN.md` §5，逐条对照和实测发现 F16–F30 在 `docs/m1-verification.md`。

分支：`feature/fullstack-framework`，从 `main`（d7fadde）迁出，已推送，评审在草稿 PR 里进行。

### 已完成

- [x] 启动器 `App` / `AppBuilder`：读配置、连库、装配中间件和系统路由、挂业务路由、优雅关停；`silent_boot::run` 是应用的唯一入口
- [x] 约定配置 `config/app.toml`（加环境专属文件）和 `APP__` 前缀的环境变量；取值校验，不认识的键报错
- [x] `/healthz`、`/readyz`（有待执行的迁移或数据库连不上才未就绪）
- [x] 统一响应与错误：`Envelope`、`AppError`、`AppResult`；`TraceId`、`ErrorHandler` 两个中间件，提取器的拒绝响应和 panic 都进包络（F1）
- [x] SeaORM 接入：`DbRegistry` 的命名连接、连接池参数、SQLite 地址自动建目录；分页 `Page`、`PageQuery`、`PageResult`、`paginate`
- [x] 带校验的提取器 `ValidatedJson`、`ValidatedQuery`
- [x] 前端静态资源与 SPA 兜底；`base_path`
- [x] OpenAPI：`openapi` feature，挂载 Swagger UI，`Envelope`、`PageResult` 可以直接写进文档
- [x] `dev` 和启动器打通：`--migrate`、待执行迁移的提示、页面脚本自动注入；构建没过时上一次的版本接着运行（F29）
- [x] 脚手架 `new`：迁移 crate、实体 crate、分层的示例模块、接口测试、配置、Makefile、README、AGENTS.md；示例应用（不提交进仓库，本地用 `new` 生成，见 docs/demo.md）
- [x] `migrate lint`、`baseline`、`repair`
- [x] `healthcheck` 子命令
- [x] 全局工具把 `migrate`、`generate`、`healthcheck` 转发给应用：`silent-boot migrate up`、`silent-boot generate entity` 都能在应用目录里直接用
- [x] `migrate down --steps N`：只回退应用迁移、只在开发环境可用；没写 `down` 的迁移回退时报错，记录不变
- [x] `dev` 的分栏面板：左边重启、执行迁移、回退迁移、迁移状态，右边日志；`--plain` 换回直接打印
- [x] `mysql`、`postgres` feature：能编译
- [x] 迁移对账容得下更新的数据库；执行锁显式释放；"旧版本建库后升级"和"两个进程同时迁移"的测试
- [x] `generate module` 的第一步：按表生成 dto、service、api 并登记
- [x] MSRV 1.94 下整个嵌套 workspace 和示例应用都能 `cargo check`
- [x] 草稿 PR #236 在 GitHub 上跑过 CI：`check`、`msrv`、`example`，加上仓库原有的 `build-rust` 和 CodeQL，全部通过

### 待办

- [ ] 你看过一遍之后把草稿 PR 转为正式（`gh pr ready 236`）
- [ ] CI 偶发卡住（F28）：`check` 作业里的一个转发测试有一次挂了 15 分钟以上，取消后重跑通过，根因没有定位。
      要不要按 F28 里的三个可选处理加固，等你定

## 用户还没定的事

- [ ] PLAN.md 的 D15："待执行迁移"按"这个版本里有、跟踪表里还没有"算，待你确认
- [ ] `deny.toml` 是否忽略 RUSTSEC-2026-0543（chrono unmaintained）。现在提交时用 `SKIP=cargo-deny` 跳过这一个钩子，其余钩子照常
- [ ] M1 之后是否把 silent-boot 拆成独立仓库（PLAN.md 的 D1）

## M1 留到后面的小项

- [ ] `migrate fresh / refresh / reset`（只在开发环境可用；`down` 已经做了）
- [ ] 所有子命令的 `--json` 输出（现在只有 `migrate status`）
- [ ] 命名连接的迁移目录和 `--db <name>`
- [ ] Silent 的 `Logger` 中间件的 `peer` 只读 `x-real-ip`，没有就是 `-`；框架自己的访问日志里补上 TCP 对端和可信代理解析（配合 M2 的 `trusted_proxies`）
- [x] `AppConfig` 里加 `auth`、`rbac` 段（M2 已完成；`config_center` 随 M4）

## M2 认证与 RBAC（已完成，分支 `feature/m2-auth-rbac`，叠加在 M1 的草稿 PR 之上）
完成标准见 `PLAN.md` §5。逐条对照：
1. [x] 系统表的框架迁移：`sys_user`、`sys_role`、`sys_menu`、`sys_dept`、`sys_dict_type/data`、`sys_config`、`sys_operation_log`、`sys_login_log`、`sys_job/log`、`sys_user_token`、`sys_user_identity`、`rbac_version`（设计 §7.1、§7.5）
2. [x] 不透明令牌：签发、校验（滑动续期）、刷新轮换、登出、撤销，SHA-256 哈希存储（D3）
3. [x] 登录接口：argon2 校验、失败次数锁定、登录日志；首次启动引导默认管理员（随机密码只打印一次）
4. [x] `CurrentUser` 提取器、认证中间件（默认拒绝 `/api/*`）、`user.require("模块:资源:动作")`
5. [x] `trusted_proxies` 配置和真实 IP 解析（只采信可信代理的转发头）
6. [x] 配置里的 `auth`、`rbac` 段（含 `[auth.oidc]`）
7. [x] 双节点下角色变更 5 秒内生效（`rbac_version` 轮询 + 短 TTL 缓存）
8. [x] 管理前端基座：Vue 3 + Vite + shadcn 风格（Tailwind CSS 变量）、登录页（密码 + OIDC 入口）、主布局、动态菜单（`sys_menu` 组树，空时回退内置菜单）、系统管理四页（用户/角色/菜单/组，含新建/编辑/删除/分配弹窗）；请求层带 Session Cookie、401 用 refresh 重试一次；Vite 开发服务器代理 `/api`（D5）。源码在脚手架模板 `crates/silent-boot-cli/templates/app/web/`，构建产物 `web/dist/` 由 rust-embed 嵌入
9. [x] 集成测试：错误密码、锁定、过期、撤销、401 与 403；多副本令牌互通、版本失效；OIDC mock IdP 全流程
10. [x] OIDC client（`oidc` feature）：授权码 + PKCE、发现文档缓存、ID Token 验签、自动建用户
11. [x] 系统数据管理：字典类型/数据、参数的 CRUD，操作日志与登录日志查询，在线用户列表与强制下线（权限码 `system:dict:*`、`system:config:*`、`system:log:list`、`system:online:*`）；前端新增字典、参数、日志、在线用户四页
    - 注：参数管理页面/接口已暂时去除（业务性太强，需要时再恢复）；菜单管理已恢复（页面 + 写接口），分配弹窗优化为树形渲染 + 搜索 + 父子联动 + 打开回显已选
12. [x] 通用数据管理（`data-admin` feature）：按库结构对业务表动态增删改查（`/api/data/*`，权限码 `system:data:*`），表结构由 sea-schema 发现、数据操作由 sea-query 动态语句执行；排除迁移跟踪表与全部系统表（用户/角色/组/日志等已有专用页）；有 `deleted_at` 列时软删除，审计列服务端写入；前端新增数据管理页（表列表 → 行列表 → 编辑弹窗）；表/列中文名来自数据库注释（迁移用 `commented_column`/`commented_table` helper：MySQL 写真实 COMMENT，SQLite/PostgreSQL 写 `-- 注释` 进建表 SQL 后解析读回），无注释回退字段名
13. [x] JWT 访问令牌（`jwt` feature）：`[auth.jwt]` 配置（secret/issuer/audience），启用后 access token 签发为 JWT（HS256），refresh 仍用不透明令牌存库轮换；中间件先本地验签再查库确认未撤销（强制下线立即生效）；适合 App 等没有 Cookie 的客户端用 Bearer JWT 调用
14. [x] 统一认证路径：Web Session 改签名 Cookie 存储（`SignedCookieStore`，HMAC 签名，密钥 `auth.session_secret`，未配时复用 JWT secret 或随机生成），中间件三条来源（Session user_id / JWT sub / 不透明令牌）汇聚到同一份权限快照，前两条不查令牌表；Session 与 JWT 都带 `rbac_version`，强制下线/重置密码递增版本后旧凭证立即失效

## M3 代码生成（CLI）（已完成，分支 `feature/m3-codegen`，叠加在 M2 之上）
完成标准见 `PLAN.md` §5。逐条对照：
1. [x] `generate module` 生成代码带权限声明：每个 handler 加 `CurrentUser` 参数和首行 `user.require("<module>:<action>")`，写操作传 `&user.user_id` 给 service，审计字段写真实用户 ID
2. [x] `generate module` 生成菜单 SQL（`menu-<module>.sql`：目录+菜单+按钮行，权限码与 handler 对齐）和前端页面（`web/src/views/<Module>View.vue`：表格+搜索+新建/编辑弹窗+删除）
3. [x] `migrate generate --table <name>`：按表名生成 `create_<table>` 迁移骨架（主键 + 审计列 + `down` 删表，业务列留 TODO 占位），表名校验为合法 snake_case
4. [x] `silent-boot check` 机检：dto 禁 `ActiveModel`、service 禁 HTTP 类型、api 禁 `Entity::`、业务 handler 必须有 `require` 声明（文件带 `// silent-boot: no-permission` 标记跳过）；有问题退出码 1
5. [x] 模板可覆盖：生成器模板抽为 tera 文件（`src/cli/templates/*.tera`，编译进 crate），`--templates <dir>` 时同名文件覆盖内置模板
6. [x] 对示例库 10 张表生成后 `cargo check` 通过；重复生成不破坏手改内容（本地验收：article + product + category/tag/order_item/customer/supplier/warehouse/shipment/review 共 10 张业务表走完 `migrate generate --table` → `migrate up` → `generate entity` → `generate module`，`cargo check`/`clippy` 干净，`silent-boot check` 33 文件无问题，重复生成全部 kept；验收产物未提交进仓库，demo 改为本地用 CLI 生成验证（见 docs/demo.md），CI 的 example 作业现场生成再验证）
7. [x] "文章管理"从建表到联调端到端通过（本地验收：登录后 POST/GET/PUT/DELETE /api/articles 与 /api/products 均实测通过，审计字段写真实用户 ID，软删除后列表不返回）
## M4 配置中心与开发体验（已完成，分支 `feature/m4-config-center`，PR #244 已合并到 `feature/fullstack-framework`）
完成标准见 `PLAN.md` §5。逐条对照：
1. [x] 配置分层合并优先级单测：默认值 < 文件 < 环境变量 < 远端快照（config 模块单测 + config_center 测试）
2. [x] 配置中心 Provider 抽象与多实现：`none`（默认）/ `builtin`（数据库快照，带版本与发布记录）/ `file`（本地文件监听）/ `http`（HTTP 拉取，对接任意配置服务）；etcd/Nacos 原生客户端留待后续按需加
3. [x] 热更新：轮询版本号（默认 2 秒）→ 拉全量 → 反序列化 + 校验 → `ArcSwap` 原子替换；非法配置保留旧值并告警；`server`/`database` 等不可热更新项变化时提示需重启
4. [x] 本地缓存兜底：远端不可达时用 `config/.config-cache.toml` 启动
5. [x] 参数管理恢复：接口（`system:config:*`）+ 前端页面（ConfigView）
6. [x] 配置中心管理接口与页面：状态查询、发布快照、按版本回滚（`system:config-center:*`，ConfigCenterView）
7. [x] OpenAPI → TS 类型同步：`generate openapi-types` 从运行服务拉 openapi.json 并调用 openapi-typescript 生成 schema.d.ts
8. [ ] 模板热更新（`Tera::full_reload`）：设计列在 M4，优先级最低，待做
> 注：M4 后期按用户意见改为「配置不落库」：删除 DB 快照表与发布/回滚接口，改为文件/环境变量为配置源 + `bin reload`（SIGHUP）重读 + 失败自愈重试（`30374e9`）。上文第 2/3/4/6 项的 builtin 快照、轮询热更新、本地缓存、发布回滚已废弃，以 `config_center.rs` 现行实现为准。

## M5 分布式部署与可观测性（进行中，分支 `feature/m5-distributed`，叠加在 M4 之上）
完成标准见 `PLAN.md` §5。设计依据 `docs/design.md` §9。逐条对照：
1. [x] 任务调度与互斥：框架层 cron 调度（`src/scheduler.rs`，不依赖 Silent scheduler 的私有 Storage），到点先抢 `sb_locks` 租约锁（锁名 `job:<id>`，复用 `db::lock` 并新增续租），抢到才执行并写 `sys_job_log`；`mutex=1` 全集群一次、`mutex=2` 每节点一次；执行期间定时续租，结束释放。双实例计数验证只执行一次（`tests/scheduler.rs`，V11）；管理接口 `/api/system/job` CRUD + 日志查询（`tests/job_admin.rs`）
2. [x] 实例标识统一：`[scheduler] instance` → `INSTANCE_ID` 环境变量 → 主机名 → `pid-<pid>`（`config::SchedulerConfig::instance_or_default`），调度锁 owner 与启动日志沿用同一取值；迁移锁的 `default_instance` 仍是独立实现（后续可统一）。指标标签随监控页补（第 7 项）
3. [x] 多副本验证：同进程双 `App` 实例共享同一数据库文件，端到端验证令牌互通、权限变更传播、cluster 任务只执行一次（`tests/replicas.rs`）
4. [x] 滚动发布演练：先迁移后滚动（迁移 Job 先行 → 逐副本替换）；`/readyz` 在待执行迁移时返回 503、旧副本在库比版本新时照常就绪（D15）；关停排空开关（`Readiness::mark_draining`，`App::serve` 收到 shutdown 时先置位再排空），SIGTERM 路径由 Silent `with_shutdown` 排空在途请求。演练测试 `tests/rolling.rs`；真实滚动重启 0 个 5xx 待部署产物（第 5/6 项）就绪后在 compose/kind 上实测
5. [x] 部署产物：脚手架模板补 `Dockerfile`（三阶段：前端 → musl 静态编译 → distroless nonroot，数据目录属主 uid 65532）与 `deploy/compose.yaml`（migrate 一次性服务先行、app 可 `--scale`、caddy 反代、健康检查用 `healthcheck` 子命令）。本地实测：镜像 20.3MB，容器 `/healthz` 200、前端首页正常、未迁移时 `/readyz` 503（符合先迁移后滚动的预期）
6. [x] K8s 清单：`deploy/k8s/`（Deployment 3 副本滚动、Service、Ingress、ConfigMap/Secret、探针、PVC、迁移 Job 先行）。kind 实测：迁移 Job 完成、3 副本就绪、`/healthz`/`/readyz` 均 200、前端首页正常。注意 SQLite + PVC 是单副本读写，多副本共享数据库需用 postgres/mysql 镜像并改连接串（清单注释已说明）
7. [x] 监控页：新增定时任务监控页（任务列表 + 执行日志，`JobView.vue`，权限码 `system:job:list`）；在线用户页已有。指标走 Silent `metrics`，实例标签带 `INSTANCE_ID`（调度器启动日志已带 instance，指标标签随 metrics 导出补）
8. [x] 已知限制写入文档：单机限流总额、WebSocket/SSE 跨副本、SQLite 不支持多副本共享写入（design.md §9.5 已补部署实测数据；模板 README 新增部署章节含 Docker/compose/K8s 用法与限制说明）
