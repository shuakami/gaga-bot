//! QQ 机器人开放平台 API v2 SDK（<https://bot.q.qq.com/wiki/develop/api-v2/>）。
//!
//! 只覆盖群 / 单聊机器人需要的部分：
//! - [`auth::TokenManager`]：`getAppAccessToken`，到期前自动刷新
//! - [`Client`]：带鉴权的 HTTP 客户端，错误码解析，429 / 5xx 退避重试
//! - [`gateway`]：WebSocket 网关，心跳、Resume、重连
//! - [`event`]：强类型事件
//! - [`api`]：群 / 单聊发消息、上传媒体、查群成员
//! - [`ratelimit`]：主动消息限频令牌桶
//!
//! 所有 OpenID 都是按 AppId 隔离的强类型（[`id`]），避免混用。

pub mod api;
pub mod auth;
pub mod error;
pub mod event;
pub mod gateway;
pub mod http;
pub mod id;
pub mod ratelimit;

pub use error::{ApiError, Error, Result};
pub use http::Client;
pub use id::{AppId, C2cOpenId, GroupOpenId, MemberOpenId, UnionOpenId};

/// 统一 OpenAPI 域名（2026-08 起）。
pub const API_BASE: &str = "https://api.bot.qq.com";
