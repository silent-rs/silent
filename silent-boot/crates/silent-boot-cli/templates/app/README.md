# {{ title }}

用 [silent-boot](https://github.com/silent-rs/silent) 生成的后台服务：Silent + SeaORM，迁移是数据库结构的唯一事实来源，
接口统一返回 `{ code, message, data, traceId }`，自带一个"文章"示例模块。

## 跑起来

```bash
cargo run -- migrate up      # 建库、建表（SQLite 文件在 data/app.db）
cargo run                    # 启动，http://127.0.0.1:8080
```

打开 http://127.0.0.1:8080/swagger 调试接口，http://127.0.0.1:8080 是一个调接口的占位页面。

改代码想自动重启：

```bash
cargo install silent-boot-cli    # 全局工具，只需要装一次
silent-boot dev --migrate
```
在终端里它是分栏面板：左边重启（`r`）、执行迁移（`m`）、回退一步迁移（`d`，按两次确认）、迁移状态（`s`），右边是日志；编译没过时上一次的版本接着跑。
加 `--plain` 换成直接打印日志。

装了全局工具之后，下面的命令都可以把 `cargo run --features codegen --` 换成 `silent-boot`：
`silent-boot migrate up`、`silent-boot migrate generate "create order"`、`silent-boot generate entity`。
它们在应用里执行的是同一份代码，参数原样交过去。

## 目录

| 路径 | 放什么 |
|---|---|
| `migration/` | 迁移。`cargo run -- migrate generate "create order"` 新增一条 |
| `entity/` | 实体，由 `cargo run --features codegen -- generate entity` 从库结构生成，不手改 |
| `src/dto/` | 入参、出参。入参做校验，不出现实体类型 |
| `src/services/` | 业务逻辑。入参是 dto，错误是 `AppError`，审计字段在这里写 |
| `src/api/` | 接口。取参数、调 service、返回包络；新模块在 `src/api/mod.rs` 里挂上 |
| `config/app.toml` | 配置。环境变量 `APP__` 前缀可以覆盖任意一项 |
| `web/dist/` | 前端构建产物，编进二进制；没命中的路径回退到 `index.html` |

## 加一个功能

1. `cargo run -- migrate generate "create order"`，在生成的文件里写建表语句，然后 `cargo run -- migrate up`；
2. `cargo run --features codegen -- generate entity`；
3. `cargo run --features codegen -- generate module --table <表>`：按表生成 dto、service、api 并自动登记，
   之后照着 `article` 按需修改；生成的代码归你所有，再生成不会覆盖（要覆盖加 `--force`）。

规则见 `AGENTS.md`。
## 部署
镜像三阶段构建（前端 → musl 静态编译 → distroless 非 root），前端产物编进二进制：
```bash
docker build -t {{ name }} .
docker run --rm {{ name }} migrate up   # 迁移 Job：先迁移，后起服务
```
### Docker Compose 多副本
```bash
docker compose run --rm migrate        # 先迁移（一次性）
docker compose up -d --scale app=3     # 再起 3 副本 + Caddy 反代
```
`deploy/compose.yaml` 里 app 的健康检查用应用自带的 `healthcheck` 子命令
（distroless 镜像里没有 curl）。数据在 `app-data` 卷里。
### Kubernetes
```bash
kubectl apply -f deploy/k8s/migrate-job.yaml
kubectl wait --for=condition=complete job/{{ name }}-migrate --timeout=300s
kubectl apply -f deploy/k8s/app.yaml
```
清单含 Deployment（3 副本滚动）、Service、Ingress、ConfigMap/Secret、PVC 与探针；
`/readyz` 在待执行迁移时返回 503，关停时先置未就绪再排空在途请求。
### 已知限制
- SQLite 不支持多副本共享写入：compose/K8s 默认的 SQLite + 卷只适合单副本。
  多副本部署请用 `--db postgres` 或 `--db mysql` 重新生成应用（镜像带对应 feature），
  并把连接串改到共享数据库（compose 的 `DATABASE_URL` 环境变量 / K8s 的 Secret）。
- Silent 的限流是单机令牌桶，多副本下总额约为单机限额乘以副本数；全局限流需要 Redis 方案（后置）。
- WebSocket 与 SSE 跨副本广播需要粘性会话或 pub/sub，首版只保证单副本场景。
- 定时任务多副本靠租约锁互斥（`mutex=1` 全集群一次）；任务处理函数在代码里注册，
  没注册的 handler 到点只记一条失败日志。
