# 三阶段构建：前端 → Rust（musl 静态）→ distroless 非 root。
# 版本取自 workspace 的 Cargo.toml（rust-version 1.95，edition 2024）。
# 构建：docker build -t {{ name }} .
# 迁移 Job（先迁移后滚动）：docker run --rm {{ name }} migrate up
#
# 前端：模板自带预构建的 web/dist（rust-embed 编进二进制）。改了前端源码时
# 先在本地 yarn build 生成新 dist 再构建镜像；要让镜像内重建前端，
# 保持下面前端阶段的 yarn build（需要能访问 npm registry），失败时沿用预构建产物。

# ---- 阶段 1：前端 ----
FROM node:22-alpine AS web
WORKDIR /web
COPY web/ ./
RUN corepack enable && yarn install --non-interactive && yarn build || true

# ---- 阶段 2：Rust ----
FROM rust:1.95 AS build
RUN apt-get update && apt-get install -y --no-install-recommends musl-tools \
    && rustup target add x86_64-unknown-linux-musl
WORKDIR /app
COPY . .
COPY --from=web /web/dist ./web/dist
RUN cargo build --release --target x86_64-unknown-linux-musl \
    && mkdir -p /app/data \
    && chown -R 65532:65532 /app/data \
    && cp target/x86_64-unknown-linux-musl/release/{{ crate }} /app/app

# ---- 阶段 3：运行时 ----
FROM gcr.io/distroless/static-debian12:nonroot
WORKDIR /app
COPY --from=build /app/app ./app
COPY config ./config
# 数据目录属主是 distroless nonroot（uid 65532），应用以该用户运行才能写 SQLite 文件。
COPY --from=build --chown=65532:65532 /app/data ./data
EXPOSE 8080
ENTRYPOINT ["./app"]
