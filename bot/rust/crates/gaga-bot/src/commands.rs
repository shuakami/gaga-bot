//! 管理员单聊命令（JSON）。所有命令都由绑定过的管理员或超级管理员在单聊里发。

use crate::app::App;
use crate::bind;
use crate::db::{self, GroupSettings, Pending};
use crate::push::{Job, Outcome, Reply};
use crate::render::Mode;
use crate::schedule::{grace, next_fire, next_fires, parse_hm, parse_weekly, Lead};
use crate::text_cmd::{parse_date, parse_node_selector, parse_nodes, select_classes};
use anyhow::{anyhow, bail, Context, Result};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Timelike, Utc};
use qqbot::api::Message;
use qqbot::event::{C2cMessage, MemberRole};
use qqbot::{C2cOpenId, GroupOpenId};
use serde::Deserialize;
use serde_json::Value;
use tracing::{info, warn};

pub const PENDING_TTL: i64 = 600;
const MAX_TABLE_BYTES: usize = 2 * 1024 * 1024;

pub const HELP: &str = "/停课 明天 英语
/调课 10-16 创新创业 到 10-13 5 2#A203
/加课 10-17 6-7 英语
/补课 10-17 10-14 英语
/补课 10-10 10-07
/恢复 10-14 英语
/军训 /军训 明天 /军训 作息
/军训 加 11-26 19:30-20:30 紧急集合 操场
/军训 停 明天 下午 /军训 恢复 明天
/撤销
/调整
/预览 明天 6
/通知 ...
/确认
JSON 命令仍可用，见 README
{\"cmd\":\"groups\"}
{\"cmd\":\"set_timetable\",\"group\":1,\"url\":\"https://.../table.json\"}
{\"cmd\":\"status\",\"group\":1}";

#[derive(Debug, Default, Deserialize)]
struct Cmd {
    cmd: String,
    #[serde(default)]
    group: Option<Value>,
    #[serde(default)]
    table: Option<Value>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    start: Option<String>,
    #[serde(default)]
    end: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default, rename = "as")]
    as_date: Option<String>,
    #[serde(default)]
    morning: Option<String>,
    #[serde(default)]
    evening: Option<String>,
    #[serde(default)]
    weekly: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    lead: Option<u32>,
    #[serde(default)]
    lead_first: Option<u32>,
    #[serde(default)]
    time: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    days: Option<u32>,
    #[serde(default)]
    node: Option<u32>,
    #[serde(default)]
    step: Option<u32>,
    #[serde(default)]
    teacher: Option<String>,
    #[serde(default)]
    location: Option<String>,
    /* 军训等带日程的事件扩展字段（add_event / set_military 用） */
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    schedule: Option<Value>,
    #[serde(default)]
    units: Option<Value>,
    #[serde(default)]
    routine: Option<Value>,
    #[serde(default)]
    military: Option<Value>,
}

/// 单聊里的一段文本 → 回复文本；图片另走 `render_to_c2c`。
impl App {
    pub async fn handle_c2c(&self, m: &C2cMessage) {
        let user = &m.author.user_openid;
        let text = m.text();
        let reply_seq = Reply::new(&m.id);
        info!(user = %user.as_str(), len = text.len(), "c2c");
        let reply = match self.dispatch(user, &reply_seq, text).await {
            Ok(s) => s,
            Err(e) => {
                warn!(user = %user.as_str(), error = %format!("{e:#}"), "command failed");
                format!("失败：{e:#}")
            }
        };
        if reply.is_empty() {
            return;
        }
        for chunk in split_reply(&reply, REPLY_CHUNK_CHARS) {
            if let Err(e) = self.qq.send_c2c(user, &Message::text(chunk).reply_to(&m.id, reply_seq.next())).await {
                warn!(error = %e, "reply c2c");
                break;
            }
        }
    }

    async fn dispatch(&self, user: &C2cOpenId, reply: &Reply<'_>, text: &str) -> Result<String> {
        let t = text.trim();
        match t {
            "/bind" | "/绑定" => return self.start_bind(user.as_str()).await,
            _ if t.starts_with("/bind ") || t.starts_with("/绑定 ") => {
                let arg = t.split_whitespace().nth(1).unwrap_or("");
                return match arg.parse::<usize>() {
                    Ok(n) => self.bind_direct(user.as_str(), n).await,
                    Err(_) => Ok("绑定码要在群里 @机器人 发；在这里只能发 /bind 或 /bind 序号。".into()),
                };
            }
            "/help" | "/帮助" | "帮助" | "help" | "?" | "？" => return Ok(HELP.into()),
            "/status" | "/状态" => return self.cmd_status_all(user).await,
            "/test" | "/测试" => return self.cmd_test(user, None).await,
            _ if t.starts_with("/test ") || t.starts_with("/测试 ") => {
                let arg = t.split_whitespace().nth(1).unwrap_or("");
                return self.cmd_test(user, Some(&Value::from(arg))).await;
            }
            "/preview" | "/预览" => return self.cmd_preview_first(user, reply).await,
            _ => {}
        }
        if !t.starts_with('{') {
            if let Some((name, args, group)) = parse_text_command(t) {
                if is_text_command(&name) {
                    if args.is_empty() && !matches!(name.as_str(), "预览" | "调整" | "撤销" | "确认" | "放弃" | "军训") {
                        return Ok(text_usage(&name).to_owned());
                    }
                    return self.cmd_text(user, reply, &name, &args, group.as_ref()).await;
                }
            }
            return Ok(HELP.into());
        }
        let cmd: Cmd = serde_json::from_str(t).map_err(|e| anyhow!("JSON 解析失败：{e}\n\n{HELP}"))?;
        match cmd.cmd.as_str() {
            "groups" => self.cmd_groups(user).await,
            "set_timetable" => self.cmd_set_timetable(user, &cmd).await,
            "preview" => self.cmd_preview(user, reply, &cmd).await,
            "change" => self.cmd_change(user, reply, &cmd).await,
            "add_event" => self.cmd_event(user, &cmd, true).await,
            "remove_event" => self.cmd_event(user, &cmd, false).await,
            "set_military" => self.cmd_military(user, reply, &cmd).await,
            "military" => self.cmd_military_get(user, &cmd).await,
            "remove_military" => self.cmd_military_remove(user, &cmd).await,
            "add_swap" => self.cmd_swap(user, reply, &cmd, true).await,
            "remove_swap" => self.cmd_swap(user, reply, &cmd, false).await,
            "add_class" => self.cmd_class(user, reply, &cmd, true).await,
            "remove_class" => self.cmd_class(user, reply, &cmd, false).await,
            "notice" => self.cmd_notice(user, reply, &cmd).await,
            "settings" => self.cmd_settings(user, &cmd).await,
            "status" => self.cmd_status(user, &cmd).await,
            "test" | "push" => self.cmd_test(user, cmd.group.as_ref()).await,
            "confirm" => self.cmd_confirm(user, cmd.id.as_deref()).await,
            "cancel" => self.cmd_cancel(user, cmd.id.as_deref()).await,
            other => bail!("未知命令 {other}\n\n{HELP}"),
        }
    }

    /* ---------- 解析 group 参数 & 授权 ---------- */

    /// `group` 可以是绑定序号（1 起）或 group_openid；超级管理员可直接给任意 openid。
    async fn resolve_group(&self, user: &C2cOpenId, g: Option<&Value>) -> Result<GroupOpenId> {
        let bindings = self.db.bindings_of(user.as_str()).await?;
        let g = match g {
            Some(v) => v,
            None if bindings.len() == 1 => return Ok(GroupOpenId::new(&bindings[0].group_openid)),
            None => bail!("缺 group（绑定序号或 group_openid），发 {{\"cmd\":\"groups\"}} 查看"),
        };
        if let Some(n) = g.as_u64() {
            let b = bindings.get((n as usize).wrapping_sub(1)).ok_or_else(|| anyhow!("没有序号 {n} 的绑定"))?;
            return Ok(GroupOpenId::new(&b.group_openid));
        }
        let s = g.as_str().ok_or_else(|| anyhow!("group 应为数字或字符串"))?;
        if let Ok(n) = s.parse::<usize>() {
            let b = bindings.get(n.wrapping_sub(1)).ok_or_else(|| anyhow!("没有序号 {n} 的绑定"))?;
            return Ok(GroupOpenId::new(&b.group_openid));
        }
        if bindings.iter().any(|b| b.group_openid == s) || self.cfg.is_super(user.as_str()) {
            return Ok(GroupOpenId::new(s));
        }
        bail!("未绑定该群")
    }

    /// 写操作前实时确认仍是群管理员；超级管理员放行；接口不可用（未加白）时退回绑定时的角色。
    async fn authorize_write(&self, user: &C2cOpenId, group: &GroupOpenId) -> Result<()> {
        if self.cfg.is_super(user.as_str()) {
            return Ok(());
        }
        let b = self
            .db
            .bindings_of(user.as_str())
            .await?
            .into_iter()
            .find(|b| b.group_openid == group.as_str())
            .ok_or_else(|| anyhow!("未绑定该群"))?;
        if b.member_openid.starts_with("c2c:") {
            return Ok(());
        }
        let member = qqbot::MemberOpenId::new(&b.member_openid);
        match self.qq.group_member(group, &member).await {
            Ok(info) if info.member_role.is_admin() => Ok(()),
            Ok(info) if info.member_role == MemberRole::Unknown => Ok(()),
            Ok(_) => bail!("你已不是该群管理员"),
            Err(e) if e.is_no_permission() || e.api().is_some_and(|a| a.code == 404) => Ok(()),
            Err(e) => {
                warn!(error = %e, "group_member lookup failed, fallback to binding role");
                Ok(())
            }
        }
    }

    async fn load_table(&self, group: &GroupOpenId) -> Result<(String, Value)> {
        let (name, json) = self.db.timetable_of(group.as_str()).await?.ok_or_else(|| anyhow!("该群还没有课表，先 set_timetable"))?;
        Ok((name, serde_json::from_str(&json)?))
    }

    async fn fetch_table(&self, cmd: &Cmd) -> Result<Value> {
        let v = if let Some(t) = &cmd.table {
            t.clone()
        } else if let Some(url) = &cmd.url {
            let url = url.trim();
            if !url.starts_with("https://") && !url.starts_with("http://") {
                bail!("url 需为 http(s) 链接");
            }
            let resp = self.render_http().get(url).send().await.context("下载课表")?;
            if !resp.status().is_success() {
                bail!("下载课表失败：HTTP {}", resp.status());
            }
            let bytes = resp.bytes().await?;
            if bytes.len() > MAX_TABLE_BYTES {
                bail!("课表文件过大");
            }
            serde_json::from_slice(&bytes).context("课表不是合法 JSON")?
        } else {
            bail!("缺 table 或 url");
        };
        validate_table(&v)?;
        Ok(v)
    }

    fn render_http(&self) -> reqwest::Client {
        reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build().unwrap_or_default()
    }

    fn today(&self) -> String {
        Utc::now().with_timezone(&self.tz).format("%Y-%m-%d").to_string()
    }

    fn now_hm(&self) -> String {
        Utc::now().with_timezone(&self.tz).format("%H:%M").to_string()
    }

    fn pending_id() -> String {
        use rand::Rng;
        format!("c_{:04x}", rand::rng().random::<u16>())
    }

    /* ---------- 命令 ---------- */

    async fn cmd_groups(&self, user: &C2cOpenId) -> Result<String> {
        let b = self.db.bindings_of(user.as_str()).await?;
        if b.is_empty() {
            return Ok("还没有绑定任何群。发 /bind 获取绑定码。".into());
        }
        let mut s = String::from("已绑定的群：");
        for (i, x) in b.iter().enumerate() {
            let name = self.db.timetable_of(&x.group_openid).await?.map(|t| t.0).unwrap_or_else(|| "（无课表）".into());
            let at = chrono::DateTime::<Utc>::from_timestamp(x.bound_at, 0)
                .map(|t| t.with_timezone(&self.tz).format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            s.push_str(&format!("\n{}. {} — {}（{} · {}）", i + 1, x.group_openid, name, x.role_at_bind, at));
        }
        Ok(s)
    }

    async fn cmd_set_timetable(&self, user: &C2cOpenId, cmd: &Cmd) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        self.authorize_write(user, &group).await?;
        let table = self.fetch_table(cmd).await?;
        let name = table_name(&table);
        self.db.set_timetable(group.as_str(), &name, &serde_json::to_string(&table)?).await?;
        self.db.touch_group(group.as_str(), "set_timetable", None).await?;
        let s = self.db.settings_of(group.as_str()).await?;
        Ok(format!(
            "已设置课表「{name}」：{} 起共 {} 周，{} 门课。\n早报 {} · 晚报 {} · 周报 {}\n发 {{\"cmd\":\"preview\",\"group\":…}} 看效果。",
            table.get("startDate").and_then(Value::as_str).unwrap_or("?"),
            table.get("totalWeeks").and_then(Value::as_u64).unwrap_or(0),
            table.get("courses").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0),
            s.morning,
            s.evening,
            s.weekly
        ))
    }

    async fn cmd_preview(&self, user: &C2cOpenId, reply: &Reply<'_>, cmd: &Cmd) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        let (_, table) = self.load_table(&group).await?;
        let date = cmd.date.clone().unwrap_or_else(|| self.today());
        let mode = Mode::parse(cmd.mode.as_deref().unwrap_or("day")).ok_or_else(|| anyhow!("mode 只支持 day / evening / week / next"))?;
        if !matches!(mode, Mode::Day | Mode::Evening | Mode::Week | Mode::Next) {
            bail!("mode 只支持 day / evening / week / next");
        }
        let hm = cmd.time.clone().unwrap_or_else(|| Utc::now().with_timezone(&self.tz).format("%H:%M").to_string());
        if mode == Mode::Next && parse_hm(&hm).is_none() {
            bail!("time 格式 HH:MM");
        }
        let ok = self.render_to_c2c(user, Job::new(&table, &date, mode).time(&hm), Some(reply)).await?;
        Ok(if ok { String::new() } else { format!("{date} 无内容（假期 / 学期外 / 无课）。") })
    }

    async fn cmd_preview_first(&self, user: &C2cOpenId, reply: &Reply<'_>) -> Result<String> {
        let group = self.resolve_group(user, None).await?;
        let (_, table) = self.load_table(&group).await?;
        let date = self.today();
        let ok = self.render_to_c2c(user, Job::new(&table, &date, Mode::Day), Some(reply)).await?;
        Ok(if ok { String::new() } else { format!("{date} 无内容。") })
    }

    /// 新课表 vs 旧课表：回一张调课图；confirm 后替换课表并推群。
    async fn cmd_change(&self, user: &C2cOpenId, reply: &Reply<'_>, cmd: &Cmd) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        self.authorize_write(user, &group).await?;
        let (_, old) = self.load_table(&group).await?;
        let mut new = self.fetch_table(cmd).await?;
        carry_over(&old, &mut new);
        let date = cmd.date.clone().unwrap_or_else(|| self.today());
        let hm = self.now_hm();
        let shown = self.render_to_c2c(user, Job::new(&new, &date, Mode::Changes).old(&old).time(&hm), Some(reply)).await?;
        if !shown {
            return Ok("新旧课表未来 8 天没有差异，未做任何修改。".into());
        }
        let id = Self::pending_id();
        self.db
            .put_pending(&Pending {
                id: id.clone(),
                c2c_openid: user.as_str().into(),
                group_openid: group.as_str().into(),
                kind: "change".into(),
                payload: serde_json::json!({ "table": new, "date": date }),
                expires_at: db::now() + PENDING_TTL,
            })
            .await?;
        Ok(format!("以上为调课对比。确认替换课表并推送到群：\n{{\"cmd\":\"confirm\",\"id\":\"{id}\"}}\n10 分钟内有效。"))
    }

    async fn cmd_event(&self, user: &C2cOpenId, cmd: &Cmd, add: bool) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        self.authorize_write(user, &group).await?;
        let (name, mut table) = self.load_table(&group).await?;
        let ev_name = cmd.name.clone().ok_or_else(|| anyhow!("缺 name"))?;
        let events = table.as_object_mut().ok_or_else(|| anyhow!("课表格式错误"))?.entry("events").or_insert_with(|| Value::Array(vec![]));
        let arr = events.as_array_mut().ok_or_else(|| anyhow!("events 不是数组"))?;
        /* 同名替换：记录旧事件，新增时保留没传过来的扩展字段（unit / schedule / units / routine / kind） */
        let previous = arr.iter().find(|e| e.get("name").and_then(Value::as_str) == Some(ev_name.as_str())).cloned();
        arr.retain(|e| e.get("name").and_then(Value::as_str) != Some(ev_name.as_str()));
        let msg = if add {
            let start = cmd.start.clone().ok_or_else(|| anyhow!("缺 start"))?;
            let end = cmd.end.clone().unwrap_or_else(|| start.clone());
            for d in [&start, &end] {
                chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|_| anyhow!("日期格式 YYYY-MM-DD：{d}"))?;
            }
            if end < start {
                bail!("end 早于 start");
            }
            let mut item = serde_json::json!({ "name": ev_name, "start": start, "end": end });
            for (key, v) in [
                ("unit", cmd.unit.clone().map(Value::from)),
                ("kind", cmd.kind.clone().map(Value::from)),
                ("schedule", cmd.schedule.clone()),
                ("units", cmd.units.clone()),
                ("routine", cmd.routine.clone()),
            ] {
                let value = v.or_else(|| previous.as_ref().and_then(|e| e.get(key).cloned()));
                if let Some(v) = value {
                    item[key] = v;
                }
            }
            validate_event(&item)?;
            arr.push(item);
            format!("已添加事件「{ev_name}」{start} ~ {end}，期间不推课表。")
        } else {
            format!("已移除事件「{ev_name}」。")
        };
        self.db.set_timetable(group.as_str(), &name, &serde_json::to_string(&table)?).await?;
        Ok(msg)
    }

    /// `{"cmd":"set_military","group":1,"military":{...}}`：写入军训事件（同名替换）。
    /// 也可以在顶层直接给 name/start/end/unit/schedule/units/routine。
    async fn cmd_military(&self, user: &C2cOpenId, reply: &Reply<'_>, cmd: &Cmd) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        self.authorize_write(user, &group).await?;
        let (name, mut table) = self.load_table(&group).await?;
        let mut mil = cmd.military.clone().unwrap_or_else(|| serde_json::json!({}));
        if !mil.is_object() {
            bail!("military 应为对象：{{\"cmd\":\"set_military\",\"military\":{{\"name\":\"军训\",\"start\":\"…\",\"end\":\"…\",\"schedule\":{{…}}}}}}");
        }
        for (key, v) in [
            ("name", cmd.name.clone().map(Value::from)),
            ("start", cmd.start.clone().map(Value::from)),
            ("end", cmd.end.clone().map(Value::from)),
            ("unit", cmd.unit.clone().map(Value::from)),
            ("kind", cmd.kind.clone().map(Value::from)),
            ("schedule", cmd.schedule.clone()),
            ("units", cmd.units.clone()),
            ("routine", cmd.routine.clone()),
        ] {
            if let Some(v) = v {
                mil[key] = v;
            }
        }
        if mil.get("name").is_none() {
            mil["name"] = Value::from("军训");
        }
        validate_event(&mil)?;
        let ev_name = mil.get("name").and_then(Value::as_str).unwrap_or("军训").to_owned();
        let (start, end) = (mil["start"].as_str().unwrap_or_default().to_owned(), mil["end"].as_str().unwrap_or_default().to_owned());
        let days = mil.get("schedule").and_then(Value::as_object).map_or(0, |m| m.len());
        let events = table.as_object_mut().ok_or_else(|| anyhow!("课表格式错误"))?.entry("events").or_insert_with(|| Value::Array(vec![]));
        let arr = events.as_array_mut().ok_or_else(|| anyhow!("events 不是数组"))?;
        arr.retain(|e| e.get("name").and_then(Value::as_str) != Some(ev_name.as_str()));
        arr.push(mil);
        self.db.set_timetable(group.as_str(), &name, &serde_json::to_string(&table)?).await?;
        /* 渲染一张首日预览，让管理员确认效果 */
        let _ = self.render_to_c2c(user, Job::new(&table, &start, Mode::Day).force(), Some(reply)).await;
        let unit = table.get("events").and_then(Value::as_array).and_then(|a| a.last()).and_then(|e| e.get("unit")).and_then(Value::as_str);
        Ok(format!(
            "已写入军训「{ev_name}」{start} ~ {end}{}，{days} 天有日程。\n军训期间早报 / 晚报 / 周报 / 下一项提醒自动切换为军训内容。",
            unit.map(|u| format!("（{u}）")).unwrap_or_default()
        ))
    }

    /// `{"cmd":"military","group":1}`：查看当前军训事件 JSON。
    async fn cmd_military_get(&self, user: &C2cOpenId, cmd: &Cmd) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        let (_, table) = self.load_table(&group).await?;
        let Some(ev) = military_event(&table) else {
            return Ok("当前课表没有军训事件。用 {\"cmd\":\"set_military\",…} 或 /军训 相关命令录入。".into());
        };
        Ok(serde_json::to_string_pretty(ev)?)
    }

    /// `{"cmd":"remove_military","group":1}`：移除军训事件（name=军训 或带 schedule/units 的事件）。
    async fn cmd_military_remove(&self, user: &C2cOpenId, cmd: &Cmd) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        self.authorize_write(user, &group).await?;
        let (name, mut table) = self.load_table(&group).await?;
        let events = table.as_object_mut().ok_or_else(|| anyhow!("课表格式错误"))?.entry("events").or_insert_with(|| Value::Array(vec![]));
        let arr = events.as_array_mut().ok_or_else(|| anyhow!("events 不是数组"))?;
        let before = arr.len();
        arr.retain(|e| !is_military_event(e));
        if arr.len() == before {
            return Ok("当前课表没有军训事件。".into());
        }
        self.db.set_timetable(group.as_str(), &name, &serde_json::to_string(&table)?).await?;
        Ok("已移除军训事件，推送恢复为普通课表。".into())
    }

    /// 补课：`swaps: [{ date, as }]`，date 这天上 as 那天的课（按 as 的周次、星期），法定假期也照推。
    async fn cmd_swap(&self, user: &C2cOpenId, reply: &Reply<'_>, cmd: &Cmd, add: bool) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        self.authorize_write(user, &group).await?;
        let (name, mut table) = self.load_table(&group).await?;
        let date = cmd.date.clone().ok_or_else(|| anyhow!("缺 date"))?;
        chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|_| anyhow!("日期格式 YYYY-MM-DD：{date}"))?;
        let swaps = table.as_object_mut().ok_or_else(|| anyhow!("课表格式错误"))?.entry("swaps").or_insert_with(|| Value::Array(vec![]));
        let arr = swaps.as_array_mut().ok_or_else(|| anyhow!("swaps 不是数组"))?;
        arr.retain(|x| x.get("date").and_then(Value::as_str) != Some(date.as_str()));
        if !add {
            self.db.set_timetable(group.as_str(), &name, &serde_json::to_string(&table)?).await?;
            return Ok(format!("已取消 {date} 的补课。"));
        }
        let as_date = cmd.as_date.clone().ok_or_else(|| anyhow!("缺 as（补哪天的课，YYYY-MM-DD）"))?;
        let src = chrono::NaiveDate::parse_from_str(&as_date, "%Y-%m-%d").map_err(|_| anyhow!("日期格式 YYYY-MM-DD：{as_date}"))?;
        if as_date == date {
            bail!("as 与 date 相同");
        }
        arr.push(serde_json::json!({ "date": date, "as": as_date }));
        self.db.set_timetable(group.as_str(), &name, &serde_json::to_string(&table)?).await?;
        let shown = self.render_to_c2c(user, Job::new(&table, &date, Mode::Day), Some(reply)).await?;
        let wd = WEEKDAYS[src.weekday().num_days_from_monday() as usize];
        Ok(if shown {
            format!("已设置 {date} 上 {as_date}（周{wd}）的课，早报 / 晚报 / 下节课都按这天推。")
        } else {
            format!("已设置 {date} 上 {as_date}（周{wd}）的课，但那天没有课。")
        })
    }

    /// 一次性加课：`extras: [{ date, name, startNode, step, teacher?, location? }]`，只在 date 这天多上这节，
    /// 与常规课并列排；不影响其它日期。`remove_class` 按 date（+ name，不给则清空当天）删除。
    async fn cmd_class(&self, user: &C2cOpenId, reply: &Reply<'_>, cmd: &Cmd, add: bool) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        self.authorize_write(user, &group).await?;
        let (name, mut table) = self.load_table(&group).await?;
        let date = cmd.date.clone().ok_or_else(|| anyhow!("缺 date"))?;
        chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|_| anyhow!("日期格式 YYYY-MM-DD：{date}"))?;
        let last_node = table
            .get("timeSlots")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|s| s.get("node").and_then(Value::as_u64)).max().unwrap_or(0))
            .unwrap_or(0);
        let course = cmd.name.clone().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        let extras = table.as_object_mut().ok_or_else(|| anyhow!("课表格式错误"))?.entry("extras").or_insert_with(|| Value::Array(vec![]));
        let arr = extras.as_array_mut().ok_or_else(|| anyhow!("extras 不是数组"))?;
        if !add {
            let before = arr.len();
            arr.retain(|x| {
                x.get("date").and_then(Value::as_str) != Some(date.as_str())
                    || course.as_deref().is_some_and(|n| x.get("name").and_then(Value::as_str) != Some(n))
            });
            let removed = before - arr.len();
            self.db.set_timetable(group.as_str(), &name, &serde_json::to_string(&table)?).await?;
            return Ok(format!("已移除 {date} 的 {removed} 节临时课。"));
        }
        let course = course.ok_or_else(|| anyhow!("缺 name（课程名）"))?;
        let node = cmd.node.ok_or_else(|| anyhow!("缺 node（第几节开始）"))?;
        let step = cmd.step.unwrap_or(1).max(1);
        if node < 1 || (node + step - 1) as u64 > last_node {
            bail!("节次超出范围：node={node} step={step}，课表共 {last_node} 节");
        }
        arr.retain(|x| {
            !(x.get("date").and_then(Value::as_str) == Some(date.as_str())
                && x.get("name").and_then(Value::as_str) == Some(course.as_str()))
        });
        let mut item = serde_json::json!({ "date": date, "name": course, "startNode": node, "step": step });
        if let Some(t) = cmd.teacher.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            item["teacher"] = Value::String(t.into());
        }
        if let Some(l) = cmd.location.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
            item["location"] = Value::String(l.into());
        }
        arr.push(item);
        self.db.set_timetable(group.as_str(), &name, &serde_json::to_string(&table)?).await?;
        self.render_to_c2c(user, Job::new(&table, &date, Mode::Day), Some(reply)).await?;
        let end = node + step - 1;
        let periods = if step == 1 { format!("第 {node} 节") } else { format!("第 {node}–{end} 节") };
        Ok(format!("已在 {date} 加课「{course}」{periods}，早报 / 晚报 / 下节课都会算上。取消：{{\"cmd\":\"remove_class\",\"group\":…,\"date\":\"{date}\",\"name\":\"{course}\"}}"))
    }

    async fn cmd_notice(&self, user: &C2cOpenId, reply: &Reply<'_>, cmd: &Cmd) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        self.authorize_write(user, &group).await?;
        let text = cmd.text.clone().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).ok_or_else(|| anyhow!("缺 text"))?;
        if text.chars().count() > 500 {
            bail!("通知太长（≤500 字）");
        }
        let (_, table) = self.load_table(&group).await?;
        let date = self.today();
        self.render_to_c2c(user, Job::new(&table, &date, Mode::Notice).text(&text), Some(reply)).await?;
        let id = Self::pending_id();
        self.db
            .put_pending(&Pending {
                id: id.clone(),
                c2c_openid: user.as_str().into(),
                group_openid: group.as_str().into(),
                kind: "notice".into(),
                payload: serde_json::json!({ "text": text, "date": date }),
                expires_at: db::now() + PENDING_TTL,
            })
            .await?;
        Ok(format!("以上为通知效果。确认推送到群：\n{{\"cmd\":\"confirm\",\"id\":\"{id}\"}}"))
    }

    async fn cmd_text(
        &self,
        user: &C2cOpenId,
        reply: &Reply<'_>,
        command: &str,
        args: &[String],
        group_arg: Option<&Value>,
    ) -> Result<String> {
        if command == "确认" {
            if args.len() > 1 {
                bail!("用法：/确认 [id]");
            }
            return self.cmd_confirm(user, args.first().map(String::as_str)).await;
        }
        if command == "放弃" {
            if args.len() > 1 {
                bail!("用法：/放弃 [id]");
            }
            return self.cmd_cancel(user, args.first().map(String::as_str)).await;
        }
        let group = self.resolve_group(user, group_arg).await?;
        let today = NaiveDate::parse_from_str(&self.today(), "%Y-%m-%d")?;
        let group_value = Value::String(group.as_str().to_owned());
        match command {
            "预览" => {
                let (date, kind) = match args {
                    [] => (today, None),
                    [first] if first == "晚报" || first == "周报" => (today, Some(first.as_str())),
                    [first] => (parse_date(first, today).ok_or_else(|| anyhow!("日期格式不正确：{first}"))?, None),
                    [first, second] => (parse_date(first, today).ok_or_else(|| anyhow!("日期格式不正确：{first}"))?, Some(second.as_str())),
                    _ => bail!("用法：/预览 [日期] [节次|晚报|周报]"),
                };
                let date = date.format("%Y-%m-%d").to_string();
                let (_, table) = self.load_table(&group).await?;
                let mode = match kind {
                    Some("晚报") => Mode::Evening,
                    Some("周报") => Mode::Week,
                    Some(node) => {
                        let (start_node, _) = parse_node_selector(node)?;
                        let schedule = self.render.schedule_day(&table, &date).await?;
                        let class = schedule
                            .classes
                            .iter()
                            .find(|c| c.start_node <= start_node && start_node <= c.end_node)
                            .ok_or_else(|| anyhow!("第 {start_node} 节当天没有课"))?;
                        let settings = self.db.settings_of(group.as_str()).await?;
                        let lead = if settings.lead == 0 { 1 } else { settings.lead };
                        let start = NaiveTime::parse_from_str(&class.start, "%H:%M")?;
                        let time = (start - Duration::minutes(lead as i64)).format("%H:%M").to_string();
                        let ok = self.render_to_c2c(user, Job::new(&table, &date, Mode::Next).time(&time), Some(reply)).await?;
                        return Ok(if ok { String::new() } else { format!("{date} 无内容。") });
                    }
                    None => Mode::Day,
                };
                let ok = self.render_to_c2c(user, Job::new(&table, &date, mode), Some(reply)).await?;
                Ok(if ok { String::new() } else { format!("{date} 无内容。") })
            }
            "通知" => {
                let text = args.join(" ");
                if text.trim().is_empty() {
                    return Ok(text_usage(command).into());
                }
                let cmd = Cmd { cmd: "notice".into(), group: Some(group_value), text: Some(text), ..Cmd::default() };
                self.cmd_notice(user, reply, &cmd).await
            }
            "确认" | "放弃" => unreachable!(),
            "调整" => {
                let days = match args {
                    [] => 14,
                    [n] => n.parse::<u32>().map_err(|_| anyhow!("天数应为 1–60"))?,
                    _ => bail!("用法：/调整 [天数]"),
                };
                if !(1..=60).contains(&days) {
                    bail!("天数应为 1–60");
                }
                self.cmd_adjust(&group, today, days).await
            }
            "撤销" => {
                self.authorize_write(user, &group).await?;
                let (_, old) = self.load_table(&group).await?;
                let Some((_, json)) = self.db.undo_timetable(group.as_str()).await? else {
                    return Ok("没有可撤销的修改".into());
                };
                let restored: Value = serde_json::from_str(&json)?;
                self.record_announce(user, &group, &old).await?;
                if let Some(target) = changed_dates(&old, &restored).into_iter().find(|d| d >= &today.format("%Y-%m-%d").to_string()) {
                    let date = self.today();
                    let time = self.now_hm();
                    let _ = self
                        .render_to_c2c(user, Job::new(&restored, &date, Mode::Changes).old(&old).time(&time).target(&target), Some(reply))
                        .await?;
                }
                Ok("已撤销上一次修改\n推到群里：/确认\n弄错了：/撤销".into())
            }
            "停课" => {
                let date = parse_command_date(args.first(), today)?;
                let date_s = date.format("%Y-%m-%d").to_string();
                let (table_name, old) = self.load_table(&group).await?;
                let schedule = self.render.schedule_day(&old, &date_s).await?;
                let selected = select_classes(&schedule.classes, &args[1..])?;
                let mut new = old.clone();
                apply_stop(&mut new, &date_s, &selected)?;
                self.authorize_write(user, &group).await?;
                self.save_announce(user, &group, &table_name, &old, &new).await?;
                self.preview_changes(user, reply, &old, &new, &date_s).await?;
                Ok(format!(
                    "已停课：{}\n早报、晚报、下节课提醒都不会再推这节。\n推到群里：/确认\n弄错了：/撤销",
                    selected
                        .iter()
                        .map(|x| format_class_line(&new, date, &x.class, x.start_node, x.end_node))
                        .collect::<Vec<_>>()
                        .join("\n")
                ))
            }
            "调课" => {
                let date = parse_command_date(args.first(), today)?;
                let (left, right) = split_move(args.get(1..).unwrap_or_default())
                    .ok_or_else(|| anyhow!("用法：/调课 <日期> <选择器> 到 [新日期] [新节次] [新教室]"))?;
                if right.is_empty() {
                    bail!("请填写调课后的日期、节次或教室");
                }
                let (table_name, old) = self.load_table(&group).await?;
                let source_date = date.format("%Y-%m-%d").to_string();
                let source_schedule = self.render.schedule_day(&old, &source_date).await?;
                let selected = select_classes(&source_schedule.classes, &left)?;
                if selected.len() != 1 {
                    bail!("调课需要恰好选中一门课；同名多段请加节次");
                }
                let chosen = &selected[0];
                let old_start = chosen.start_node;
                let old_end = chosen.end_node;
                let original_count = old_end - old_start + 1;
                let mut right = right;
                let mut destination_date = date;
                if right.first().and_then(|x| parse_date(x, today)).is_some() {
                    destination_date = parse_date(&right.remove(0), today).unwrap();
                }
                let mut new_start = old_start;
                let mut new_end = old_end;
                if right.first().and_then(|x| parse_nodes(x)).is_some() {
                    let (start, end) = parse_nodes(&right.remove(0)).unwrap();
                    new_start = start;
                    new_end = if start == end { start + original_count - 1 } else { end };
                }
                let max_node = old
                    .get("timeSlots")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.get("node").and_then(Value::as_u64))
                    .max()
                    .unwrap_or(0) as u32;
                if new_start == 0 || new_end > max_node {
                    bail!("新节次超出课表节数（最多第 {max_node} 节）");
                }
                let location = right.join(" ");
                let destination = destination_date.format("%Y-%m-%d").to_string();
                let mut new = old.clone();
                stop_selected(&mut new, &source_date, chosen)?;
                let before_destination = self.render.schedule_day(&new, &destination).await?;
                let overlaps: Vec<_> =
                    before_destination.classes.iter().filter(|c| c.start_node <= new_end && new_start <= c.end_node).collect();
                let extras = table_array_mut(&mut new, "extras")?;
                extras.push(serde_json::json!({
                    "date": destination,
                    "name": chosen.class.name,
                    "startNode": new_start,
                    "step": new_end - new_start + 1,
                    "teacher": chosen.class.teacher,
                    "location": if location.is_empty() { chosen.class.location.clone() } else { location.clone() },
                }));
                self.authorize_write(user, &group).await?;
                self.save_announce(user, &group, &table_name, &old, &new).await?;
                self.preview_changes(user, reply, &old, &new, &source_date).await?;
                if destination != source_date {
                    self.preview_changes(user, reply, &old, &new, &destination).await?;
                }
                let warning = if overlaps.is_empty() {
                    String::new()
                } else {
                    format!(
                        "\n注意：和 {} 时间重叠",
                        overlaps
                            .iter()
                            .map(|c| format!("{}（{}）", c.name, node_text(c.start_node, c.end_node)))
                            .collect::<Vec<_>>()
                            .join("、")
                    )
                };
                Ok(format!(
                    "已调课：{} → {} {} {}{}\n推到群里：/确认\n弄错了：/撤销",
                    format_class_line(&old, date, &chosen.class, old_start, old_end),
                    format_date(destination_date),
                    node_text(new_start, new_end),
                    if location.is_empty() { chosen.class.location.as_str() } else { location.as_str() },
                    warning
                ))
            }
            "加课" => {
                if args.len() < 3 {
                    return Ok(text_usage(command).into());
                }
                let date = parse_command_date(args.first(), today)?;
                let (start, end) = parse_node_selector(&args[1])?;
                let (table_name, old) = self.load_table(&group).await?;
                let max_node = old
                    .get("timeSlots")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.get("node").and_then(Value::as_u64))
                    .max()
                    .unwrap_or(0) as u32;
                if end > max_node {
                    bail!("节次超出课表范围（最多第 {max_node} 节）");
                }
                let (name, location, teacher) = self.resolve_added_course(&group, &args[2..]).await?;
                let date_s = date.format("%Y-%m-%d").to_string();
                let mut new = old.clone();
                let extras = table_array_mut(&mut new, "extras")?;
                extras.retain(|x| {
                    !(x.get("date").and_then(Value::as_str) == Some(date_s.as_str())
                        && x.get("name").and_then(Value::as_str) == Some(name.as_str())
                        && x.get("startNode").and_then(Value::as_u64) == Some(start as u64))
                });
                extras.push(serde_json::json!({
                    "date": date_s, "name": name, "startNode": start, "step": end - start + 1,
                    "location": location, "teacher": teacher,
                }));
                self.authorize_write(user, &group).await?;
                self.save_announce(user, &group, &table_name, &old, &new).await?;
                self.preview_changes(user, reply, &old, &new, &date_s).await?;
                Ok(format!("已加课：{} {}（{}）\n推到群里：/确认\n弄错了：/撤销", format_date(date), name, node_text(start, end)))
            }
            "补课" => {
                if args.len() < 2 {
                    return Ok(text_usage(command).into());
                }
                let date = parse_command_date(args.first(), today)?;
                let original = parse_command_date(args.get(1), today)?;
                if date == original {
                    bail!("补课日期不能和原日期相同");
                }
                let date_s = date.format("%Y-%m-%d").to_string();
                let original_s = original.format("%Y-%m-%d").to_string();
                let (table_name, old) = self.load_table(&group).await?;
                let mut new = old.clone();
                if args.len() == 2 {
                    let swaps = table_array_mut(&mut new, "swaps")?;
                    swaps.retain(|x| x.get("date").and_then(Value::as_str) != Some(date_s.as_str()));
                    swaps.push(serde_json::json!({"date": date_s, "as": original_s}));
                } else {
                    let source = self.render.schedule_day_opts(&old, &original_s, true).await?;
                    let selected = select_classes(&source.classes, &args[2..])?;
                    let extras = table_array_mut(&mut new, "extras")?;
                    for item in &selected {
                        extras.push(serde_json::json!({
                            "date": date_s, "name": item.class.name,
                            "startNode": item.start_node, "step": item.end_node - item.start_node + 1,
                            "teacher": item.class.teacher, "location": item.class.location,
                        }));
                    }
                }
                self.authorize_write(user, &group).await?;
                self.save_announce(user, &group, &table_name, &old, &new).await?;
                self.preview_changes(user, reply, &old, &new, &date_s).await?;
                Ok(format!("已安排补课：{} 补 {} 的课\n推到群里：/确认\n弄错了：/撤销", format_date(date), format_date(original)))
            }
            "恢复" => {
                let date = parse_command_date(args.first(), today)?;
                let date_s = date.format("%Y-%m-%d").to_string();
                let (table_name, old) = self.load_table(&group).await?;
                let mut new = old.clone();
                let cancels = new.get("cancels").and_then(Value::as_array).cloned().unwrap_or_default();
                let remove_nodes: std::collections::HashSet<u64> = if args.len() == 1 {
                    cancels
                        .iter()
                        .filter(|x| x.get("date").and_then(Value::as_str) == Some(date_s.as_str()))
                        .filter_map(|x| x.get("node").and_then(Value::as_u64))
                        .collect()
                } else {
                    let schedule = self.render.schedule_day_opts(&old, &date_s, true).await?;
                    select_classes(&schedule.classes, &args[1..])?
                        .iter()
                        .filter(|x| x.class.source == "regular")
                        .flat_map(|x| x.start_node..=x.end_node)
                        .map(u64::from)
                        .collect()
                };
                let mut removed = 0usize;
                if let Some(items) = new.get_mut("cancels").and_then(Value::as_array_mut) {
                    items.retain(|x| {
                        let remove = x.get("date").and_then(Value::as_str) == Some(date_s.as_str())
                            && x.get("node").and_then(Value::as_u64).is_some_and(|n| remove_nodes.contains(&n));
                        if remove {
                            removed += 1;
                        }
                        !remove
                    });
                }
                if removed == 0 {
                    return Ok(format!("{} 没有可恢复的停课。", format_date(date)));
                }
                self.authorize_write(user, &group).await?;
                self.save_announce(user, &group, &table_name, &old, &new).await?;
                self.preview_changes(user, reply, &old, &new, &date_s).await?;
                Ok(format!("已恢复 {} 的停课（{} 节）\n推到群里：/确认\n弄错了：/撤销", format_date(date), removed))
            }
            "军训" => {
                let (name, old) = self.load_table(&group).await?;
                match args.first().map(String::as_str) {
                    /* /军训 作息：军训期间的作息表 */
                    Some("作息") => {
                        let ev = military_event(&old).ok_or_else(|| anyhow!("课表里没有军训事件"))?;
                        let routine = ev.get("routine").and_then(Value::as_array).cloned().unwrap_or_default();
                        if routine.is_empty() {
                            return Ok("军训事件没有作息表（routine）。".into());
                        }
                        return Ok(format!(
                            "军训作息：{}",
                            routine
                                .iter()
                                .map(|r| format!("{} {}", r.get("start").and_then(Value::as_str).unwrap_or("?"), r.get("name").and_then(Value::as_str).unwrap_or("?")))
                                .collect::<Vec<_>>()
                                .join(" · ")
                        ));
                    }
                    /* /军训 营 <名称>：改营连标识（影响 units 选营和图上徽标） */
                    Some("营") => {
                        let unit = args.get(1).cloned().filter(|u| !u.trim().is_empty()).ok_or_else(|| anyhow!("用法：/军训 营 四营 50连"))?;
                        self.authorize_write(user, &group).await?;
                        let mut new = old.clone();
                        let ev = military_event_mut(&mut new).ok_or_else(|| anyhow!("课表里没有军训事件"))?;
                        ev["unit"] = Value::from(unit.as_str());
                        validate_event(ev)?;
                        self.save_announce(user, &group, &name, &old, &new).await?;
                        return Ok(format!("已改为「{unit}」。\n推到群里：/确认\n弄错了：/撤销"));
                    }
                    /* /军训 加 <日期|每天> <起-止> <名称> [地点]：加训练项 / 作息项 */
                    Some("加") => {
                        if args.len() < 4 {
                            return Ok("用法：/军训 加 <日期|每天> <起-止> <名称> [地点]，例：/军训 加 11-26 19:30-20:30 紧急集合 操场".into());
                        }
                        let Some((bs, be)) = parse_hm_range(&args[2]) else {
                            bail!("时段格式示例：19:30-20:30");
                        };
                        let block_name = args[3].clone();
                        let location = args.get(4).cloned().unwrap_or_default();
                        self.authorize_write(user, &group).await?;
                        let mut new = old.clone();
                        let ev = military_event_mut(&mut new).ok_or_else(|| anyhow!("课表里没有军训事件，先用 set_military 录入"))?;
                        if args[1] == "每天" {
                            let routine = ev.as_object_mut().ok_or_else(|| anyhow!("events 格式错误"))?.entry("routine").or_insert_with(|| Value::Array(vec![]));
                            let routine = routine.as_array_mut().ok_or_else(|| anyhow!("routine 不是数组"))?;
                            routine.retain(|r| r.get("name").and_then(Value::as_str) != Some(block_name.as_str()));
                            let mut item = serde_json::json!({"start": bs.clone(), "name": block_name});
                            if be != bs {
                                item["end"] = Value::from(be.clone());
                            }
                            routine.push(item);
                        } else {
                            if be == bs {
                                bail!("军训项需要起止时段，例：19:30-20:30");
                            }
                            let date = parse_command_date(Some(&args[1]), today)?.format("%Y-%m-%d").to_string();
                            let (s, e) = (ev["start"].as_str().unwrap_or(""), ev["end"].as_str().unwrap_or(""));
                            if date.as_str() < s || date.as_str() > e {
                                bail!("{date} 不在军训 {s}~{e} 内");
                            }
                            /* 以当前有效块（schedule 或 units 对应营）为底，写回 schedule[date] */
                            let mut blocks = event_blocks(ev, &date).cloned().unwrap_or_default();
                            let mut item = serde_json::json!({"start": bs.clone(), "end": be.clone(), "name": block_name});
                            if !location.is_empty() {
                                item["location"] = Value::from(location);
                            }
                            blocks.push(item);
                            event_schedule_mut(ev)?.insert(date, Value::Array(blocks));
                        }
                        validate_event(military_event(&new).ok_or_else(|| anyhow!("events 格式错误"))?)?;
                        self.save_announce(user, &group, &name, &old, &new).await?;
                        if args[1] != "每天" {
                            let date = parse_command_date(Some(&args[1]), today)?.format("%Y-%m-%d").to_string();
                            self.preview_changes(user, reply, &old, &new, &date).await?;
                        }
                        return Ok(format!("已添加军训项：{block_name} {bs}–{be}\n推到群里：/确认\n弄错了：/撤销"));
                    }
                    /* /军训 停 <日期> [上午|下午|晚上|关键词]：全天休整 或 去掉某几项 */
                    Some("停") => {
                        if args.len() < 2 {
                            return Ok("用法：/军训 停 <日期> [上午|下午|晚上|关键词]，例：/军训 停 明天 下午".into());
                        }
                        let date = parse_command_date(args.get(1), today)?.format("%Y-%m-%d").to_string();
                        self.authorize_write(user, &group).await?;
                        let mut new = old.clone();
                        let ev = military_event_mut(&mut new).ok_or_else(|| anyhow!("课表里没有军训事件"))?;
                        let (s, e) = (ev["start"].as_str().unwrap_or(""), ev["end"].as_str().unwrap_or(""));
                        if date.as_str() < s || date.as_str() > e {
                            bail!("{date} 不在军训 {s}~{e} 内");
                        }
                        if args.len() == 2 {
                            /* 空数组 = 该日休整（覆盖 units 默认） */
                            event_schedule_mut(ev)?.insert(date.clone(), Value::Array(vec![]));
                        } else {
                            let sel = args[2..].join("");
                            let cur = event_blocks(ev, &date).cloned().unwrap_or_default();
                            let kept: Vec<Value> = cur.iter().filter(|b| !mil_sel_match(b, &sel)).cloned().collect();
                            let removed = cur.len() - kept.len();
                            if removed == 0 {
                                return Ok(format!("{date} 没有匹配「{}」的军训项。", args[2..].join(" ")));
                            }
                            event_schedule_mut(ev)?.insert(date.clone(), Value::Array(kept));
                        }
                        self.save_announce(user, &group, &name, &old, &new).await?;
                        self.preview_changes(user, reply, &old, &new, &date).await?;
                        return Ok(format!("已停 {} 军训项\n推到群里：/确认\n弄错了：/撤销", format_date_string(&date)));
                    }
                    /* /军训 恢复 <日期>：删掉当天的人工覆盖，回退到 units / 空 */
                    Some("恢复") => {
                        if args.len() < 2 {
                            return Ok("用法：/军训 恢复 <日期>".into());
                        }
                        let date = parse_command_date(args.get(1), today)?.format("%Y-%m-%d").to_string();
                        self.authorize_write(user, &group).await?;
                        let mut new = old.clone();
                        let ev = military_event_mut(&mut new).ok_or_else(|| anyhow!("课表里没有军训事件"))?;
                        let had = ev.get("schedule").and_then(|m| m.get(&date)).is_some();
                        if !had {
                            return Ok(format!("{} 没有人工覆盖的军训安排。", format_date_string(&date)));
                        }
                        if let Some(m) = ev.get_mut("schedule").and_then(Value::as_object_mut) {
                            m.remove(&date);
                        }
                        self.save_announce(user, &group, &name, &old, &new).await?;
                        self.preview_changes(user, reply, &old, &new, &date).await?;
                        return Ok(format!("已恢复 {} 的军训安排\n推到群里：/确认\n弄错了：/撤销", format_date_string(&date)));
                    }
                    /* /军训 清：移除整个军训事件 */
                    Some("清") => {
                        self.authorize_write(user, &group).await?;
                        let mut new = old.clone();
                        let events = table_array_mut(&mut new, "events")?;
                        let before = events.len();
                        events.retain(|e| !is_military_event(e));
                        if events.len() == before {
                            return Ok("课表里没有军训事件。".into());
                        }
                        self.save_announce(user, &group, &name, &old, &new).await?;
                        return Ok("已移除军训事件，推送恢复为普通课表。\n推到群里：/确认\n弄错了：/撤销".into());
                    }
                    /* /军训 [日期]：该日军训日报预览；无参 = 总览 + 今天（或首日） */
                    other => {
                        let Some(ev) = military_event(&old) else {
                            return Ok("还没有军训安排。录入：{\"cmd\":\"set_military\",\"military\":{…}}，或整表重传带 events.schedule 的课表。".into());
                        };
                        let date = match other {
                            None => today.format("%Y-%m-%d").to_string(),
                            Some(d) => parse_command_date(Some(&d.to_owned()), today)?.format("%Y-%m-%d").to_string(),
                        };
                        /* 总览行 */
                        let (s, e) = (ev["start"].as_str().unwrap_or(""), ev["end"].as_str().unwrap_or(""));
                        let unit = ev.get("unit").and_then(Value::as_str);
                        let total = (NaiveDate::parse_from_str(e, "%Y-%m-%d")? - NaiveDate::parse_from_str(s, "%Y-%m-%d")?).num_days() + 1;
                        let shown = self.render_to_c2c(user, Job::new(&old, &date, Mode::Day).force(), Some(reply)).await?;
                        return Ok(format!(
                            "军训 {s} ~ {e}（共 {total} 天）{}{}",
                            unit.map(|u| format!("，{u}")).unwrap_or_default(),
                            if shown { String::new() } else { format!("，{date} 不在军训期内") }
                        ));
                    }
                }
            }
            _ => unreachable!(),
        }
    }

    async fn resolve_added_course(&self, group: &GroupOpenId, words: &[String]) -> Result<(String, String, String)> {
        let (_, table) = self.load_table(group).await?;
        let courses = table.get("courses").and_then(Value::as_array).ok_or_else(|| anyhow!("课表 courses 格式错误"))?;
        let mut match_result = None;
        for split in (1..=words.len()).rev() {
            let query = normalize_course_name(&words[..split].join(""));
            let names: std::collections::BTreeSet<_> = courses
                .iter()
                .filter_map(|c| c.get("name").and_then(Value::as_str))
                .filter(|name| normalize_course_name(name).contains(&query))
                .collect();
            if names.len() == 1 {
                let name = *names.first().unwrap();
                let source = courses.iter().find(|c| c.get("name").and_then(Value::as_str) == Some(name)).unwrap();
                match_result = Some((
                    name.to_owned(),
                    source.get("location").and_then(Value::as_str).unwrap_or("").to_owned(),
                    source.get("teacher").and_then(Value::as_str).unwrap_or("").to_owned(),
                    split,
                ));
                break;
            }
        }
        if let Some((name, default_location, default_teacher, used)) = match_result {
            let extra = &words[used..];
            Ok((name, extra.first().cloned().unwrap_or(default_location), extra.get(1).cloned().unwrap_or(default_teacher)))
        } else {
            let name = words.first().ok_or_else(|| anyhow!("缺课名"))?.clone();
            Ok((name, words.get(1).cloned().unwrap_or_default(), words.get(2).cloned().unwrap_or_default()))
        }
    }

    async fn save_announce(&self, user: &C2cOpenId, group: &GroupOpenId, name: &str, old: &Value, new: &Value) -> Result<()> {
        self.db.set_timetable(group.as_str(), name, &serde_json::to_string(new)?).await?;
        self.record_announce(user, group, old).await
    }

    async fn record_announce(&self, user: &C2cOpenId, group: &GroupOpenId, old: &Value) -> Result<()> {
        let previous = self.db.latest_pending_for_group(user.as_str(), "announce", group.as_str()).await?;
        let baseline = previous.as_ref().and_then(|p| p.payload.get("old")).cloned().unwrap_or_else(|| old.clone());
        if let Some(p) = previous {
            let _ = self.db.take_pending(&p.id, user.as_str()).await?;
        }
        self.db
            .put_pending(&Pending {
                id: Self::pending_id(),
                c2c_openid: user.as_str().into(),
                group_openid: group.as_str().into(),
                kind: "announce".into(),
                payload: serde_json::json!({"old": baseline, "date": self.today()}),
                expires_at: db::now() + PENDING_TTL,
            })
            .await?;
        Ok(())
    }

    async fn preview_changes(&self, user: &C2cOpenId, reply: &Reply<'_>, old: &Value, new: &Value, target: &str) -> Result<()> {
        let today = self.today();
        let time = self.now_hm();
        let shown = self.render_to_c2c(user, Job::new(new, &today, Mode::Changes).old(old).time(&time).target(target), Some(reply)).await?;
        if !shown {
            let _ = self.render_to_c2c(user, Job::new(new, target, Mode::Day), Some(reply)).await?;
        }
        Ok(())
    }

    async fn cmd_adjust(&self, group: &GroupOpenId, today: NaiveDate, days: u32) -> Result<String> {
        let (name, table) = self.load_table(group).await?;
        let from = today.format("%Y-%m-%d").to_string();
        let until = (today + Duration::days(days as i64)).format("%Y-%m-%d").to_string();
        let in_range = |s: &str| s >= from.as_str() && s < until.as_str();
        let mut rows: Vec<(String, String)> = Vec::new();
        for swap in table.get("swaps").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(date), Some(as_date)) = (swap.get("date").and_then(Value::as_str), swap.get("as").and_then(Value::as_str)) {
                if in_range(date) {
                    rows.push((date.into(), format!("补课（补 {} 的课）", as_date)));
                }
            }
        }
        let extras = table.get("extras").and_then(Value::as_array).cloned().unwrap_or_default();
        for item in &extras {
            if let (Some(date), Some(course)) = (item.get("date").and_then(Value::as_str), item.get("name").and_then(Value::as_str)) {
                if in_range(date) {
                    let start = item.get("startNode").and_then(Value::as_u64).unwrap_or(0) as u32;
                    let end = start + item.get("step").and_then(Value::as_u64).unwrap_or(1) as u32 - 1;
                    rows.push((date.into(), format!("加课 {course} {}", node_text(start, end))));
                }
            }
        }
        for event in table.get("events").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(start), Some(end), Some(event_name)) = (
                event.get("start").and_then(Value::as_str),
                event.get("end").and_then(Value::as_str),
                event.get("name").and_then(Value::as_str),
            ) {
                if start < until.as_str() && end >= from.as_str() {
                    rows.push((start.max(from.as_str()).to_owned(), format!("事件 {event_name}")));
                }
            }
        }
        let cancel_dates: std::collections::BTreeSet<_> = table
            .get("cancels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|x| x.get("date").and_then(Value::as_str).filter(|d| in_range(d)).map(str::to_owned))
            .collect();
        for date in cancel_dates {
            let schedule = self.render.schedule_day_opts(&table, &date, true).await?;
            let mut by_class = std::collections::BTreeMap::<(String, u32, u32), std::collections::BTreeSet<u32>>::new();
            for cancel in table
                .get("cancels")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|x| x.get("date").and_then(Value::as_str) == Some(date.as_str()))
            {
                let node = cancel.get("node").and_then(Value::as_u64).unwrap_or(0) as u32;
                let course = schedule.classes.iter().find(|c| c.source == "regular" && c.start_node <= node && node <= c.end_node);
                if let Some(course) = course {
                    by_class.entry((course.name.clone(), course.start_node, course.end_node)).or_default().insert(node);
                }
            }
            for ((course, _, _), nodes) in by_class {
                let mut range_start = None;
                let mut previous = None;
                for node in nodes.into_iter().chain(std::iter::once(u32::MAX)) {
                    if let Some(last) = previous {
                        if node != last + 1 {
                            rows.push((date.clone(), format!("停课 {course} {}", node_text(range_start.unwrap(), last))));
                            range_start = None;
                        }
                    }
                    if node != u32::MAX && range_start.is_none() {
                        range_start = Some(node);
                    }
                    previous = (node != u32::MAX).then_some(node);
                }
            }
        }
        if rows.is_empty() {
            return Ok(format!("接下来 {days} 天没有调整"));
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        Ok(format!(
            "课表「{name}」接下来 {days} 天的调整：\n{}",
            rows.into_iter().map(|(d, text)| format!("{} {}", format_date_string(&d), text)).collect::<Vec<_>>().join("\n")
        ))
    }

    async fn cmd_settings(&self, user: &C2cOpenId, cmd: &Cmd) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        self.authorize_write(user, &group).await?;
        let mut s = self.db.settings_of(group.as_str()).await?;
        if let Some(v) = &cmd.morning {
            parse_hm(v).ok_or_else(|| anyhow!("morning 格式 HH:MM"))?;
            s.morning = v.trim().into();
        }
        if let Some(v) = &cmd.evening {
            parse_hm(v).ok_or_else(|| anyhow!("evening 格式 HH:MM"))?;
            s.evening = v.trim().into();
        }
        if let Some(v) = &cmd.weekly {
            parse_weekly(v).ok_or_else(|| anyhow!("weekly 格式如 SUN 20:00"))?;
            s.weekly = v.trim().into();
        }
        if let Some(v) = cmd.enabled {
            s.enabled = v;
        }
        if let Some(v) = cmd.lead {
            if v > 120 {
                bail!("lead 应在 0~120 分钟");
            }
            s.lead = v;
        }
        if let Some(v) = cmd.lead_first {
            if v > 120 {
                bail!("lead_first 应在 0~120 分钟");
            }
            s.lead_first = v;
        }
        self.db.put_settings(&s).await?;
        Ok(describe_settings(&s))
    }

    /// 单聊 `/test`：立刻把今天的早报 / 晚报 / 周报 / 下节课（按当前时刻）都推到群，验证推送通路；不记 sent_log，不影响定时推送。
    async fn cmd_test(&self, user: &C2cOpenId, g: Option<&Value>) -> Result<String> {
        let group = self.resolve_group(user, g).await?;
        self.authorize_write(user, &group).await?;
        let (name, table) = self.load_table(&group).await?;
        let date = self.today();
        let hm = Utc::now().with_timezone(&self.tz).format("%H:%M").to_string();
        let mut lines = vec![format!("测试推送「{name}」{date} → 群 {}", group.as_str())];
        for mode in [Mode::Day, Mode::Evening, Mode::Week, Mode::Next] {
            let r = match self.render_and_send(&group, Job::new(&table, &date, mode).time(&hm).force()).await {
                Ok(Outcome::Sent(_)) => "已发".to_owned(),
                Ok(Outcome::Skipped) => "无内容".to_owned(),
                Err(e) => format!("失败 {e:#}"),
            };
            lines.push(format!("{} {r}", mode_cn(mode)));
        }
        Ok(lines.join("\n"))
    }

    async fn cmd_status(&self, user: &C2cOpenId, cmd: &Cmd) -> Result<String> {
        let group = self.resolve_group(user, cmd.group.as_ref()).await?;
        if cmd.mode.as_deref() == Some("debug") {
            return self.status_debug(&group, cmd.days.unwrap_or(7).clamp(1, 14)).await;
        }
        self.status_of(&group).await
    }

    /// `{"cmd":"status","mode":"debug","days":7}`：逐日列出接下来 N 天每一节课（来源：常规 / 临时加课）、当天特殊状态（补课 / 假期 / 事件），
    /// 以及每一条计划推送（早报 / 晚报 / 周报 / 每节下节课）的触发时刻、窗口、内容和已发 / 跳过 / 失败状态。
    /// 计算与调度器共用同一套函数（`/schedule`、`next_fires`、`grace`），所以这里列的就是实际会发的。
    async fn status_debug(&self, group: &GroupOpenId, days: u32) -> Result<String> {
        let s = self.db.settings_of(group.as_str()).await?;
        let now = Utc::now().with_timezone(&self.tz);
        let today = now.date_naive();
        let mut out = vec![format!(
            "【debug】现在 {} 周{}",
            now.format("%Y-%m-%d %H:%M %Z"),
            WEEKDAYS[today.weekday().num_days_from_monday() as usize]
        )];
        let Some((name, json)) = self.db.timetable_of(group.as_str()).await? else {
            out.push("未设置课表，什么都不会推。".into());
            out.push(describe_settings(&s));
            return Ok(out.join("\n"));
        };
        let table: Value = serde_json::from_str(&json)?;
        let start = table.get("startDate").and_then(Value::as_str).unwrap_or("?");
        let total = table.get("totalWeeks").and_then(Value::as_u64).unwrap_or(0);
        let count = |k: &str| table.get(k).and_then(Value::as_array).map_or(0, Vec::len);
        out.push(format!(
            "课表「{name}」开学 {start}，共 {total} 周；课程 {} 条，事件 {} 条，补课 {} 条，临时加课 {} 条",
            count("courses"),
            count("events"),
            count("swaps"),
            count("extras")
        ));
        for k in ["events", "swaps", "extras"] {
            if let Some(a) = table.get(k).and_then(Value::as_array).filter(|a| !a.is_empty()) {
                out.push(format!("  {k}: {}", serde_json::to_string(a)?));
            }
        }
        out.push(describe_settings(&s));
        let lead = Lead { first: s.lead_first, within: s.lead };
        let weekly = parse_weekly(&s.weekly);
        let sent = self.db.sent_since(group.as_str(), &today.format("%Y-%m-%d").to_string()).await?;
        let status_of = |date: &str, kind: &str| -> Option<String> {
            sent.iter().find(|r| r.date == date && r.kind == kind).map(|r| {
                let at = chrono::DateTime::<Utc>::from_timestamp(r.sent_at, 0)
                    .map(|t| t.with_timezone(&self.tz).format("%H:%M").to_string())
                    .unwrap_or_default();
                match r.status.as_str() {
                    "sent" => format!("✓ 已发 {at}"),
                    "skipped" => format!("– 无内容跳过 {at}"),
                    "failed" => format!("✗ 失败 {at} {}", r.error.clone().unwrap_or_default()),
                    o => format!("{o} {at}"),
                }
            })
        };
        let local = |d: NaiveDate, t: chrono::NaiveTime| self.tz.from_local_datetime(&d.and_time(t)).single();
        for i in 0..days as i64 {
            let d = today + Duration::days(i);
            let ds = d.format("%Y-%m-%d").to_string();
            let day = self.render.schedule_day(&table, &ds).await.with_context(|| format!("schedule {ds}"))?;
            let tomorrow = self.render.schedule_day(&table, &(d + Duration::days(1)).format("%Y-%m-%d").to_string()).await?;
            let wk = NaiveDate::parse_from_str(start, "%Y-%m-%d").map(|st| (d - st).num_days().div_euclid(7) + 1).ok();
            let label = match i {
                0 => "今天",
                1 => "明天",
                _ => "",
            };
            out.push(String::new());
            out.push(format!(
                "■ {ds} 周{}{}{}{}",
                WEEKDAYS[d.weekday().num_days_from_monday() as usize],
                wk.map(|w| format!(" 第 {w} 周")).unwrap_or_default(),
                if label.is_empty() { String::new() } else { format!(" （{label}）") },
                if day.note.is_empty() { String::new() } else { format!(" — {}", day.note) }
            ));
            if day.classes.is_empty() {
                out.push("  课：无".into());
            }
            for c in &day.classes {
                let src = match c.source.as_str() { "extra" => " [临时加课]", "event" => " [军训]", _ => "" };
                out.push(format!(
                    "  课：{}–{} {} {}{}{src}",
                    c.start,
                    c.end,
                    c.periods,
                    c.name,
                    if c.location.is_empty() { String::new() } else { format!(" @{}", c.location) }
                ));
            }
            if !s.enabled {
                out.push("  推送：已关闭，当天不推任何内容".into());
                continue;
            }
            /* (时刻, 描述) */
            let mut pushes: Vec<(chrono::NaiveTime, String)> = vec![];
            if let Some(t) = parse_hm(&s.morning) {
                let content =
                    if day.push.morning { format!("今日课表 {} 节", day.classes.len()) } else { "无内容→不发(204)".to_owned() };
                let win = local(d, t).map(|at| format!("窗口到 {}", (at + grace(Mode::Day)).format("%H:%M"))).unwrap_or_default();
                pushes.push((
                    t,
                    format!("早报 → {content}（{win}）{}", status_of(&ds, Mode::Day.as_str()).map(|x| format!(" {x}")).unwrap_or_default()),
                ));
            }
            if let Some(t) = parse_hm(&s.evening) {
                let content = if !day.push.evening {
                    "无内容→不发(204)".to_owned()
                } else {
                    format!(
                        "明日课表 {} 节{}",
                        tomorrow.classes.len(),
                        if tomorrow.note.is_empty() { String::new() } else { format!("，{}", tomorrow.note) }
                    )
                };
                let win = local(d, t).map(|at| format!("窗口到 {}", (at + grace(Mode::Evening)).format("%H:%M"))).unwrap_or_default();
                pushes.push((
                    t,
                    format!(
                        "晚报 → {content}（{win}）{}",
                        status_of(&ds, Mode::Evening.as_str()).map(|x| format!(" {x}")).unwrap_or_default()
                    ),
                ));
            }
            if let Some((_, t)) = weekly.filter(|(wd, _)| *wd == d.weekday()) {
                let win = local(d, t).map(|at| format!("窗口到 {}", (at + grace(Mode::Week)).format("%H:%M"))).unwrap_or_default();
                pushes.push((
                    t,
                    format!(
                        "周报 → {}（{win}）{}",
                        if day.push.week { "下周课表" } else { "下周无内容→不发(204)" },
                        status_of(&ds, Mode::Week.as_str()).map(|x| format!(" {x}")).unwrap_or_default()
                    ),
                ));
            }
            if lead.enabled() {
                let classes: Vec<_> = day.classes.iter().filter_map(|c| Some((parse_hm(&c.start)?, parse_hm(&c.end)?))).collect();
                for f in next_fires(lead, &classes) {
                    let c = day.classes.iter().find(|c| parse_hm(&c.start) == Some(f.start));
                    let early = if f.kind.ends_with(":early") { "段首提前推 " } else { "" };
                    pushes.push((
                        f.fire,
                        format!(
                            "下节课 {early}→ {} {}（窗口到 {}）{}",
                            f.start.format("%H:%M"),
                            c.map(|c| c.name.as_str()).unwrap_or("?"),
                            f.until.format("%H:%M"),
                            status_of(&ds, &f.kind).map(|x| format!(" {x}")).unwrap_or_default()
                        ),
                    ));
                }
            }
            pushes.sort_by_key(|(t, _)| *t);
            if pushes.is_empty() {
                out.push("  推：无".into());
            }
            for (t, desc) in pushes {
                let past = i == 0 && t <= now.time();
                out.push(format!(
                    "  推：{} {desc}{}",
                    t.format("%H:%M"),
                    if past && !desc.contains('✓') && !desc.contains('–') && !desc.contains('✗') {
                        " （已过时刻，未记录：当时机器人可能未运行或推送当时未开）"
                    } else {
                        ""
                    }
                ));
            }
        }
        if let Some((mode, at)) = next_fire(now, &s.morning, &s.evening, &s.weekly).filter(|_| s.enabled) {
            out.push(String::new());
            out.push(format!("下一条定时推送：{} {}", at.format("%m-%d %H:%M"), mode_cn(mode)));
        }
        Ok(out.join("\n"))
    }

    async fn cmd_status_all(&self, user: &C2cOpenId) -> Result<String> {
        let b = self.db.bindings_of(user.as_str()).await?;
        if b.is_empty() {
            return Ok("还没有绑定任何群。发 /bind 获取绑定码。".into());
        }
        let mut out = Vec::new();
        for (i, x) in b.iter().enumerate() {
            out.push(format!("【{}】{}", i + 1, self.status_of(&GroupOpenId::new(&x.group_openid)).await?));
        }
        Ok(out.join("\n\n"))
    }

    async fn status_of(&self, group: &GroupOpenId) -> Result<String> {
        let s = self.db.settings_of(group.as_str()).await?;
        let now = Utc::now().with_timezone(&self.tz);
        let mut lines = vec![];
        match self.db.timetable_of(group.as_str()).await? {
            Some((name, json)) => {
                let t: Value = serde_json::from_str(&json)?;
                let week = t
                    .get("startDate")
                    .and_then(Value::as_str)
                    .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                    .map(|start| (now.date_naive() - start).num_days().div_euclid(7) + 1);
                let total = t.get("totalWeeks").and_then(Value::as_u64).unwrap_or(0);
                lines.push(match week {
                    Some(w) if w >= 1 && (w as u64) <= total => format!("课表「{name}」第 {w}/{total} 周"),
                    Some(w) if w < 1 => format!("课表「{name}」未开学（{} 周后开始）", (1 - w)),
                    _ => format!("课表「{name}」学期已结束"),
                });
            }
            None => lines.push("未设置课表".into()),
        }
        lines.push(describe_settings(&s));
        if s.enabled {
            if let Some((mode, at)) = next_fire(now, &s.morning, &s.evening, &s.weekly) {
                lines.push(format!("下次推送：{} {}", at.format("%m-%d %H:%M"), mode_cn(mode)));
            }
        }
        let recent = self.db.recent_sent(group.as_str(), 5).await?;
        if !recent.is_empty() {
            lines.push("最近：".into());
            for r in recent {
                let at = chrono::DateTime::<Utc>::from_timestamp(r.sent_at, 0)
                    .map(|t| t.with_timezone(&self.tz).format("%m-%d %H:%M").to_string())
                    .unwrap_or_default();
                let status = match r.status.as_str() {
                    "sent" => "已发".to_owned(),
                    "skipped" => "无内容".to_owned(),
                    "failed" => format!("失败 {}", r.error.unwrap_or_default()),
                    o => o.to_owned(),
                };
                lines.push(format!("  {at} {} {} {}", r.date, kind_cn(&r.kind), status));
            }
        }
        Ok(lines.join("\n"))
    }

    async fn cmd_confirm(&self, user: &C2cOpenId, id: Option<&str>) -> Result<String> {
        let p = match id {
            Some(id) => self.db.take_pending(id, user.as_str()).await?.ok_or_else(|| anyhow!("{id} 不存在或已过期"))?,
            None => {
                let latest = self.db.latest_pending(user.as_str(), None).await?.ok_or_else(|| anyhow!("没有可确认的待处理事项"))?;
                self.db.take_pending(&latest.id, user.as_str()).await?.ok_or_else(|| anyhow!("待处理事项已过期"))?
            }
        };
        let group = GroupOpenId::new(&p.group_openid);
        self.authorize_write(user, &group).await?;
        let date = p.payload.get("date").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| self.today());
        match p.kind.as_str() {
            "change" => {
                let new = p.payload.get("table").cloned().ok_or_else(|| anyhow!("pending 损坏"))?;
                let (name, old) = self.load_table(&group).await?;
                let name = if table_name(&new) == "课表" { name } else { table_name(&new) };
                self.db.set_timetable(group.as_str(), &name, &serde_json::to_string(&new)?).await?;
                let today = self.today();
                let _ = self.db.claim_send(group.as_str(), &today, "changes").await;
                let hm = self.now_hm();
                match self.render_and_send(&group, Job::new(&new, &date, Mode::Changes).old(&old).time(&hm).force()).await {
                    Ok(Outcome::Sent(mid)) => {
                        self.db.finish_send(group.as_str(), &today, "changes", "sent", Some(&mid), None).await?;
                        Ok("课表已替换，调课通知已推送到群。".into())
                    }
                    Ok(Outcome::Skipped) => {
                        self.db.finish_send(group.as_str(), &today, "changes", "skipped", None, None).await?;
                        Ok("课表已替换；未来 8 天无差异，未推送。".into())
                    }
                    Err(e) => {
                        self.db.finish_send(group.as_str(), &today, "changes", "failed", None, Some(&format!("{e:#}"))).await?;
                        Err(e.context("课表已替换，但推送失败"))
                    }
                }
            }
            "notice" => {
                let text = p.payload.get("text").and_then(Value::as_str).unwrap_or_default();
                let (_, table) = self.load_table(&group).await?;
                match self.render_and_send(&group, Job::new(&table, &date, Mode::Notice).text(text).force()).await? {
                    Outcome::Sent(_) => Ok("通知已推送到群。".into()),
                    Outcome::Skipped => Ok("渲染服务未产出图片，未推送。".into()),
                }
            }
            "announce" => {
                let old = p.payload.get("old").cloned().ok_or_else(|| anyhow!("pending 损坏"))?;
                let (_, current) = self.load_table(&group).await?;
                let today = self.today();
                let targets: Vec<_> = changed_dates(&old, &current).into_iter().filter(|d| d >= &today).take(6).collect();
                let mut sent = 0usize;
                for target in targets {
                    let time = self.now_hm();
                    let job = Job::new(&current, &today, Mode::Changes).old(&old).time(&time).target(&target).force();
                    if matches!(self.render_and_send(&group, job).await?, Outcome::Sent(_)) {
                        sent += 1;
                    }
                }
                Ok(if sent == 0 { "没有需要推送的调整".into() } else { format!("已推送 {sent} 张调课图到群") })
            }
            other => bail!("未知待确认类型 {other}"),
        }
    }

    async fn cmd_cancel(&self, user: &C2cOpenId, id: Option<&str>) -> Result<String> {
        let pending = match id {
            Some(id) => self.db.take_pending(id, user.as_str()).await?,
            None => {
                let Some(latest) = self.db.latest_pending(user.as_str(), None).await? else {
                    return Ok("没有可放弃的待处理事项".into());
                };
                self.db.take_pending(&latest.id, user.as_str()).await?
            }
        };
        Ok(pending.map(|p| format!("已放弃 {}。", p.id)).unwrap_or_else(|| "待处理事项不存在或已过期。".into()))
    }
}

