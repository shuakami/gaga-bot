//! 带鉴权的 HTTP 客户端。

use crate::auth::TokenManager;
use crate::error::{ApiError, Error, Result};
use crate::{AppId, API_BASE};
use reqwest::Method;
use secrecy::SecretString;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::time::Duration;

const MAX_RETRIES: u32 = 3;

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: String,
    tokens: TokenManager,
}

impl Client {
    pub fn new(app_id: AppId, client_secret: SecretString) -> Result<Self> {
        Self::with_base(app_id, client_secret, API_BASE)
    }

    pub fn with_base(app_id: AppId, client_secret: SecretString, base: &str) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("qqbot-rs/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .build()?;
        let base = base.trim_end_matches('/').to_owned();
        let tokens = TokenManager::with_base(app_id, client_secret, http.clone(), &base);
        Ok(Self { http, base, tokens })
    }

    pub fn tokens(&self) -> &TokenManager {
        &self.tokens
    }

    pub fn app_id(&self) -> &AppId {
        self.tokens.app_id()
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.request(Method::GET, path, None::<&()>).await
    }

    pub async fn post<B: Serialize + ?Sized, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T> {
        self.request(Method::POST, path, Some(body)).await
    }

    pub async fn put<B: Serialize + ?Sized, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T> {
        self.request(Method::PUT, path, Some(body)).await
    }

    /// 不带鉴权的裸客户端（分片上传的预签名 URL 用）。
    pub fn raw(&self) -> &reqwest::Client {
        &self.http
    }

    pub async fn delete(&self, path: &str) -> Result<()> {
        let _: serde_json::Value = self.request(Method::DELETE, path, None::<&()>).await?;
        Ok(())
    }

    /// 发请求；401 刷 token 重试一次，429 / 5xx / 网络错误指数退避重试。
    pub async fn request<B: Serialize + ?Sized, T: DeserializeOwned>(&self, method: Method, path: &str, body: Option<&B>) -> Result<T> {
        let url = format!("{}{}", self.base, path);
        let mut attempt = 0u32;
        let mut refreshed = false;
        loop {
            let auth = self.tokens.authorization().await?;
            let mut req = self.http.request(method.clone(), &url).header("Authorization", auth);
            if let Some(b) = body {
                req = req.json(b);
            }
            let out = match req.send().await {
                Ok(resp) => Self::parse(resp).await,
                Err(e) => Err(Error::Http(e)),
            };
            match out {
                Ok(v) => return Ok(v),
                Err(e) if e.is_unauthorized() && !refreshed => {
                    tracing::warn!("401, refreshing access token");
                    self.tokens.invalidate().await;
                    refreshed = true;
                }
                Err(e) if e.is_retryable() && attempt < MAX_RETRIES => {
                    attempt += 1;
                    let wait = Duration::from_millis(400 * 2u64.pow(attempt));
                    tracing::warn!(%e, attempt, ?wait, "request failed, retrying");
                    tokio::time::sleep(wait).await;
                }
                Err(e) => return Err(e),
            }
        }
    }

    async fn parse<T: DeserializeOwned>(resp: reqwest::Response) -> Result<T> {
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            let body: ApiError = serde_json::from_str(&text)
                .unwrap_or_else(|_| ApiError { message: text.chars().take(200).collect(), ..Default::default() });
            return Err(Error::Api { status: status.as_u16(), body });
        }
        if text.trim().is_empty() {
            return Ok(serde_json::from_str("null")?);
        }
        Ok(serde_json::from_str(&text)?)
    }
}
