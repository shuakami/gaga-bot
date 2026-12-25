use crate::config::Config;
use crate::db::Db;
use crate::render::Renderer;
use anyhow::Result;
use chrono_tz::Tz;
use qqbot::ratelimit::RateLimiter;
use qqbot::{AppId, Client};
use std::sync::Arc;

pub struct App {
    pub cfg: Config,
    pub db: Db,
    pub qq: Client,
    pub render: Renderer,
    pub limiter: RateLimiter,
    pub tz: Tz,
}

pub type SharedApp = Arc<App>;

impl App {
    pub async fn build(cfg: Config) -> Result<SharedApp> {
        let secret = cfg.client_secret()?;
        let app_id = AppId::new(&cfg.app_id);
        let qq = match &cfg.api_base {
            Some(b) => Client::with_base(app_id, secret, b)?,
            None => Client::new(app_id, secret)?,
        };
        let db = Db::open(&cfg.database).await?;
        let render = Renderer::new(&cfg.render_url)?;
        let limiter = RateLimiter::new(cfg.verified);
        let tz = cfg.tz()?;
        Ok(Arc::new(App { cfg, db, qq, render, limiter, tz }))
    }
}
