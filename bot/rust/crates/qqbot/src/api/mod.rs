//! 群 / 单聊 OpenAPI 封装。所有函数都是 `Client` 的扩展方法。
//!
//! - [`message`]：消息体（文本 / Markdown / 富媒体 / 键盘），群与单聊共用
//! - [`media`]：富媒体上传（分片 / URL / base64），返回 `file_info`
//! - [`group`]：`/v2/groups/{group_openid}/...`
//! - [`c2c`]：`/v2/users/{user_openid}/...`
//! - [`panel`]：自定义菜单 + 指令面板

pub mod c2c;
pub mod group;
pub mod media;
pub mod message;
pub mod panel;

pub use c2c::C2cApi;
pub use group::GroupApi;
pub use media::{FileType, UploadResult};
pub use message::{Keyboard, Markdown, Message, SendResult};
pub use panel::{Menu, MenuItem, Panel, PanelApi, PanelItem, PanelRecord, PanelScope, TargetType};
