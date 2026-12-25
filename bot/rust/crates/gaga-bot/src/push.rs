//! 渲染 → 上传 → 发群 → 落库，以及每分钟的调度 tick。

use crate::app::App;
use crate::render::Mode;
use crate::schedule::{due_now, next_due, parse_hm, Lead};
use anyhow::{Context, Result};
use chrono::{DateTime, NaiveTime, Utc};
use qqbot::api::Message;
use qqbot::GroupOpenId;
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tracing::{error, info, warn};

/// 推送结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Sent(String),
    Skipped,
}

/// 一次渲染请求。
#[derive(Debug, Clone, Copy)]
pub struct Job<'a> {
    pub table: &'a Value,
    pub old_table: Option<&'a Value>,
    pub date: &'a str,
    pub mode: Mode,
    pub text: &'a str,
    /// `next` 模式的当前时间 `HH:MM`。
    pub time: &'a str,
    pub force: bool,
    pub target: &'a str,
}

pub struct Reply<'a> {
    msg_id: &'a str,
    seq: AtomicU32,
}

impl<'a> Reply<'a> {
    pub fn new(msg_id: &'a str) -> Self {
        Reply { msg_id, seq: AtomicU32::new(0) }
    }

    pub fn next(&self) -> u32 {
        self.seq.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn image_ref(&self) -> (&str, u32) {
        (self.msg_id, self.next())
    }
}

impl<'a> Job<'a> {
    pub fn new(table: &'a Value, date: &'a str, mode: Mode) -> Self {
        Job { table, old_table: None, date, mode, text: "", time: "", force: false, target: "" }
    }
    pub fn time(mut self, time: &'a str) -> Self {
        self.time = time;
        self
    }
    pub fn old(mut self, old: &'a Value) -> Self {
        self.old_table = Some(old);
        self
    }
    pub fn text(mut self, text: &'a str) -> Self {
        self.text = text;
        self
    }
    pub fn force(mut self) -> Self {
        self.force = true;
        self
    }
    pub fn target(mut self, target: &'a str) -> Self {
        self.target = target;
        self
    }
}

impl App {
    async fn render_job(&self, j: Job<'_>) -> Result<Option<Vec<u8>>> {
        self.render.render(&j).await
    }

    /// 渲染并发到群（不写 sent_log；调度和 confirm 各自决定怎么记）。
    pub async fn render_and_send(&self, group: &GroupOpenId, job: Job<'_>) -> Result<Outcome> {
        let Some(png) = self.render_job(job).await? else {
            return Ok(Outcome::Skipped);
        };
        self.limiter.acquire_group(group).await;
        self.limiter.acquire_global().await;
        let r = self.qq.send_group_image(group, &png, "", None).await.context("send group image")?;
        Ok(Outcome::Sent(r.id))
    }

    /// 单聊回一张图（预览 / 确认前看效果），总是 force 渲染。
    pub async fn render_to_c2c(&self, user: &qqbot::C2cOpenId, job: Job<'_>, reply: Option<&Reply<'_>>) -> Result<bool> {
        let Some(png) = self.render_job(job.force()).await? else {
            return Ok(false);
        };
        self.qq.send_c2c_image(user, &png, "", reply.map(Reply::image_ref)).await.context("send c2c image")?;
        Ok(true)
    }

    /// 一次定时任务：抢占 → 渲染发送 → 记 sent/skipped/failed。`kind` 是 sent_log 的键（日报类就是 mode 名，下节课是 `next:HH:MM`）。
    async fn run_due(&self, group: &str, date: &str, kind: &str, table: &Value, job: Job<'_>) -> Result<()> {
        if !self.db.claim_send(group, date, kind).await? {
            return Ok(());
        }
        let gid = GroupOpenId::new(group);
        match self.render_and_send(&gid, Job { table, ..job }).await {
            Ok(Outcome::Sent(id)) => {
                info!(group, date, kind, msg_id = %id, "pushed");
                self.db.finish_send(group, date, kind, "sent", Some(&id), None).await?;
            }
            Ok(Outcome::Skipped) => {
                info!(group, date, kind, "nothing to push");
                self.db.finish_send(group, date, kind, "skipped", None, None).await?;
            }
            Err(e) => {
                let msg = format!("{e:#}");
                warn!(group, date, kind, error = %msg, "push failed");
                self.db.finish_send(group, date, kind, "failed", None, Some(&msg)).await?;
                /* 留在窗口内重试：删掉 failed 记录，但同一分钟内不再抢占 */
                self.db.clear_failed(group, date, kind).await?;
                self.notify_admins(group, &format!("推送失败 {group} {date} {kind}\n{msg}")).await;
            }
        }
        Ok(())
    }

