//! 强类型 ID。QQ 的 OpenID 按机器人（AppId）隔离，不同 Bot 的 OpenID 不可互换；
//! 群成员的 `member_openid` 与同一个人私聊时的 `user_openid` 也不同，必须分开建模。

use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(s: impl Into<String>) -> Self {
                Self(s.into())
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
            pub fn into_inner(self) -> String {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }

        impl From<String> for $name {
            fn from(s: String) -> Self {
                Self(s)
            }
        }

        impl From<&str> for $name {
            fn from(s: &str) -> Self {
                Self(s.to_owned())
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
    };
}

id_type!(
    /// 机器人 AppID（开放平台上的机器人 ID）。
    AppId
);
id_type!(
    /// 群的 OpenID，主动发群消息 `POST /v2/groups/{group_openid}/messages` 用它。
    GroupOpenId
);
id_type!(
    /// 群成员在该群里的 OpenID（群消息事件 `author.member_openid`）。
    MemberOpenId
);
id_type!(
    /// 用户私聊（C2C）场景的 OpenID（`author.user_openid`）。
    C2cOpenId
);
id_type!(
    /// 跨场景统一 OpenID。真实事件里经常为空字符串，只能作可选优化，不能当认证依据。
    UnionOpenId
);

impl UnionOpenId {
    /// 空字符串视为缺失。
    pub fn non_empty(self) -> Option<Self> {
        if self.0.is_empty() {
            None
        } else {
            Some(self)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_transparent() {
        let g: GroupOpenId = serde_json::from_str("\"ABC\"").unwrap();
        assert_eq!(g.as_str(), "ABC");
        assert_eq!(serde_json::to_string(&g).unwrap(), "\"ABC\"");
    }

    #[test]
    fn union_empty_is_none() {
        assert!(UnionOpenId::new("").non_empty().is_none());
        assert!(UnionOpenId::new("x").non_empty().is_some());
    }
}