fn table_name(t: &Value) -> String {
    t.get("tableName").or_else(|| t.get("name")).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).unwrap_or("课表").to_owned()
}

/// `H:MM` / `HH:MM` → `HH:MM`。
fn norm_hm(s: &str) -> Option<String> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// `19:30-20:30` / `19:30~20:30` / `19:30到20:30`；单时刻（熄灯 22:30）返回 (t,t)。
fn parse_hm_range(s: &str) -> Option<(String, String)> {
    let t = s.replace(['~', '–', '—', '到'], "-");
    match t.split_once('-') {
        Some((a, b)) => {
            let (a, b) = (norm_hm(a)?, norm_hm(b)?);
            (b > a).then_some((a, b))
        }
        None => norm_hm(&t).map(|v| (v.clone(), v)),
    }
}

/// 当前课表里的军训事件（带 schedule/units 或名为「军训」）。
fn is_military_event(e: &Value) -> bool {
    e.get("schedule").is_some() || e.get("units").is_some() || e.get("name").and_then(Value::as_str) == Some("军训")
}
fn military_event(table: &Value) -> Option<&Value> {
    table.get("events").and_then(Value::as_array)?.iter().find(|e| is_military_event(e))
}
fn military_event_mut(table: &mut Value) -> Option<&mut Value> {
    table.get_mut("events").and_then(Value::as_array_mut)?.iter_mut().find(|e| is_military_event(e))
}
/// 事件某天实际生效的军训块：schedule[date] 优先，否则 units[unit][date]；None = 无数据（区别于 []= 休整）。
fn event_blocks<'a>(ev: &'a Value, date: &str) -> Option<&'a Vec<Value>> {
    ev.get("schedule")
        .and_then(|m| m.get(date))
        .or_else(|| ev.get("units")?.get(ev.get("unit")?.as_str()?)?.get(date))
        .and_then(Value::as_array)
}
fn event_schedule_mut<'a>(ev: &'a mut Value) -> Result<&'a mut serde_json::Map<String, Value>> {
    let sch = ev.as_object_mut().ok_or_else(|| anyhow!("events 格式错误"))?.entry("schedule").or_insert_with(|| Value::Object(Default::default()));
    sch.as_object_mut().ok_or_else(|| anyhow!("schedule 应为对象（日期 → 军训项数组）"))
}
/// `/军训 停` 选择器：上午 / 下午 / 晚上，或按名称包含。
fn mil_sel_match(b: &Value, sel: &str) -> bool {
    if matches!(sel, "上午" | "下午" | "晚上") {
        let start = b
            .get("start")
            .and_then(Value::as_str)
            .and_then(norm_hm)
            .and_then(|s| parse_hm(&s))
            .map(|t| t.hour() * 60 + t.minute())
            .unwrap_or(0);
        return match sel {
            "上午" => start < 12 * 60 + 30,
            "下午" => (12 * 60 + 30..17 * 60 + 50).contains(&start),
            _ => start >= 17 * 60 + 50,
        };
    }
    b.get("name").and_then(Value::as_str).is_some_and(|n| n.contains(sel))
}

