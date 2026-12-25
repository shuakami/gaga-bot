use serde::Deserialize;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

/// 开放平台错误体：`{"message": "...", "code": 40034105, "err_code": 40034105, "trace_id": "..."}`。
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ApiError {
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub code: i64,
    #[serde(default)]
    pub err_code: i64,
    #[serde(default)]
    pub trace_id: String,
}

impl ApiError {
    /// 主动消息发送失败，无权限（群未开机器人主动消息）。
    pub const NO_PROACTIVE_PERMISSION: i64 = 40034105;
    /// 主动消息超过频控限制。
    pub const PROACTIVE_RATE_LIMITED: i64 = 40034100;
    /// 主动消息超过每日上限。
    pub const PROACTIVE_DAILY_LIMIT: i64 = 40034106;
    /// token 失效 / 鉴权失败。
    pub const UNAUTHORIZED: i64 = 11244;

    pub fn business_code(&self) -> i64 {
        if self.err_code != 0 {
            self.err_code
        } else {
            self.code
        }
    }
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),

    #[error("api {status} code={} msg={} trace={}", .body.business_code(), .body.message, .body.trace_id)]
    Api { status: u16, body: ApiError },

    #[error("json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("websocket: {0}")]
    Ws(#[from] Box<tokio_tungstenite::tungstenite::Error>),

    #[error("gateway: {0}")]
    Gateway(String),

    #[error("gateway closed: code={code:?} reason={reason}")]
    GatewayClosed { code: Option<u16>, reason: String },

    #[error("invalid session, must re-identify")]
    InvalidSession,

    #[error("rate limited locally: {0}")]
    RateLimited(&'static str),

    #[error("{0}")]
    Other(String),
}

impl From<tokio_tungstenite::tungstenite::Error> for Error {
    fn from(e: tokio_tungstenite::tungstenite::Error) -> Self {
        Error::Ws(Box::new(e))
    }
}

impl Error {
    pub fn api(&self) -> Option<&ApiError> {
        match self {
            Error::Api { body, .. } => Some(body),
            _ => None,
        }
    }

    pub fn is_no_permission(&self) -> bool {
        self.api().is_some_and(|e| e.business_code() == ApiError::NO_PROACTIVE_PERMISSION)
    }

    pub fn is_rate_limited(&self) -> bool {
        matches!(self, Error::RateLimited(_))
            || self.api().is_some_and(|e| {
                e.business_code() == ApiError::PROACTIVE_RATE_LIMITED || e.business_code() == ApiError::PROACTIVE_DAILY_LIMIT
            })
            || matches!(self, Error::Api { status: 429, .. })
    }

    pub fn is_unauthorized(&self) -> bool {
        matches!(self, Error::Api { status: 401, .. }) || self.api().is_some_and(|e| e.business_code() == ApiError::UNAUTHORIZED)
    }

    /// 是否值得重试（网络抖动、5xx、429）。
    pub fn is_retryable(&self) -> bool {
        match self {
            Error::Http(e) => e.is_timeout() || e.is_connect() || e.is_request(),
            Error::Api { status, .. } => *status == 429 || *status >= 500,
            _ => false,
        }
    }
}
