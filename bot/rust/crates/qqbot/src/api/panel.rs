//! 自定义菜单（单聊窗口底部，全局生效）与指令面板。
//! 文档：<https://bot.q.qq.com/wiki/develop/api-v2/server-inter/menu-panel/>

use crate::{Client, Result};
use serde::{Deserialize, Serialize};

/// 单聊底部菜单。最多 10 项。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Menu {
    #[serde(default)]
    pub items: Vec<MenuItem>,
}

/// `type`：`send_message` 把文字填入输入框；`link` 跳 https；`menu` 折叠子菜单（最多 5 项，不再嵌套）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuItem {
    /// 最多 10 字符（一个汉字算 2）
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sub_menu_items: Vec<MenuItem>,
}

impl MenuItem {
    pub fn send(name: impl Into<String>, text: impl Into<String>) -> Self {
        MenuItem { name: name.into(), kind: "send_message".into(), send_message: Some(text.into()), ..Default::default() }
    }
    pub fn link(name: impl Into<String>, url: impl Into<String>) -> Self {
        MenuItem { name: name.into(), kind: "link".into(), link: Some(url.into()), ..Default::default() }
    }
    pub fn folder(name: impl Into<String>, items: Vec<MenuItem>) -> Self {
        MenuItem { name: name.into(), kind: "menu".into(), sub_menu_items: items, ..Default::default() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelScope {
    C2c,
    Group,
    Channel,
    Dm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetType {
    All,
    Specific,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Panel {
    #[serde(default)]
    pub items: Vec<PanelItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelItem {
    /// 最多 14 字符；`command` 类型点击后填入输入框
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    /// `command` / `link`
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_admin: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl PanelItem {
    pub fn command(name: impl Into<String>, desc: impl Into<String>) -> Self {
        PanelItem { name: name.into(), desc: Some(desc.into()), kind: "command".into(), ..Default::default() }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PanelRecord {
    pub panel_id: String,
    pub scope: PanelScope,
    #[serde(default)]
    pub target_type: Option<TargetType>,
    #[serde(default)]
    pub panel: Panel,
    #[serde(default)]
    pub version: u64,
}

#[derive(Deserialize)]
struct MenuResp {
    #[serde(default)]
    menu: Menu,
    #[serde(default)]
    version: u64,
}

#[derive(Serialize)]
struct MenuReq<'a> {
    menu: &'a Menu,
}

#[derive(Deserialize)]
struct VersionResp {
    #[serde(default)]
    version: u64,
}

#[derive(Serialize)]
struct CreatePanelReq<'a> {
    scope: PanelScope,
    target_type: TargetType,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    user_openids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    group_openids: Vec<String>,
    panel: &'a Panel,
}

#[derive(Deserialize)]
struct CreatePanelResp {
    panel_id: String,
}

#[derive(Deserialize)]
struct ListPanelsResp {
    #[serde(default)]
    records: Vec<PanelRecord>,
    #[serde(default)]
    next_cursor: String,
    #[serde(default)]
    is_end: bool,
}

#[derive(Serialize)]
struct PutPanelReq<'a> {
    panel: &'a Panel,
}

impl Client {
    /// `GET /v2/menu` → (菜单, 版本)。
    pub async fn get_menu(&self) -> Result<(Menu, u64)> {
        let r: MenuResp = self.get("/v2/menu").await?;
        Ok((r.menu, r.version))
    }

    /// `PUT /v2/menu`，整体覆盖，5 QPM。返回新版本号。
    pub async fn set_menu(&self, menu: &Menu) -> Result<u64> {
        let r: VersionResp = self.put("/v2/menu", &MenuReq { menu }).await?;
        Ok(r.version)
    }

    /// `POST /v2/panels`，返回 panel_id。一个机器人最多 20 个面板。
    pub async fn create_panel(
        &self,
        scope: PanelScope,
        target: TargetType,
        group_openids: Vec<String>,
        user_openids: Vec<String>,
        panel: &Panel,
    ) -> Result<String> {
        let r: CreatePanelResp =
            self.post("/v2/panels", &CreatePanelReq { scope, target_type: target, user_openids, group_openids, panel }).await?;
        Ok(r.panel_id)
    }

    /// `GET /v2/panels?scope=`，翻完所有页。
    pub async fn list_panels(&self, scope: PanelScope) -> Result<Vec<PanelRecord>> {
        let scope_s = serde_json::to_value(scope)?.as_str().unwrap_or("c2c").to_owned();
        let mut out = Vec::new();
        let mut cursor = String::new();
        loop {
            let path = if cursor.is_empty() {
                format!("/v2/panels?scope={scope_s}&limit=50")
            } else {
                format!("/v2/panels?scope={scope_s}&limit=50&cursor={cursor}")
            };
            let r: ListPanelsResp = self.get(&path).await?;
            out.extend(r.records);
            if r.is_end || r.next_cursor.is_empty() {
                return Ok(out);
            }
            cursor = r.next_cursor;
        }
    }

    pub async fn update_panel(&self, panel_id: &str, panel: &Panel) -> Result<u64> {
        let r: VersionResp = self.put(&format!("/v2/panels/{panel_id}"), &PutPanelReq { panel }).await?;
        Ok(r.version)
    }

    pub async fn delete_panel(&self, panel_id: &str) -> Result<()> {
        self.delete(&format!("/v2/panels/{panel_id}")).await
    }
}

pub trait PanelApi {}
impl PanelApi for Client {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_json_matches_doc() {
        let m = Menu {
            items: vec![
                MenuItem::send("帮助", "/help"),
                MenuItem::link("官网", "https://example.com"),
                MenuItem::folder("更多", vec![MenuItem::send("设置", "/settings")]),
            ],
        };
        let v = serde_json::to_value(MenuReq { menu: &m }).unwrap();
        assert_eq!(v["menu"]["items"][0], serde_json::json!({ "type": "send_message", "name": "帮助", "send_message": "/help" }));
        assert_eq!(v["menu"]["items"][2]["sub_menu_items"][0]["name"], "设置");
        assert!(v["menu"]["items"][0].get("sub_menu_items").is_none());
        let back: Menu = serde_json::from_value(v["menu"].clone()).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn scope_lowercase() {
        assert_eq!(serde_json::to_string(&PanelScope::C2c).unwrap(), "\"c2c\"");
        assert_eq!(serde_json::to_string(&TargetType::Specific).unwrap(), "\"specific\"");
    }
}