/// 校验单个事件：基础 {name,start,end} + 可选军训字段（schedule/units/routine/unit）。
fn validate_event(e: &Value) -> Result<()> {
    let name = e.get("name").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or_else(|| anyhow!("事件缺 name"))?;
    let start = e.get("start").and_then(Value::as_str).ok_or_else(|| anyhow!("事件「{name}」缺 start"))?;
    let end = e.get("end").and_then(Value::as_str).unwrap_or(start);
    let sd = NaiveDate::parse_from_str(start, "%Y-%m-%d").map_err(|_| anyhow!("事件「{name}」start 格式 YYYY-MM-DD：{start}"))?;
    let ed = NaiveDate::parse_from_str(end, "%Y-%m-%d").map_err(|_| anyhow!("事件「{name}」end 格式 YYYY-MM-DD：{end}"))?;
    if ed < sd {
        bail!("事件「{name}」end 早于 start");
    }
    let check_blocks = |date: &str, arr: &Vec<Value>| -> Result<()> {
        let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| anyhow!("事件「{name}」schedule 日期格式：{date}"))?;
        if d < sd || d > ed {
            bail!("事件「{name}」{date} 不在 {start}~{end} 内");
        }
        for (i, b) in arr.iter().enumerate() {
            let bn = b.get("name").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or_else(|| anyhow!("事件「{name}」{date} 第 {} 项缺名称", i + 1))?;
            let s = b.get("start").and_then(Value::as_str).and_then(norm_hm).ok_or_else(|| anyhow!("事件「{name}」{date}「{bn}」start 格式 HH:MM"))?;
            let t = b.get("end").and_then(Value::as_str).and_then(norm_hm).ok_or_else(|| anyhow!("事件「{name}」{date}「{bn}」end 格式 HH:MM"))?;
            if t <= s {
                bail!("事件「{name}」{date}「{bn}」end 不晚于 start");
            }
        }
        Ok(())
    };
    if let Some(sch) = e.get("schedule") {
        let m = sch.as_object().ok_or_else(|| anyhow!("事件「{name}」schedule 应为对象（日期 → 军训项数组）"))?;
        for (d, v) in m {
            check_blocks(d, v.as_array().ok_or_else(|| anyhow!("事件「{name}」schedule[{d}] 应为数组"))?)?;
        }
    }
    if let Some(units) = e.get("units") {
        let m = units.as_object().ok_or_else(|| anyhow!("事件「{name}」units 应为对象（营 → 日期表）"))?;
        for (u, days) in m {
            let dm = days.as_object().ok_or_else(|| anyhow!("事件「{name}」units[{u}] 应为对象"))?;
            for (d, v) in dm {
                check_blocks(d, v.as_array().ok_or_else(|| anyhow!("事件「{name}」units[{u}][{d}] 应为数组"))?)?;
            }
        }
        if let Some(u) = e.get("unit").and_then(Value::as_str) {
            if !m.contains_key(u) {
                bail!("事件「{name}」unit「{u}」不在 units 里（可选：{}）", m.keys().cloned().collect::<Vec<_>>().join("、"));
            }
        }
    }
    if let Some(r) = e.get("routine") {
        for (i, x) in r.as_array().ok_or_else(|| anyhow!("事件「{name}」routine 应为数组"))?.iter().enumerate() {
            let rn = x.get("name").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or_else(|| anyhow!("事件「{name}」routine 第 {} 项缺名称", i + 1))?;
            let s = x.get("start").and_then(Value::as_str).and_then(norm_hm).ok_or_else(|| anyhow!("routine「{rn}」start 格式 HH:MM"))?;
            if let Some(t) = x.get("end").and_then(Value::as_str) {
                let t = norm_hm(t).ok_or_else(|| anyhow!("routine「{rn}」end 格式 HH:MM"))?;
                if t < s {
                    bail!("routine「{rn}」end 早于 start");
                }
            }
        }
    }
    Ok(())
}

