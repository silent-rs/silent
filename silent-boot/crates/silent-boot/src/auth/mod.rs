//! 认证与 RBAC。见 `docs/design.md` §7。
//!
//! - [`token`]：不透明令牌（签发、校验、滑动续期、刷新轮换、撤销），只存 SHA-256 哈希；
//! - [`service`]：登录（argon2 + 失败锁定）、刷新、登出、权限快照、引导管理员、真实 IP；
//! - [`user`]：[`CurrentUser`]，认证中间件写入请求扩展，handler 用 `user.require("模块:资源:动作")` 鉴权；
//! - [`middleware`]：[`Auth`] 中间件，解析令牌、默认拒绝 `/api/*`、按 `rbac_version` 失效缓存；
//! - [`session`]：登录态 Session（saysion），令牌对存服务端 Session，浏览器只带 Session Cookie；
//! - [`admin`]：管理接口（用户/角色/菜单/部门 CRUD 与授权，`/api/system/*`）；
//! - [`http`]：登录、刷新、登出、当前用户接口（`/api/auth/*`）；
//! - [`oidc`]：OIDC client（授权码 + PKCE），回调后签发本站令牌（`oidc` feature）；
//! - [`entity`]：`sys_*` 系统表实体，由框架迁移创建。
//!
//! 启用方式：`[auth] enabled = true` 且编译时带 `auth` feature。
//! 没启用时框架不挂认证中间件、`/api/*` 保持开放（M1 行为）。
pub mod admin;
pub mod entity;
pub mod http;
pub mod middleware;
#[cfg(feature = "oidc")]
pub mod oidc;
#[cfg(feature = "oidc")]
pub mod oidc_http;
pub mod service;
pub mod session;
pub mod token;
pub mod user;

pub use middleware::Auth;
#[cfg(feature = "oidc")]
pub use oidc::OidcClient;
pub use service::{AuthService, JobPatch, LoginOutcome, NewJob, RequestContext};
pub use token::{TokenPair, TokenService};
pub use user::CurrentUser;
