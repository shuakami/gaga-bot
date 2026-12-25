mod app;
mod bind;
mod commands;
mod config;
mod db;
mod menu;
mod push;
mod render;
mod schedule;
mod text_cmd;

use anyhow::{Context, Result};
use app::SharedApp;
use qqbot::event::Event;
use qqbot::gateway::{Gateway, Intents};
use std::path::PathBuf;
use tracing::{error, info, warn};
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

fn init_logging(dir: Option<&PathBuf>) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn"));
    let stdout = fmt::layer().with_target(false);
    match dir {
        Some(d) => {
            let file = tracing_appender::rolling::daily(d, "gaga-bot.log");
            let (nb, guard) = tracing_appender::non_blocking(file);
            tracing_subscriber::registry().with(filter).with(stdout).with(fmt::layer().with_ansi(false).with_writer(nb)).init();
            Some(guard)
        }
        None => {
            tracing_subscriber::registry().with(filter).with(stdout).init();
            None
        }
    }
}

async fn event_loop(app: SharedApp) {
    let state = app.db.load_gateway_state().await.unwrap_or_default();
    let (gw, mut rx) = Gateway::new(app.qq.clone(), Intents::GROUP_AND_C2C_EVENT, state);
    tokio::spawn(gw.run());

    while let Some(ev) = rx.recv().await {
        if let Err(e) = app.db.save_gateway_state(&ev.state).await {
            warn!(error = %e, "save gateway state");
        }
        if let Some(g) = ev.event.group_openid().cloned().or_else(|| ev.event.unknown_group_openid()) {
            let in_group = match &ev.event {
                Event::GroupAddRobot(_) => Some(true),
                Event::GroupDelRobot(_) => Some(false),
                _ => None,
            };
            if let Err(e) = app.db.touch_group(g.as_str(), ev.event.name(), in_group).await {
                warn!(error = %e, "touch_group");
            }
        }
        info!(event = %ev.event.name(), "gateway event");
        let app = app.clone();
        tokio::spawn(async move {
            match &ev.event {
                Event::Ready(r) => info!(session = %r.session_id, user = ?r.user.as_ref().map(|u| &u.username), "ready"),
                Event::Resumed => info!("resumed"),
                Event::C2cMessageCreate(m) => app.handle_c2c(m).await,
                // 开了“接收所有消息”的机器人，@ 消息也以 GROUP_MESSAGE_CREATE 下发，不再有 GROUP_AT_MESSAGE_CREATE。
                Event::GroupAtMessageCreate(m) | Event::GroupMessageCreate(m) => app.handle_group_at(m).await,
                Event::GroupAddRobot(e) => info!(group = %e.group_openid.as_str(), "added to group"),
                Event::GroupDelRobot(e) => info!(group = %e.group_openid.as_str(), "removed from group"),
                Event::Unknown { t, .. } => info!(event = %t, "unknown event"),
                _ => {}
            }
        });
    }
    error!("gateway channel closed");
}

#[tokio::main]
async fn main() -> Result<()> {
    let path = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("config.toml"));
    let cfg = config::Config::load(&path)?;
    let _guard = init_logging(cfg.log_dir.as_ref());
    info!(config = %path.display(), db = %cfg.database.display(), render = %cfg.render_url, "gaga-bot starting");

    let app = app::App::build(cfg).await.context("init")?;
    let reaped = app.db.reap_stale_sending().await?;
    if reaped > 0 {
        info!(reaped, "cleared stale sending rows");
    }
    if !app.render.health().await {
        warn!(url = %app.cfg.render_url, "render service not reachable yet");
    }
    if app.cfg.setup_menu {
        app.ensure_menu().await;
    }

    let sched = {
        let app = app.clone();
        tokio::spawn(async move { app.scheduler_loop().await })
    };
    let events = {
        let app = app.clone();
        tokio::spawn(async move { event_loop(app).await })
    };

    tokio::select! {
        _ = tokio::signal::ctrl_c() => info!("ctrl-c, shutting down"),
        _ = sched => error!("scheduler exited"),
        _ = events => error!("event loop exited"),
    }
    Ok(())
}