fn validate_events(t: &Value) -> Result<()> {
    for (i, e) in t.get("events").and_then(Value::as_array).into_iter().flatten().enumerate() {
        validate_event(e).with_context(|| format!("events[{i}]"))?;
    }
    Ok(())
}

/// 渲染服务需要的最小字段。
pub fn validate_table(t: &Value) -> Result<()> {
    let o = t.as_object().ok_or_else(|| anyhow!("课表应为 JSON 对象"))?;
    let start = o.get("startDate").and_then(Value::as_str).ok_or_else(|| anyhow!("缺 startDate"))?;
    chrono::NaiveDate::parse_from_str(start, "%Y-%m-%d").map_err(|_| anyhow!("startDate 格式 YYYY-MM-DD"))?;
    let weeks = o.get("totalWeeks").and_then(Value::as_u64).ok_or_else(|| anyhow!("缺 totalWeeks"))?;
    if !(1..=60).contains(&weeks) {
        bail!("totalWeeks 应在 1~60");
    }
    let slots = o.get("timeSlots").and_then(Value::as_array).ok_or_else(|| anyhow!("缺 timeSlots"))?;
    if slots.is_empty() {
        bail!("timeSlots 为空");
    }
    let courses = o.get("courses").and_then(Value::as_array).ok_or_else(|| anyhow!("缺 courses"))?;
    for (i, c) in courses.iter().enumerate() {
        for k in ["name", "day", "startNode", "step", "weeks"] {
            if c.get(k).is_none() {
                bail!("courses[{i}] 缺 {k}");
            }
        }
    }
    validate_events(t)?;
    Ok(())
}

