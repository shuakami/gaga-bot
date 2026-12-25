use anyhow::{Context, Result};
use secrecy::SecretString;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub app_id: String,
    /// 环境变量名，默认 `GAGA_CLIENT_SECRET`；不在文件里放明文。
    #[serde(default = "default_secret_env")]
    pub client_secret_env: String,
    /// 机器人是否已认证（决定主动消息 60/30 qpm）。
    #[serde(default)]
    pub verified: bool,
    #[serde(default = "default_db")]
    pub database: PathBuf,
    #[serde(default = "default_render")]
    pub render_url: String,
    /// 超级管理员的单聊 openid；可管理所有群，推送失败也通知他们。
    #[serde(default)]
    pub super_admins: Vec<String>,
    #[serde(default = "default_tz")]
    pub timezone: String,
    #[serde(default)]
    pub log_dir: Option<PathBuf>,
    /// 覆盖 API 域名（沙箱用）。
    #[serde(default)]
    pub api_base: Option<String>,
    /// 启动时把单聊底部菜单设成内置指令菜单。
    #[serde(default = "default_true")]
    pub setup_menu: bool,
}

fn default_secret_env() -> String {
    "GAGA_CLIENT_SECRET".into()
}
fn default_db() -> PathBuf {
    "gaga.db".into()
}
fn default_render() -> String {
    "http://127.0.0.1:8787".into()
}
fn default_tz() -> String {
    "Asia/Shanghai".into()
}
fn default_true() -> bool {
    true
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let cfg: Config = toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
        Ok(cfg)
    }

    pub fn client_secret(&self) -> Result<SecretString> {
        let v = std::env::var(&self.client_secret_env)
            .with_context(|| format!("环境变量 {} 未设置（Bot ClientSecret）", self.client_secret_env))?;
        Ok(SecretString::from(v))
    }

    pub fn tz(&self) -> Result<chrono_tz::Tz> {
        self.timezone.parse::<chrono_tz::Tz>().map_err(|e| anyhow::anyhow!("timezone: {e}"))
    }

    pub fn is_super(&self, c2c_openid: &str) -> bool {
        self.super_admins.iter().any(|s| s == c2c_openid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_toml() {
        let c: Config = toml::from_str("app_id = \"123\"\n").unwrap();
        assert_eq!(c.client_secret_env, "GAGA_CLIENT_SECRET");
        assert_eq!(c.render_url, "http://127.0.0.1:8787");
        assert!(c.tz().is_ok());
        assert!(c.setup_menu);
    }
}
