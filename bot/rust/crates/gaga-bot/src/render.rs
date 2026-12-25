//! 调本机渲染服务：`POST /render` → PNG / 204。

use crate::push::Job;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Day,
    Evening,
    Week,
    Changes,
    Notice,
    Next,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Day => "day",
            Mode::Evening => "evening",
            Mode::Week => "week",
            Mode::Changes => "changes",
            Mode::Notice => "notice",
            Mode::Next => "next",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        Some(match s {
            "day" => Mode::Day,
            "evening" => Mode::Evening,
            "week" => Mode::Week,
            "changes" => Mode::Changes,
            "notice" => Mode::Notice,
            "next" => Mode::Next,
            _ => return None,
        })
    }
}

#[derive(Serialize)]
struct Req<'a> {
    table: &'a Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "oldTable")]
    old_table: Option<&'a Value>,
    date: &'a str,
    mode: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    text: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    time: &'a str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    force: bool,
    #[serde(skip_serializing_if = "str::is_empty")]
    target: &'a str,
}

#[derive(Serialize)]
struct ScheduleReq<'a> {
    table: &'a Value,
    date: &'a str,
    #[serde(rename = "keepCancelled", skip_serializing_if = "std::ops::Not::not")]
    keep_cancelled: bool,
}

/// `/schedule` 返回的一节课（相邻同课已合并），时间为 `HH:MM`。
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Class {
    pub start: String,
    pub end: String,
    pub name: String,
    #[serde(default)]
    pub location: String,
    /// `regular` / `extra`（一次性加课）。
    #[serde(default)]
    pub source: String,
    /// 「第 3–4 节」。
    #[serde(default)]
    pub periods: String,
    #[serde(default, rename = "startNode")]
    pub start_node: u32,
    #[serde(default, rename = "endNode")]
    pub end_node: u32,
    #[serde(default)]
    pub teacher: String,
}

/// `/schedule` 的完整应答：`note` 是当天特殊状态（补课 / 假期 / 事件 / 未开学），无则空。
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct DaySchedule {
    pub classes: Vec<Class>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub push: PushFlags,
}

/// 早报 / 晚报 / 周报在该日到点时渲染服务会不会真的出图（false = 204 不发）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
pub struct PushFlags {
    pub morning: bool,
    pub evening: bool,
    pub week: bool,
}

#[derive(Debug, Clone)]
pub struct Renderer {
    http: reqwest::Client,
    base: String,
}

impl Renderer {
    pub fn new(base: &str) -> Result<Self> {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(60)).build()?;
        Ok(Renderer { http, base: base.trim_end_matches('/').to_owned() })
    }

    pub async fn health(&self) -> bool {
        self.http.get(format!("{}/health", self.base)).send().await.map(|r| r.status().is_success()).unwrap_or(false)
    }

    /// `Ok(None)` = 204，该日无内容。
    pub async fn render(&self, j: &Job<'_>) -> Result<Option<Vec<u8>>> {
        let resp = self
            .http
            .post(format!("{}/render", self.base))
            .json(&Req {
                table: j.table,
                old_table: j.old_table,
                date: j.date,
                mode: j.mode.as_str(),
                text: j.text,
                time: j.time,
                force: j.force,
                target: j.target,
            })
            .send()
            .await
            .context("render service unreachable")?;
        match resp.status().as_u16() {
            204 => Ok(None),
            200 => Ok(Some(resp.bytes().await?.to_vec())),
            s => {
                let body = resp.text().await.unwrap_or_default();
                bail!("render {s}: {}", body.chars().take(300).collect::<String>())
            }
        }
    }

    /// 某天的课（按渲染服务的周次 / 假期 / 事件规则），用于安排「下节课」推送。
    pub async fn schedule(&self, table: &Value, date: &str) -> Result<Vec<Class>> {
        Ok(self.schedule_day(table, date).await?.classes)
    }

    pub async fn schedule_day(&self, table: &Value, date: &str) -> Result<DaySchedule> {
        self.schedule_day_opts(table, date, false).await
    }

    pub async fn schedule_day_opts(&self, table: &Value, date: &str, keep_cancelled: bool) -> Result<DaySchedule> {
        let resp = self
            .http
            .post(format!("{}/schedule", self.base))
            .json(&ScheduleReq { table, date, keep_cancelled })
            .send()
            .await
            .context("render service unreachable")?;
        if !resp.status().is_success() {
            let s = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            bail!("schedule {s}: {}", body.chars().take(300).collect::<String>())
        }
        resp.json::<DaySchedule>().await.context("schedule json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn req_shape() {
        let t = serde_json::json!({"a": 1});
        let v = serde_json::to_value(Req {
            table: &t,
            old_table: None,
            date: "2026-10-15",
            mode: "day",
            text: "",
            time: "",
            force: false,
            target: "",
        })
        .unwrap();
        assert_eq!(v, serde_json::json!({"table": {"a": 1}, "date": "2026-10-15", "mode": "day"}));
        let v = serde_json::to_value(Req {
            table: &t,
            old_table: None,
            date: "2026-10-15",
            mode: "next",
            text: "",
            time: "08:40",
            force: true,
            target: "",
        })
        .unwrap();
        assert_eq!(v, serde_json::json!({"table": {"a": 1}, "date": "2026-10-15", "mode": "next", "time": "08:40", "force": true}));
        let request = serde_json::to_value(Req {
            table: &t,
            old_table: Some(&t),
            date: "2026-10-15",
            mode: "changes",
            text: "",
            time: "00:30",
            force: true,
            target: "2026-10-17",
        })
        .unwrap();
        assert_eq!(request["target"], "2026-10-17");
        assert_eq!(request["oldTable"], t);
        let c: DaySchedule = serde_json::from_str(r#"{"classes":[{"start":"08:50","end":"10:30","name":"党史"}]}"#).unwrap();
        assert_eq!(c.classes[0].start, "08:50");
        assert_eq!(c.classes[0].location, "");
        assert_eq!(c.classes[0].start_node, 0);
        assert_eq!(c.classes[0].teacher, "");
        assert_eq!(c.note, "");
        assert_eq!(c.push, PushFlags::default());
        let c: DaySchedule = serde_json::from_str(
            r#"{"classes":[{"start":"09:50","end":"11:20","name":"高数","location":"2#603","source":"extra","periods":"第 3–4 节","startNode":3,"endNode":4}],"note":"补","push":{"morning":true,"evening":false,"week":true}}"#,
        )
        .unwrap();
        assert_eq!(c.classes[0].source, "extra");
        assert_eq!(c.classes[0].start_node, 3);
        assert_eq!(c.classes[0].end_node, 4);
        assert_eq!(c.classes[0].teacher, "");
        assert_eq!(c.note, "补");
        assert!(c.push.morning && !c.push.evening && c.push.week);
        assert_eq!(Mode::parse("week"), Some(Mode::Week));
        assert_eq!(Mode::parse("x"), None);
        let request = serde_json::to_value(ScheduleReq { table: &t, date: "2026-10-15", keep_cancelled: false }).unwrap();
        assert_eq!(request, serde_json::json!({"table":{"a":1},"date":"2026-10-15"}));
        let request = serde_json::to_value(ScheduleReq { table: &t, date: "2026-10-15", keep_cancelled: true }).unwrap();
        assert_eq!(request["keepCancelled"], true);
    }
}