/// 新课表 JSON 里没写 events / swaps / extras / cancels 时沿用旧课表的（App 导出的 JSON 不带这几项）。
fn carry_over(old: &Value, new: &mut Value) {
    let Some(obj) = new.as_object_mut() else { return };
    for k in ["events", "swaps", "extras", "cancels"] {
        if !obj.contains_key(k) {
            if let Some(v) = old.get(k) {
                obj.insert(k.into(), v.clone());
            }
        }
    }
}

fn parse_text_command(text: &str) -> Option<(String, Vec<String>, Option<Value>)> {
    let normalized = text.trim().strip_prefix('/').unwrap_or(text.trim());
    let mut tokens: Vec<String> = normalized.split_whitespace().map(str::to_owned).collect();
    let mut group = None;
    if tokens.first().is_some_and(|t| parse_group_selector(t).is_some()) {
        group = tokens.first().and_then(|t| parse_group_selector(t));
        tokens.remove(0);
    }
    if tokens.len() > 1 && tokens.last().is_some_and(|t| parse_group_selector(t).is_some()) {
        group = tokens.last().and_then(|t| parse_group_selector(t));
        tokens.pop();
    }
    let command = tokens.first()?.trim_start_matches('/').to_owned();
    tokens.remove(0);
    Some((command, tokens, group))
}

