//! 网关下发（op=0 Dispatch）的事件。只对群 / 单聊相关事件做强类型，其余落到 [`Event::Unknown`]。

use crate::id::{C2cOpenId, GroupOpenId, MemberOpenId, UnionOpenId};
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemberRole {
    Owner,
    Admin,
    Member,
    #[default]
    #[serde(other)]
    Unknown,
}

impl MemberRole {
    pub fn is_admin(self) -> bool {
        matches!(self, MemberRole::Owner | MemberRole::Admin)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupAuthor {
    pub member_openid: MemberOpenId,
    /// 部分事件已带角色；缺失时用 `GET /v2/groups/{g}/members/{m}` 再查，仍拿不到就拒绝。
    #[serde(default)]
    pub member_role: Option<MemberRole>,
    #[serde(default, deserialize_with = "de_union")]
    pub union_openid: Option<UnionOpenId>,
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct C2cAuthor {
    pub user_openid: C2cOpenId,
    #[serde(default, deserialize_with = "de_union")]
    pub union_openid: Option<UnionOpenId>,
}

fn de_union<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<UnionOpenId>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.map(UnionOpenId::new).and_then(UnionOpenId::non_empty))
}

#[derive(Debug, Clone, Deserialize)]
pub struct Attachment {
    #[serde(default)]
    pub content_type: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

/// 群消息（`GROUP_AT_MESSAGE_CREATE` / `GROUP_MESSAGE_CREATE`）。
#[derive(Debug, Clone, Deserialize)]
pub struct GroupMessage {
    pub id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub timestamp: String,
    pub group_openid: GroupOpenId,
    pub author: GroupAuthor,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

impl GroupMessage {
    /// 去掉 @ 机器人后剩下的文本（官方 content 前面常带一个空格）。
    pub fn text(&self) -> &str {
        self.content.trim()
    }
}

/// 单聊消息（`C2C_MESSAGE_CREATE`）。
#[derive(Debug, Clone, Deserialize)]
pub struct C2cMessage {
    pub id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub timestamp: String,
    pub author: C2cAuthor,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

impl C2cMessage {
    pub fn text(&self) -> &str {
        self.content.trim()
    }
}

/// 机器人被加入 / 移出群、群开关消息接收。
#[derive(Debug, Clone, Deserialize)]
pub struct GroupRobotEvent {
    pub group_openid: GroupOpenId,
    #[serde(default)]
    pub op_member_openid: Option<MemberOpenId>,
    #[serde(default)]
    pub timestamp: Value,
}

/// 用户添加 / 删除机器人、开关单聊消息。
#[derive(Debug, Clone, Deserialize)]
pub struct C2cRobotEvent {
    pub openid: C2cOpenId,
    #[serde(default)]
    pub timestamp: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Ready {
    #[serde(default)]
    pub version: u32,
    pub session_id: String,
    #[serde(default)]
    pub user: Option<BotUser>,
    #[serde(default)]
    pub shard: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BotUser {
    pub id: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub bot: bool,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Ready),
    Resumed,

    GroupAtMessageCreate(GroupMessage),
    GroupMessageCreate(GroupMessage),
    GroupAddRobot(GroupRobotEvent),
    GroupDelRobot(GroupRobotEvent),
    GroupMsgReceive(GroupRobotEvent),
    GroupMsgReject(GroupRobotEvent),

    C2cMessageCreate(C2cMessage),
    FriendAdd(C2cRobotEvent),
    FriendDel(C2cRobotEvent),
    C2cMsgReceive(C2cRobotEvent),
    C2cMsgReject(C2cRobotEvent),

    Unknown { t: String, d: Value },
}

impl Event {
    pub fn parse(t: &str, d: Value) -> Result<Event, serde_json::Error> {
        use serde_json::from_value as v;
        Ok(match t {
            "READY" => Event::Ready(v(d)?),
            "RESUMED" => Event::Resumed,
            "GROUP_AT_MESSAGE_CREATE" => Event::GroupAtMessageCreate(v(d)?),
            "GROUP_MESSAGE_CREATE" => Event::GroupMessageCreate(v(d)?),
            "GROUP_ADD_ROBOT" => Event::GroupAddRobot(v(d)?),
            "GROUP_DEL_ROBOT" => Event::GroupDelRobot(v(d)?),
            "GROUP_MSG_RECEIVE" => Event::GroupMsgReceive(v(d)?),
            "GROUP_MSG_REJECT" => Event::GroupMsgReject(v(d)?),
            "C2C_MESSAGE_CREATE" => Event::C2cMessageCreate(v(d)?),
            "FRIEND_ADD" => Event::FriendAdd(v(d)?),
            "FRIEND_DEL" => Event::FriendDel(v(d)?),
            "C2C_MSG_RECEIVE" => Event::C2cMsgReceive(v(d)?),
            "C2C_MSG_REJECT" => Event::C2cMsgReject(v(d)?),
            _ => Event::Unknown { t: t.to_owned(), d },
        })
    }