    /// 调度 tick：遍历启用的群，处理所有到点任务。
    pub async fn tick(&self, now_utc: DateTime<Utc>) {
        let now = now_utc.with_timezone(&self.tz);
        let groups = match self.db.scheduled_groups().await {
            Ok(g) => g,
            Err(e) => {
                error!(error = %e, "scheduled_groups");
                return;
            }
        };
        let today = now.format("%Y-%m-%d").to_string();
        let hm = now.format("%H:%M").to_string();
        for s in groups {
            let group = s.group_openid.as_str();
            let dues = due_now(now, &s.morning, &s.evening, &s.weekly);
            let lead = Lead { first: s.lead_first, within: s.lead };
            if dues.is_empty() && !lead.enabled() {
                continue;
            }
            let table: Value = match self.db.timetable_of(group).await {
                Ok(Some((_, json))) => match serde_json::from_str(&json) {
                    Ok(t) => t,
                    Err(e) => {
                        error!(group, error = %e, "timetable json");
                        continue;
                    }
                },
                Ok(None) => continue,
                Err(e) => {
                    error!(group, error = %e, "timetable_of");
                    continue;
                }
            };
            for due in dues {
                let date = due.date.format("%Y-%m-%d").to_string();
                let render_date = due.render_date.format("%Y-%m-%d").to_string();
                let job = Job::new(&table, &render_date, due.mode);
                if let Err(e) = self.run_due(group, &date, due.mode.as_str(), &table, job).await {
                    error!(group, error = %e, "run_due");
                }
            }
            if lead.enabled() {
                if let Err(e) = self.tick_next(group, &table, &today, &hm, now.time(), lead).await {
                    warn!(group, error = %e, "next-class tick");
                }
            }
        }
        self.limiter.gc();
    }

    /// 「下节课」：问渲染服务今天有哪几节，到点（开课前 lead 分钟）就推一张。
    async fn tick_next(&self, group: &str, table: &Value, today: &str, hm: &str, now: NaiveTime, lead: Lead) -> Result<()> {
        let classes: Vec<(NaiveTime, NaiveTime)> =
            self.render.schedule(table, today).await?.iter().filter_map(|c| Some((parse_hm(&c.start)?, parse_hm(&c.end)?))).collect();
        let Some(due) = next_due(now, lead, &classes) else {
            return Ok(());
        };
        let job = Job::new(table, today, Mode::Next).time(hm).force();
        self.run_due(group, today, &due.kind, table, job).await
    }

    /// 每分钟对齐到整分跑一次 tick。
    pub async fn scheduler_loop(&self) {
        loop {
            let now = Utc::now();
            let secs = 60 - (now.timestamp() % 60) as u64;
            tokio::time::sleep(Duration::from_secs(secs)).await;
            self.tick(Utc::now()).await;
        }
    }

    /// 出错通知：群的绑定管理员 + 超级管理员（去重）。
    pub async fn notify_admins(&self, group: &str, text: &str) {
        let mut targets: Vec<String> = self.cfg.super_admins.clone();
        if let Ok(list) = self.db.binding_c2cs_of_group(group).await {
            for c in list {
                if !targets.contains(&c) {
                    targets.push(c);
                }
            }
        }
        for t in targets {
            let user = qqbot::C2cOpenId::new(&t);
            if let Err(e) = self.qq.send_c2c(&user, &Message::text(text)).await {
                warn!(to = %t, error = %e, "notify failed");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Reply;

    #[test]
    fn reply_sequence_increments_for_image_then_text() {
        let reply = Reply::new("message");
        assert_eq!(reply.next(), 1);
        assert_eq!(reply.next(), 2);
    }
}