fn parse_group_selector(token: &str) -> Option<Value> {
    token.strip_prefix('#')?.parse::<u64>().ok().filter(|n| *n > 0).map(Value::from)
}

fn is_text_command(command: &str) -> bool {
    matches!(command, "停课" | "调课" | "加课" | "补课" | "恢复" | "撤销" | "调整" | "通知" | "预览" | "确认" | "放弃" | "军训")
}

fn text_usage(command: &str) -> &'static str {
    match command {
        "停课" => "用法：/停课 <日期> [选择器]，例：/停课 明天 英语",
        "调课" => "用法：/调课 <日期> <选择器> 到 [新日期] [新节次] [新教室]，例：/调课 10-16 创新创业 到 10-13 5 2#A203",
        "加课" => "用法：/加课 <日期> <节次> <课名> [教室] [老师]，例：/加课 10-17 6-7 英语",
        "补课" => "用法：/补课 <日期> <原日期> [选择器]，例：/补课 10-17 10-14 英语",
        "恢复" => "用法：/恢复 <日期> [选择器]，例：/恢复 10-14 英语",
        "军训" => "用法：/军训 [日期] ｜ /军训 作息 ｜ /军训 营 四营 50连 ｜ /军训 加 <日期|每天> <起-止> <名称> [地点] ｜ /军训 停 <日期> [上午|下午|晚上|关键词] ｜ /军训 恢复 <日期> ｜ /军训 清",
        "通知" => "用法：/通知 <文字...>，例：/通知 明天 14:30 到大礼堂开会",
        _ => "",
    }
}

