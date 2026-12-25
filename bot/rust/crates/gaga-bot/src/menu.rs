//! 单聊底部自定义菜单：点一下自动填入指令，省得手打。

use crate::app::App;
use qqbot::api::{Menu, MenuItem};
use tracing::{info, warn};

pub fn builtin_menu() -> Menu {
    Menu {
        items: vec![
            MenuItem::send("预览", "/preview"),
            MenuItem::folder(
                "军训",
                vec![
                    MenuItem::send("今天军训", "/军训"),
                    MenuItem::send("明天军训", "/军训 明天"),
                    MenuItem::send("军训作息", "/军训 作息"),
                    MenuItem::send("暂停训练", "/军训 停"),
                    MenuItem::send("恢复训练", "/军训 恢复"),
                ],
            ),
            MenuItem::folder(
                "调课",
                vec![
                    MenuItem::send("停课", "/停课"),
                    MenuItem::send("调课", "/调课"),
                    MenuItem::send("加课", "/加课"),
                    MenuItem::send("补课", "/补课"),
                    MenuItem::send("撤销", "/撤销"),
                ],
            ),
            MenuItem::send("状态", "/status"),
            MenuItem::folder(
                "更多",
                vec![
                    MenuItem::send("查看调整", "/调整"),
                    MenuItem::send("绑定群", "/bind"),
                    MenuItem::send("测试推群", "/test"),
                    MenuItem::send("发通知", "/通知"),
                    MenuItem::send("帮助", "/help"),
                ],
            ),
        ],
    }
}

impl App {
    /// 与线上菜单不同时才 PUT（接口 5 qpm，别每次启动都写）。
    pub async fn ensure_menu(&self) {
        let want = builtin_menu();
        match self.qq.get_menu().await {
            Ok((cur, _)) if serde_json::to_value(&cur).ok() == serde_json::to_value(&want).ok() => {
                info!("menu up to date");
                return;
            }
            Ok(_) => {}
            Err(e) => warn!(error = %e, "get_menu failed, will try set"),
        }
        match self.qq.set_menu(&want).await {
            Ok(v) => info!(version = v, "menu updated"),
            Err(e) => warn!(error = %e, "set_menu failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_limits() {
        let m = builtin_menu();
        assert!(m.items.len() <= 10);
        for i in &m.items {
            assert!(i.sub_menu_items.len() <= 5);
            for s in &i.sub_menu_items {
                assert!(s.sub_menu_items.is_empty());
            }
        }
    }
}