    /// 任何带 `group_openid` 的事件都可用于群发现（不只 `GROUP_ADD_ROBOT`）。
    pub fn group_openid(&self) -> Option<&GroupOpenId> {
        match self {
            Event::GroupAtMessageCreate(m) | Event::GroupMessageCreate(m) => Some(&m.group_openid),
            Event::GroupAddRobot(e) | Event::GroupDelRobot(e) | Event::GroupMsgReceive(e) | Event::GroupMsgReject(e) => {
                Some(&e.group_openid)
            }
            Event::Unknown { d, .. } => d.get("group_openid").and_then(Value::as_str).map(|_| None).unwrap_or(None),
            _ => None,
        }
    }

    /// 未知事件里的 `group_openid`（如 `GROUP_JOIN_REQUEST` 等）。
    pub fn unknown_group_openid(&self) -> Option<GroupOpenId> {
        match self {
            Event::Unknown { d, .. } => d.get("group_openid").and_then(Value::as_str).map(GroupOpenId::new),
            _ => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Event::Ready(_) => "READY",
            Event::Resumed => "RESUMED",
            Event::GroupAtMessageCreate(_) => "GROUP_AT_MESSAGE_CREATE",
            Event::GroupMessageCreate(_) => "GROUP_MESSAGE_CREATE",
            Event::GroupAddRobot(_) => "GROUP_ADD_ROBOT",
            Event::GroupDelRobot(_) => "GROUP_DEL_ROBOT",
            Event::GroupMsgReceive(_) => "GROUP_MSG_RECEIVE",
            Event::GroupMsgReject(_) => "GROUP_MSG_REJECT",
            Event::C2cMessageCreate(_) => "C2C_MESSAGE_CREATE",
            Event::FriendAdd(_) => "FRIEND_ADD",
            Event::FriendDel(_) => "FRIEND_DEL",
            Event::C2cMsgReceive(_) => "C2C_MSG_RECEIVE",
            Event::C2cMsgReject(_) => "C2C_MSG_REJECT",
            Event::Unknown { t, .. } => t,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn group_at_message() {
        let d = json!({
            "id": "ROBOT1.0_xxx",
            "content": " /bind K7DP-XM4Q",
            "timestamp": "2026-09-16T08:00:00+08:00",
            "group_openid": "G1",
            "author": { "member_openid": "M1", "member_role": "owner", "union_openid": "" }
        });
        let e = Event::parse("GROUP_AT_MESSAGE_CREATE", d).unwrap();
        let Event::GroupAtMessageCreate(m) = e else { panic!() };
        assert_eq!(m.text(), "/bind K7DP-XM4Q");
        assert_eq!(m.author.member_role, Some(MemberRole::Owner));
        assert!(m.author.union_openid.is_none());
        assert_eq!(m.group_openid.as_str(), "G1");
    }

    #[test]
    fn unknown_role_and_missing_role() {
        let a: GroupAuthor = serde_json::from_value(json!({"member_openid":"m","member_role":"weird"})).unwrap();
        assert_eq!(a.member_role, Some(MemberRole::Unknown));
        let b: GroupAuthor = serde_json::from_value(json!({"member_openid":"m"})).unwrap();
        assert_eq!(b.member_role, None);
    }

    #[test]
    fn group_add_robot_and_unknown_discovery() {
        let e = Event::parse("GROUP_ADD_ROBOT", json!({"group_openid":"G","op_member_openid":"M","timestamp":1784570534})).unwrap();
        assert_eq!(e.group_openid().unwrap().as_str(), "G");
        let u = Event::parse("GROUP_JOIN_REQUEST", json!({"group_openid":"G2"})).unwrap();
        assert_eq!(u.unknown_group_openid().unwrap().as_str(), "G2");
    }

    #[test]
    fn c2c_message() {
        let e = Event::parse(
            "C2C_MESSAGE_CREATE",
            json!({"id":"1","content":"{\"cmd\":\"status\"}","author":{"user_openid":"U1"},"timestamp":"t"}),
        )
        .unwrap();
        let Event::C2cMessageCreate(m) = e else { panic!() };
        assert_eq!(m.author.user_openid.as_str(), "U1");
    }
}