fn parse_command_date(token: Option<&String>, today: NaiveDate) -> Result<NaiveDate> {
    let token = token.ok_or_else(|| anyhow!("缺日期"))?;
    parse_date(token, today).ok_or_else(|| anyhow!("日期格式不正确：{token}"))
}

fn table_array_mut<'a>(table: &'a mut Value, key: &str) -> Result<&'a mut Vec<Value>> {
    let object = table.as_object_mut().ok_or_else(|| anyhow!("课表格式错误"))?;
    let value = object.entry(key).or_insert_with(|| Value::Array(Vec::new()));
    value.as_array_mut().ok_or_else(|| anyhow!("{key} 不是数组"))
}

fn add_cancel(table: &mut Value, date: &str, node: u32) -> Result<()> {
    let cancels = table_array_mut(table, "cancels")?;
    if !cancels
        .iter()
        .any(|x| x.get("date").and_then(Value::as_str) == Some(date) && x.get("node").and_then(Value::as_u64) == Some(node as u64))
    {
        cancels.push(serde_json::json!({"date": date, "node": node}));
    }
    Ok(())
}

fn stop_selected(table: &mut Value, date: &str, selected: &crate::text_cmd::SelectedClass) -> Result<()> {
    if selected.class.source == "extra" {
        if let Some(extras) = table.get_mut("extras").and_then(Value::as_array_mut) {
            extras.retain(|x| {
                !(x.get("date").and_then(Value::as_str) == Some(date)
                    && x.get("name").and_then(Value::as_str) == Some(selected.class.name.as_str())
                    && x.get("startNode").and_then(Value::as_u64) == Some(selected.class.start_node as u64))
            });
        }
    } else {
        for node in selected.start_node..=selected.end_node {
            add_cancel(table, date, node)?;
        }
    }
    Ok(())
}

fn apply_stop(table: &mut Value, date: &str, selected: &[crate::text_cmd::SelectedClass]) -> Result<()> {
    for item in selected {
        stop_selected(table, date, item)?;
    }
    Ok(())
}

