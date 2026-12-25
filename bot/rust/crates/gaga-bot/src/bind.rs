//! 绑定：单聊 `/bind` 生成一次性绑定码；群里 `@Bot /bind CODE` 完成 群 ↔ 管理员单聊 的绑定。

use crate::app::App;
use crate::db;
use anyhow::Result;
use qqbot::api::Message;
use qqbot::event::{GroupMessage, MemberRole};
use rand::seq::IndexedRandom;
use sha2::{Digest, Sha256};
use tracing::info;

pub const CODE_TTL: i64 = 180;
const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

pub fn new_code() -> String {
    let mut rng = rand::rng();
    let mut s = String::with_capacity(14);
    for i in 0..12 {
        if i > 0 && i % 4 == 0 {
            s.push('-');
        }
        s.push(*ALPHABET.choose(&mut rng).unwrap() as char);
    }
    s
}

pub fn hash_code(code: &str) -> String {
    let norm: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    hex::encode(Sha256::digest(norm.as_bytes()))
}

/// 去掉 `<@!123>` / `<@123>` 这类 @ 占位符（部分客户端 / 事件会把 @ 机器人保留在 content 里）。
fn strip_mentions(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("<@") {
        out.push_str(&rest[..i]);
        match rest[i..].find('>') {
            Some(j) => rest = &rest[i + j + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 从群消息正文里抠出 `/bind CODE`：容忍 @ 占位符、有无斜杠、大小写、码中的空格 / 短横线。返回归一化后的码（仅字母数字）。
pub fn parse_group_bind(text: &str) -> Option<String> {
    let cleaned = strip_mentions(text);
    let t = cleaned.trim().trim_start_matches('/').trim_start();
    let rest = ["bind", "BIND", "Bind", "绑定"].iter().find_map(|k| t.strip_prefix(k))?;
    let code: String = rest.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    (code.len() >= 12).then_some(code)
}

/// 群里 `@机器人 /ping`（或 ping / 在吗）：用来确认群消息通路。
pub fn is_group_ping(text: &str) -> bool {
    let cleaned = strip_mentions(text);
    let t = cleaned.trim().trim_start_matches('/').trim();
    matches!(t.to_ascii_lowercase().as_str(), "ping" | "在吗" | "在不在" | "测试")
}

/// 单聊里直接绑最近加入的群的时限：机器人入群 30 分钟内。
pub const DIRECT_BIND_WINDOW: i64 = 30 * 60;

fn ago(secs: i64) -> String {
    if secs < 60 {
        "刚刚".into()
    } else if secs < 3600 {
        format!("{} 分钟前", secs / 60)
    } else if secs < 86400 {
        format!("{} 小时前", secs / 3600)
    } else {
        format!("{} 天前", secs / 86400)
    }
}

fn short(openid: &str) -> String {
    if openid.len() <= 8 {
        openid.to_owned()
    } else {
        format!("{}…{}", &openid[..4], &openid[openid.len() - 4..])
    }
}

impl App {
    /// 单聊里可直接绑的群：机器人刚被加进去（时限内）且还没人绑；超级管理员不限时。
    async fn direct_candidates(&self, c2c: &str) -> Result<Vec<db::SeenGroup>> {
        let now = db::now();
        let all = self.db.unbound_groups(10).await?;
        if self.cfg.is_super(c2c) {
            return Ok(all);
        }
        Ok(all.into_iter().filter(|g| g.via == "GROUP_ADD_ROBOT" && now - g.first_seen <= DIRECT_BIND_WINDOW).collect())
    }

    /// 单聊 `/bind`：发绑定码；如果机器人刚被加进某个群，同时给出“直接绑”的选项，不依赖群里 @ 消息。
    pub async fn start_bind(&self, c2c: &str) -> Result<String> {
        let code = new_code();
        self.db.put_challenge(&hash_code(&code), c2c, db::now() + CODE_TTL).await?;
        let mut s = format!("绑定码：{code}\n3 分钟内在目标群里发：\n@机器人 /bind {code}\n需要群主或管理员身份。");
        let cands = self.direct_candidates(c2c).await?;
        if !cands.is_empty() {
            let now = db::now();
            s.push_str("\n\n或直接在这里绑机器人刚加入的群：");
            for (i, g) in cands.iter().enumerate() {
                s.push_str(&format!("\n{}) 群 {}（{}入群）", i + 1, short(&g.group_openid), ago(now - g.first_seen)));
            }
            s.push_str("\n回复 /bind 1");
        } else {
            s.push_str("\n\n群里没反应时：先把机器人移出群再重新拉进来，然后在这里重发 /bind，可直接选群绑定。");
        }
        Ok(s)
    }

    /// 单聊 `/bind N`：绑 start_bind 列出的第 N 个候选群。
    pub async fn bind_direct(&self, c2c: &str, n: usize) -> Result<String> {
        let cands = self.direct_candidates(c2c).await?;
        if cands.is_empty() {
            return Ok(
                "没有可直接绑定的群：需要机器人在 30 分钟内被加进群且该群还没绑过。可以把机器人移出再拉回来，然后重发 /bind。".into()
            );
        }
        let Some(g) = cands.get(n.wrapping_sub(1)) else {
            return Ok(format!("没有序号 {n}，先发 /bind 看候选列表。"));
        };
        let group = g.group_openid.clone();
        let role = if self.cfg.is_super(c2c) { "super" } else { "c2c" };
        self.db.put_binding(&group, &format!("c2c:{c2c}"), c2c, role).await?;
        self.db.touch_group(&group, "bind", Some(true)).await?;
        let idx = self.db.bindings_of(c2c).await?.iter().position(|b| b.group_openid == group).map(|i| i + 1).unwrap_or(1);
        let _ = self.qq.send_group(&qqbot::GroupOpenId::new(&group), &Message::text("已绑定嘉嘉课程表，课表推送将发到本群。")).await;
        Ok(format!(
            "已绑定群 {}，序号 {idx}。\n下一步发课表：\n{{\"cmd\":\"set_timetable\",\"group\":{idx},\"url\":\"https://.../table.json\"}}",
            short(&group)
        ))
    }

    /// 群里 `@Bot /bind CODE`：校验身份并写入绑定，被动回复结果。
    pub async fn finish_bind(&self, m: &GroupMessage, code: &str) -> Result<()> {
        let group = &m.group_openid;
        let member = &m.author.member_openid;
        let reply = |text: &str| Message::text(text).reply_to(&m.id, 1);
        info!(group = %group.as_str(), member = %member.as_str(), "group bind attempt");

        let Some(c2c) = self.db.take_challenge(&hash_code(code)).await? else {
            self.qq.send_group(group, &reply("绑定码无效或已过期。")).await?;
            return Ok(());
        };

        let mut role = m.author.member_role.unwrap_or(MemberRole::Unknown);
        if role == MemberRole::Unknown {
            if let Ok(info) = self.qq.group_member(group, member).await {
                role = info.member_role;
            }
        }
        if !role.is_admin() && !self.cfg.is_super(&c2c) {
            self.qq.send_group(group, &reply("仅群主或管理员可绑定。")).await?;
            return Ok(());
        }

        let role_s = format!("{role:?}").to_ascii_lowercase();
        self.db.put_binding(group.as_str(), member.as_str(), &c2c, &role_s).await?;
        self.db.touch_group(group.as_str(), "bind", Some(true)).await?;
        let n = self.db.bindings_of(&c2c).await?.iter().position(|b| b.group_openid == group.as_str()).map(|i| i + 1).unwrap_or(1);
        self.qq.send_group(group, &reply("绑定成功，回到私聊继续。")).await?;
        let user = qqbot::C2cOpenId::new(&c2c);
        let _ = self
            .qq
            .send_c2c(&user, &Message::text(format!("已绑定本群，序号 {n}。\n下一步发课表：\n{{\"cmd\":\"set_timetable\",\"group\":{n},\"url\":\"https://.../table.json\"}}")))
            .await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_shape() {
        let c = new_code();
        assert_eq!(c.len(), 14);
        assert_eq!(hash_code(&c), hash_code(&c.to_lowercase().replace('-', " ")));
    }

    #[test]
    fn ping() {
        assert!(is_group_ping(" /ping"));
        assert!(is_group_ping("<@!1> PING"));
        assert!(is_group_ping("在吗"));
        assert!(!is_group_ping("/bind K7DPXM4QN2T8"));
    }

    #[test]
    fn parse() {
        assert_eq!(parse_group_bind("  /bind K7DP-XM4Q-N2T8 ").as_deref(), Some("K7DPXM4QN2T8"));
        assert_eq!(parse_group_bind("<@!12345> /bind k7dp xm4q n2t8").as_deref(), Some("K7DPXM4QN2T8"));
        assert_eq!(parse_group_bind("绑定 K7DP-XM4Q-N2T8").as_deref(), Some("K7DPXM4QN2T8"));
        assert_eq!(parse_group_bind("bind K7DP-XM4Q-N2T8").as_deref(), Some("K7DPXM4QN2T8"));
        assert_eq!(parse_group_bind("/bind"), None);
        assert_eq!(parse_group_bind("今天"), None);
    }
}
