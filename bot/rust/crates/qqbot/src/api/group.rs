//! 群接口 `/v2/groups/{group_openid}/...`。

use super::media::{FileType, MediaScope, UploadResult};
use super::message::{Message, SendResult};
use crate::event::MemberRole;
use crate::id::{GroupOpenId, MemberOpenId, UnionOpenId};
use crate::{Client, Result};
use serde::Deserialize;

/// 群成员信息（`GET .../members/{member_openid}`，白名单接口，无权限时 11253）。
#[derive(Debug, Clone, Deserialize)]
pub struct GroupMember {
    pub member_openid: MemberOpenId,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub member_role: MemberRole,
    #[serde(default)]
    pub bot: bool,
    #[serde(default)]
    pub joined_at: String,
    #[serde(default)]
    pub union_openid: Option<UnionOpenId>,
}

/// 机器人在群内状态（`GET .../bot_state`，白名单接口）。
#[derive(Debug, Clone, Deserialize)]
pub struct BotState {
    #[serde(default)]
    pub member_openid: String,
    #[serde(default)]
    pub joined_at: String,
    #[serde(default)]
    pub allow_proactive_msg: bool,
    #[serde(default)]
    pub recv_msg_setting: String,
    #[serde(default)]
    pub member_role: MemberRole,
}

impl Client {
    /// 发群消息。主动消息需要 `msg.is_proactive()` 且机器人有主动推送权限；调用方自己先过 [`crate::ratelimit`]。
    pub async fn send_group(&self, group: &GroupOpenId, msg: &Message) -> Result<SendResult> {
        self.post(&format!("/v2/groups/{}/messages", group.as_str()), msg).await
    }

    /// 群内发图：上传 + 发送两步。`text` 可为空。
    pub async fn send_group_image(&self, group: &GroupOpenId, png: &[u8], text: &str, reply: Option<(&str, u32)>) -> Result<SendResult> {
        let up = self.upload_group(group, FileType::Image, "image.png", png).await?;
        let mut msg = if text.is_empty() { Message::media(up.file_info) } else { Message::media_with_text(up.file_info, text) };
        if let Some((id, seq)) = reply {
            msg = msg.reply_to(id, seq);
        }
        self.send_group(group, &msg).await
    }

    pub async fn upload_group(&self, group: &GroupOpenId, kind: FileType, name: &str, data: &[u8]) -> Result<UploadResult> {
        self.upload_bytes(MediaScope::group(group.as_str()), kind, name, data).await
    }

    pub async fn upload_group_url(&self, group: &GroupOpenId, kind: FileType, url: &str) -> Result<UploadResult> {
        self.upload_url(MediaScope::group(group.as_str()), kind, url).await
    }

    pub async fn recall_group(&self, group: &GroupOpenId, message_id: &str) -> Result<()> {
        self.delete(&format!("/v2/groups/{}/messages/{}", group.as_str(), message_id)).await
    }

    pub async fn group_member(&self, group: &GroupOpenId, member: &MemberOpenId) -> Result<GroupMember> {
        self.get(&format!("/v2/groups/{}/members/{}", group.as_str(), member.as_str())).await
    }

    pub async fn group_bot_state(&self, group: &GroupOpenId) -> Result<BotState> {
        self.get(&format!("/v2/groups/{}/bot_state", group.as_str())).await
    }
}

/// 标记 trait，方便 `use qqbot::api::GroupApi` 时在文档里找到这些方法。
pub trait GroupApi {}
impl GroupApi for Client {}