fn split_move(tokens: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    const SEPARATORS: [&str; 6] = ["改到", "调到", "换到", "->", "→", "到"];
    for (index, token) in tokens.iter().enumerate() {
        let split = SEPARATORS
            .iter()
            .filter_map(|separator| {
                token.match_indices(separator).find_map(|(at, _)| {
                    let is_node_range = *separator == "到"
                        && token[..at].chars().next_back().is_some_and(|c| c.is_ascii_digit())
                        && token[at + separator.len()..].chars().next().is_some_and(|c| c.is_ascii_digit());
                    (!is_node_range).then_some((at, *separator))
                })
            })
            .min_by_key(|x| x.0);
        if let Some((at, separator)) = split {
            let mut left = tokens[..index].to_vec();
            let prefix = &token[..at];
            if !prefix.is_empty() {
                left.push(prefix.to_owned());
            }
            let suffix = &token[at + separator.len()..];
            let mut right = Vec::new();
            if !suffix.is_empty() {
                right.push(suffix.to_owned());
            }
            right.extend_from_slice(&tokens[index + 1..]);
            return Some((left, right));
        }
    }
    None
}

fn normalize_course_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).map(|c| if c.is_ascii() { c.to_ascii_lowercase() } else { c }).collect()
}

fn node_text(start: u32, end: u32) -> String {
    if start == end {
        format!("第 {start} 节")
    } else {
        format!("第 {start}–{end} 节")
    }
}

fn format_date(date: NaiveDate) -> String {
    format_date_string(&date.format("%Y-%m-%d").to_string())
}

fn format_date_string(date: &str) -> String {
    let Ok(d) = NaiveDate::parse_from_str(date, "%Y-%m-%d") else { return date.to_owned() };
    format!("{:02}/{:02} 周{}", d.month(), d.day(), WEEKDAYS[d.weekday().num_days_from_monday() as usize])
}

fn format_class_line(table: &Value, date: NaiveDate, class: &crate::render::Class, start: u32, end: u32) -> String {
    fn time_at<'a>(table: &'a Value, node: u32, key: &str) -> Option<&'a str> {
        table
            .get("timeSlots")?
            .as_array()?
            .iter()
            .find(|slot| slot.get("node").and_then(Value::as_u64) == Some(node as u64))?
            .get(key)?
            .as_str()
    }
    let start_time = time_at(table, start, "startTime").unwrap_or(&class.start);
    let end_time = time_at(table, end, "endTime").unwrap_or(&class.end);
    format!("{} {}–{} {}（{}）", format_date(date), start_time, end_time, class.name, node_text(start, end))
}

fn changed_dates(old: &Value, new: &Value) -> Vec<String> {
    fn grouped(table: &Value, key: &str) -> std::collections::BTreeMap<String, Vec<String>> {
        let mut groups = std::collections::BTreeMap::<String, Vec<String>>::new();
        for item in table.get(key).and_then(Value::as_array).into_iter().flatten() {
            let Some(date) = item.get("date").and_then(Value::as_str) else { continue };
            groups.entry(date.to_owned()).or_default().push(item.to_string());
        }
        for items in groups.values_mut() {
            items.sort();
            items.dedup();
        }
        groups
    }
    /* 事件（军训）按覆盖日期逐日展开签名：名称 / 营连 / 作息 / 当天生效块 —— 与渲染层 blocksOf 同一解析规则 */
    fn event_days(table: &Value) -> std::collections::BTreeMap<String, Vec<String>> {
        let mut groups = std::collections::BTreeMap::<String, Vec<String>>::new();
        for e in table.get("events").and_then(Value::as_array).into_iter().flatten() {
            let (Some(name), Some(s), Some(en)) = (
                e.get("name").and_then(Value::as_str),
                e.get("start").and_then(Value::as_str),
                e.get("end").and_then(Value::as_str),
            ) else {
                continue;
            };
            let (Ok(mut d), Ok(ed)) = (NaiveDate::parse_from_str(s, "%Y-%m-%d"), NaiveDate::parse_from_str(en, "%Y-%m-%d")) else {
                continue;
            };
            let unit = e.get("unit").and_then(Value::as_str).unwrap_or("");
            let routine = e.get("routine").map(|v| v.to_string()).unwrap_or_default();
            let mut guard = 0;
            while d <= ed && guard <= 420 {
                let ds = d.format("%Y-%m-%d").to_string();
                let blocks = e
                    .get("schedule")
                    .and_then(|m| m.get(&ds))
                    .or_else(|| e.get("units").and_then(|u| u.get(unit)).and_then(|m| m.get(&ds)))
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                groups.entry(ds).or_default().push(format!("{name}|{unit}|{routine}|{blocks}"));
                d += Duration::days(1);
                guard += 1;
            }
        }
        for v in groups.values_mut() {
            v.sort();
            v.dedup();
        }
        groups
    }
    let mut dates = std::collections::BTreeSet::new();
    for key in ["cancels", "extras", "swaps"] {
        let before = grouped(old, key);
        let after = grouped(new, key);
        dates.extend(before.keys().filter(|date| before.get(*date) != after.get(*date)).cloned());
        dates.extend(after.keys().filter(|date| before.get(*date) != after.get(*date)).cloned());
    }
    let (be, ae) = (event_days(old), event_days(new));
    dates.extend(be.keys().filter(|date| be.get(*date) != ae.get(*date)).cloned());
    dates.extend(ae.keys().filter(|date| be.get(*date) != ae.get(*date)).cloned());
    dates.into_iter().collect()
}

const WEEKDAYS: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];

/// 单条文本回复的长度上限（字符），超出按行切成多条被动回复（同一 msg_id 递增 msg_seq）。
const REPLY_CHUNK_CHARS: usize = 1500;

fn split_reply(text: &str, max: usize) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut cur_len = 0usize;
    for line in text.split('\n') {
        let n = line.chars().count();
        if cur_len > 0 && cur_len + 1 + n > max {
            out.push(std::mem::take(&mut cur));
            cur_len = 0;
        }
        if cur_len > 0 {
            cur.push('\n');
            cur_len += 1;
        }
        if n > max {
            let mut s: String = line.chars().take(max - 1).collect();
            s.push('…');
            cur.push_str(&s);
            cur_len += max;
        } else {
            cur.push_str(line);
            cur_len += n;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn describe_settings(s: &GroupSettings) -> String {
    let next = match (s.lead_first, s.lead) {
        (0, 0) => "关".to_owned(),
        (f, w) => format!("每节提前 {w} 分钟，午休后 / 晚饭后第一节另提前 {f} 分钟（0 = 不推）"),
    };
    format!("推送：{}\n早报 {} · 晚报 {} · 周报 {}\n下节课 {next}", if s.enabled { "开" } else { "关" }, s.morning, s.evening, s.weekly)
}

fn mode_cn(m: Mode) -> &'static str {
    match m {
        Mode::Day => "早报",
        Mode::Evening => "晚报",
        Mode::Week => "周报",
        Mode::Changes => "调课",
        Mode::Notice => "通知",
        Mode::Next => "下节课",
    }
}

/// sent_log 的 kind → 中文；「下节课」的 kind 是 `next:HH:MM`。
fn kind_cn(k: &str) -> String {
    if let Some(hm) = k.strip_prefix("next:") {
        return format!("下节课 {hm}");
    }
    Mode::parse(k).map(mode_cn).unwrap_or("?").to_owned()
}

impl App {
    /// 群里只处理 `@Bot /bind CODE` 和 `@Bot /ping`。其余群消息忽略。
    pub async fn handle_group_at(&self, m: &qqbot::event::GroupMessage) {
        info!(group = %m.group_openid.as_str(), member = %m.author.member_openid.as_str(), content = %m.content, "group @ message");
        if bind::is_group_ping(m.text()) {
            let bound = !self.db.binding_c2cs_of_group(m.group_openid.as_str()).await.unwrap_or_default().is_empty();
            let text = if bound { "在的，本群已绑定。" } else { "在的，本群还未绑定：管理员单聊我发 /bind。" };
            if let Err(e) = self.qq.send_group(&m.group_openid, &Message::text(text).reply_to(&m.id, 1)).await {
                warn!(error = %e, "reply group ping");
            }
            return;
        }
        let Some(code) = bind::parse_group_bind(m.text()) else {
            info!("group message is not /bind, ignored");
            return;
        };
        if let Err(e) = self.finish_bind(m, &code).await {
            warn!(error = %format!("{e:#}"), "bind failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_reply_by_lines() {
        assert_eq!(split_reply("短", 10), vec!["短"]);
        let chunks = split_reply("aaaa\nbbbb\ncccc\ndd", 9);
        assert_eq!(chunks, vec!["aaaa\nbbbb", "cccc\ndd"]);
        let long = split_reply(&"x".repeat(20), 8);
        assert_eq!(long, vec![format!("{}…", "x".repeat(7))]);
        assert!(split_reply("", 5).is_empty());
    }

    #[test]
    fn validate() {
        let ok = serde_json::json!({
            "startDate": "2026-08-31", "totalWeeks": 20,
            "timeSlots": [{"node":1,"startTime":"08:00","endTime":"08:40"}],
            "courses": [{"name":"x","day":1,"startNode":1,"step":1,"weeks":[1]}]
        });
        validate_table(&ok).unwrap();
        let bad = serde_json::json!({"startDate": "2026/1/1", "totalWeeks": 20, "timeSlots": [1], "courses": []});
        assert!(validate_table(&bad).is_err());
        assert_eq!(table_name(&ok), "课表");
    }

    #[test]
    fn cmd_parses_numeric_or_string_group() {
        let c: Cmd = serde_json::from_str(r#"{"cmd":"status","group":1}"#).unwrap();
        assert_eq!(c.group.unwrap().as_u64(), Some(1));
        let c: Cmd = serde_json::from_str(r#"{"cmd":"status","group":"ABC"}"#).unwrap();
        assert_eq!(c.group.unwrap().as_str(), Some("ABC"));
    }

    #[test]
    fn changed_dates_compares_normalized_per_date_sets() {
        let old = serde_json::json!({
            "cancels": [{"date":"2026-10-14","node":6},{"date":"2026-10-14","node":7}],
            "extras": [{"date":"2026-10-15","name":"英语","startNode":3}],
            "swaps": [{"date":"2026-10-17","as":"2026-10-10"}]
        });
        let new = serde_json::json!({
            "cancels": [{"node":7,"date":"2026-10-14"},{"node":6,"date":"2026-10-14"}],
            "extras": [{"date":"2026-10-15","name":"英语","startNode":3}],
            "swaps": [{"date":"2026-10-17","as":"2026-10-11"}]
        });
        assert_eq!(changed_dates(&old, &new), vec!["2026-10-17"]);

        let with_new_date = serde_json::json!({
            "cancels": [{"date":"2026-10-14","node":6}],
            "extras": [{"date":"2026-10-16","name":"补课","startNode":2}],
            "swaps": []
        });
        assert_eq!(changed_dates(&old, &with_new_date), vec!["2026-10-14", "2026-10-15", "2026-10-16", "2026-10-17"]);
    }

    #[test]
    fn text_commands_allow_binding_prefix_and_suffix_and_move_node_ranges() {
        assert_eq!(
            parse_text_command("#2 /停课 明天 英语").unwrap(),
            ("停课".into(), vec!["明天".into(), "英语".into()], Some(Value::from(2)))
        );
        assert_eq!(
            parse_text_command("/停课 明天 英语 #2").unwrap(),
            ("停课".into(), vec!["明天".into(), "英语".into()], Some(Value::from(2)))
        );
        assert_eq!(
            split_move(&["党史".into(), "6到7".into(), "到10-16".into(), "1".into(), "B101".into()]).unwrap(),
            (vec!["党史".into(), "6到7".into()], vec!["10-16".into(), "1".into(), "B101".into()])
        );
    }

    #[tokio::test]
    #[ignore = "生成 /home/ubuntu/work/after_cancel.json"]
    async fn write_after_cancel_sample() {
        use crate::render::Renderer;

        let table: Value = serde_json::from_str(&std::fs::read_to_string("/home/ubuntu/work/table12.json").unwrap()).unwrap();
        let date = "2026-10-14";
        let renderer = Renderer::new("http://127.0.0.1:8787").unwrap();
        let schedule = renderer.schedule_day(&table, date).await.unwrap();
        let selected = select_classes(&schedule.classes, &["英语".into()]).unwrap();
        let mut after = table;
        apply_stop(&mut after, date, &selected).unwrap();
        let nodes: std::collections::BTreeSet<_> = after
            .get("cancels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|x| x.get("date").and_then(Value::as_str) == Some(date))
            .filter_map(|x| x.get("node").and_then(Value::as_u64))
            .collect();
        assert!(nodes.contains(&6) && nodes.contains(&7));
        std::fs::write("/home/ubuntu/work/after_cancel.json", serde_json::to_vec_pretty(&after).unwrap()).unwrap();
    }
}
