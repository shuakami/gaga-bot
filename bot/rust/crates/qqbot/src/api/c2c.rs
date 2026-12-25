//! 单聊接口 `/v2/users/{user_openid}/...`。

use super::media::{FileType, MediaScope, UploadResult};
use super::message::{Message, SendResult};
use crate::id::C2cOpenId;
use crate::{Client, Result};

impl Client {
    /// 发单聊消息。被动回复有效期 60 分钟、最多 4 次；主动需好友关系 + 频控。
    pub async fn send_c2c(&self, user: &C2cOpenId, msg: &Message) -> Result<SendResult> {
        self.post(&format!("/v2/users/{}/messages", user.as_str()), msg).await
    }

    pub async fn send_c2c_image(&self, user: &C2cOpenId, png: &[u8], text: &str, reply: Option<(&str, u32)>) -> Result<SendResult> {
        let up = self.upload_c2c(user, FileType::Image, "image.png", png).await?;
        let mut msg = if text.is_empty() { Message::media(up.file_info) } else { Message::media_with_text(up.file_info, text) };
        if let Some((id, seq)) = reply {
            msg = msg.reply_to(id, seq);
        }
        self.send_c2c(user, &msg).await
    }

    pub async fn upload_c2c(&self, user: &C2cOpenId, kind: FileType, name: &str, data: &[u8]) -> Result<UploadResult> {
        self.upload_bytes(MediaScope::user(user.as_str()), kind, name, data).await
    }

    pub async fn upload_c2c_url(&self, user: &C2cOpenId, kind: FileType, url: &str) -> Result<UploadResult> {
        self.upload_url(MediaScope::user(user.as_str()), kind, url).await
    }

    pub async fn recall_c2c(&self, user: &C2cOpenId, message_id: &str) -> Result<()> {
        self.delete(&format!("/v2/users/{}/messages/{}", user.as_str(), message_id)).await
    }
}

pub trait C2cApi {}
impl C2cApi for Client {}
