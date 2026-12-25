//! `POST /app/getAppAccessToken`，token 约 7200s，到期前 60s 刷新。

use crate::{AppId, Error, Result, API_BASE};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

/// 官方建议提前刷新的余量。
const REFRESH_MARGIN: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct AccessToken {
    token: SecretString,
    expires_at: Instant,
}

impl AccessToken {
    pub fn expose(&self) -> &str {
        self.token.expose_secret()
    }
    pub fn expires_at(&self) -> Instant {
        self.expires_at
    }
    fn stale(&self) -> bool {
        Instant::now() + REFRESH_MARGIN >= self.expires_at
    }
}

#[derive(Deserialize)]
struct TokenResp {
    access_token: String,
    /// 官方返回的是字符串 "7200"，也兼容数字。
    #[serde(deserialize_with = "de_secs")]
    expires_in: u64,
}

fn de_secs<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum V {
        N(u64),
        S(String),
    }
    match V::deserialize(d)? {
        V::N(n) => Ok(n),
        V::S(s) => s.trim().parse().map_err(serde::de::Error::custom),
    }
}

/// 线程安全的 token 管理器；`Clone` 共享同一份缓存。
#[derive(Clone)]
pub struct TokenManager {
    inner: Arc<Inner>,
}

struct Inner {
    app_id: AppId,
    client_secret: SecretString,
    http: reqwest::Client,
    token_url: String,
    token: RwLock<Option<AccessToken>>,
}

impl TokenManager {
    pub fn new(app_id: AppId, client_secret: SecretString, http: reqwest::Client) -> Self {
        Self::with_base(app_id, client_secret, http, API_BASE)
    }

    pub fn with_base(app_id: AppId, client_secret: SecretString, http: reqwest::Client, base: &str) -> Self {
        Self {
            inner: Arc::new(Inner {
                app_id,
                client_secret,
                http,
                token_url: format!("{}/app/getAppAccessToken", base.trim_end_matches('/')),
                token: RwLock::new(None),
            }),
        }
    }

    pub fn app_id(&self) -> &AppId {
        &self.inner.app_id
    }

    /// 取一个有效 token；过期或临近过期则刷新（并发调用只刷一次）。
    pub async fn token(&self) -> Result<AccessToken> {
        if let Some(t) = self.inner.token.read().await.as_ref() {
            if !t.stale() {
                return Ok(t.clone());
            }
        }
        let mut w = self.inner.token.write().await;
        if let Some(t) = w.as_ref() {
            if !t.stale() {
                return Ok(t.clone());
            }
        }
        let fresh = self.fetch().await?;
        *w = Some(fresh.clone());
        Ok(fresh)
    }

    /// `Authorization` 头的值：`QQBot <token>`。
    pub async fn authorization(&self) -> Result<String> {
        Ok(format!("QQBot {}", self.token().await?.expose()))
    }

    /// 服务端说 token 无效时强制作废，下次取会重新拉。
    pub async fn invalidate(&self) {
        *self.inner.token.write().await = None;
    }

    async fn fetch(&self) -> Result<AccessToken> {
        let body = serde_json::json!({
            "appId": self.inner.app_id.as_str(),
            "clientSecret": self.inner.client_secret.expose_secret(),
        });
        let resp = self.inner.http.post(&self.inner.token_url).json(&body).send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            let body = serde_json::from_str(&text).unwrap_or_default();
            return Err(Error::Api { status: status.as_u16(), body });
        }
        let t: TokenResp = serde_json::from_str(&text)?;
        tracing::debug!(expires_in = t.expires_in, "access token refreshed");
        Ok(AccessToken {
            token: SecretString::from(t.access_token),
            expires_at: Instant::now() + Duration::from_secs(t.expires_in.max(REFRESH_MARGIN.as_secs() + 1)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_string_and_number_expires() {
        let a: TokenResp = serde_json::from_str(r#"{"access_token":"x","expires_in":"7200"}"#).unwrap();
        assert_eq!(a.expires_in, 7200);
        let b: TokenResp = serde_json::from_str(r#"{"access_token":"x","expires_in":7200}"#).unwrap();
        assert_eq!(b.expires_in, 7200);
    }

    #[test]
    fn stale_before_margin() {
        let t = AccessToken { token: SecretString::from("t".to_owned()), expires_at: Instant::now() + Duration::from_secs(30) };
        assert!(t.stale());
        let t = AccessToken { token: SecretString::from("t".to_owned()), expires_at: Instant::now() + Duration::from_secs(3000) };
        assert!(!t.stale());
    }
}
