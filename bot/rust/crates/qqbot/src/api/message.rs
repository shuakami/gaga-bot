//! 发消息请求体。群与单聊字段一致，区别只在路径。

use serde::{Deserialize, Serialize};

/// `msg_type`：0 文本，2 Markdown，7 富媒体。
pub const MSG_TEXT: u8 = 0;
pub const MSG_MARKDOWN: u8 = 2;
pub const MSG_MEDIA: u8 = 7;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Message {
    pub msg_type: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub markdown: Option<Markdown>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyboard: Option<Keyboard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media: Option<MediaRef>,
    /// 被动回复：事件里的消息 id。不填即主动消息（受频控 + 需主动权限）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub msg_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    /// 同一 `msg_id` 多次回复要递增，否则被去重（40054005）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub msg_seq: Option<u32>,
}

impl Message {
    pub fn text(s: impl Into<String>) -> Self {
        Message { msg_type: MSG_TEXT, content: Some(s.into()), ..Default::default() }
    }

    pub fn markdown(md: impl Into<String>) -> Self {
        Message { msg_type: MSG_MARKDOWN, markdown: Some(Markdown { content: md.into() }), ..Default::default() }
    }

    /// `file_info` 来自 [`super::MediaApi`] 上传结果。
    pub fn media(file_info: impl Into<String>) -> Self {
        Message { msg_type: MSG_MEDIA, media: Some(MediaRef { file_info: file_info.into() }), ..Default::default() }
    }

    /// 图 + 文：富媒体消息可附带 `content`。
    pub fn media_with_text(file_info: impl Into<String>, text: impl Into<String>) -> Self {
        let mut m = Self::media(file_info);
        m.content = Some(text.into());
        m
    }

    /// 设为被动回复。`seq` 从 1 开始，同一条消息每回一次加一。
    pub fn reply_to(mut self, msg_id: impl Into<String>, seq: u32) -> Self {
        self.msg_id = Some(msg_id.into());
        self.msg_seq = Some(seq);
        self
    }

    pub fn with_keyboard(mut self, kb: Keyboard) -> Self {
        self.keyboard = Some(kb);
        self
    }

    pub fn is_proactive(&self) -> bool {
        self.msg_id.is_none() && self.event_id.is_none()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Markdown {
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaRef {
    pub file_info: String,
}

/// 内嵌键盘。`id` 为平台模板；`content` 为自定义按钮。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Keyboard {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<KeyboardContent>,
}

impl Keyboard {
    /// 一行一个指令按钮，点击后把 `data` 填入输入框（需 @Bot）。
    pub fn commands<I, S>(labels: I) -> Self
    where
        I: IntoIterator<Item = (S, S)>,
        S: Into<String>,
    {
        let rows = labels
            .into_iter()
            .enumerate()
            .map(|(i, (label, data))| KeyboardRow {
                buttons: vec![Button {
                    id: Some(format!("b{i}")),
                    render_data: RenderData { label: label.into(), visited_label: None, style: 1 },
                    action: Action { kind: 2, permission: Permission { kind: 2 }, data: Some(data.into()), enter: Some(false) },
                }],
            })
            .collect();
        Keyboard { id: None, content: Some(KeyboardContent { rows }) }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyboardContent {
    pub rows: Vec<KeyboardRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyboardRow {
    pub buttons: Vec<Button>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Button {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub render_data: RenderData,
    pub action: Action,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderData {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visited_label: Option<String>,
    /// 0 灰线框，1 蓝线框
    pub style: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Action {
    /// 0 跳转，1 回调，2 指令（填入输入框）
    #[serde(rename = "type")]
    pub kind: u8,
    pub permission: Permission,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enter: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Permission {
    /// 0 指定用户，1 管理员，2 所有人
    #[serde(rename = "type")]
    pub kind: u8,
}

/// 发送成功响应。
#[derive(Debug, Clone, Deserialize)]
pub struct SendResult {
    pub id: String,
    #[serde(default)]
    pub timestamp: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_serializes_minimal() {
        let m = Message::text("hi").reply_to("M1", 2);
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v, serde_json::json!({ "msg_type": 0, "content": "hi", "msg_id": "M1", "msg_seq": 2 }));
        assert!(!m.is_proactive());
        assert!(Message::media("F").is_proactive());
    }

    #[test]
    fn keyboard_shape() {
        let kb = Keyboard::commands([("今天", "/today")]);
        let v = serde_json::to_value(&kb).unwrap();
        assert_eq!(v["content"]["rows"][0]["buttons"][0]["action"]["type"], 2);
        assert_eq!(v["content"]["rows"][0]["buttons"][0]["render_data"]["label"], "今天");
    }
}
