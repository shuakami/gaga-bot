//! WebSocket 网关：`GET /gateway` 拿地址 → Hello → Identify / Resume → 心跳 → Dispatch。
//! 断线自动重连（指数退避），能 Resume 就 Resume，Invalid Session 重新 Identify。

use crate::event::Event;
use crate::{Client, Error, Result};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

/// 网关 opcode。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Opcode {
    Dispatch = 0,
    Heartbeat = 1,
    Identify = 2,
    Resume = 6,
    Reconnect = 7,
    InvalidSession = 9,
    Hello = 10,
    HeartbeatAck = 11,
    HttpCallbackAck = 12,
}

impl Opcode {
    pub fn from_u8(n: u8) -> Option<Self> {
        Some(match n {
            0 => Self::Dispatch,
            1 => Self::Heartbeat,
            2 => Self::Identify,
            6 => Self::Resume,
            7 => Self::Reconnect,
            9 => Self::InvalidSession,
            10 => Self::Hello,
            11 => Self::HeartbeatAck,
            12 => Self::HttpCallbackAck,
            _ => return None,
        })
    }
}

/// 事件订阅 intents（位标志）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Intents(pub u32);

impl Intents {
    pub const GUILDS: Intents = Intents(1 << 0);
    pub const GUILD_MEMBERS: Intents = Intents(1 << 1);
    pub const GUILD_MESSAGES: Intents = Intents(1 << 9);
    pub const GUILD_MESSAGE_REACTIONS: Intents = Intents(1 << 10);
    pub const DIRECT_MESSAGE: Intents = Intents(1 << 12);
    /// 群 / 单聊全部事件：`GROUP_AT_MESSAGE_CREATE`、`C2C_MESSAGE_CREATE`、加群退群、开关消息……
    pub const GROUP_AND_C2C_EVENT: Intents = Intents(1 << 25);
    pub const INTERACTION: Intents = Intents(1 << 26);
    pub const MESSAGE_AUDIT: Intents = Intents(1 << 27);
    pub const FORUMS_EVENT: Intents = Intents(1 << 28);
    pub const AUDIO_ACTION: Intents = Intents(1 << 29);
    pub const PUBLIC_GUILD_MESSAGES: Intents = Intents(1 << 30);

    pub const fn empty() -> Self {
        Intents(0)
    }
    pub const fn bits(self) -> u32 {
        self.0
    }
    pub const fn contains(self, other: Intents) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Intents {
    type Output = Intents;
    fn bitor(self, rhs: Self) -> Self {
        Intents(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for Intents {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// 网关帧。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payload {
    pub op: u8,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub d: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<String>,
}

impl Payload {
    pub fn opcode(&self) -> Option<Opcode> {
        Opcode::from_u8(self.op)
    }
}

/// 可持久化的会话状态；重启后带回来可 Resume，少丢事件。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionState {
    pub session_id: Option<String>,
    pub last_seq: Option<u64>,
}

impl SessionState {
    fn can_resume(&self) -> bool {
        self.session_id.is_some() && self.last_seq.is_some()
    }
}

/// 网关往外吐的东西：事件 + 当时的会话状态（调用方按需落库）。
#[derive(Debug, Clone)]
pub struct GatewayEvent {
    pub event: Event,
    pub state: SessionState,
}

#[derive(Deserialize)]
struct GatewayUrl {
    url: String,
}

#[derive(Deserialize)]
struct Hello {
    heartbeat_interval: u64,
}

/// 一次连接结束的原因，决定下一次怎么连。
#[derive(Debug)]
enum Next {
    /// 服务端要求重连 / 网络断开：保留 session，尝试 Resume。
    Resume,
    /// Invalid Session：丢掉 session，重新 Identify。
    Identify,
    /// 调用方关掉了接收端，退出。
    Stop,
}

pub struct Gateway {
    client: Client,
    intents: Intents,
    state: SessionState,
    tx: mpsc::Sender<GatewayEvent>,
}

impl Gateway {
    /// 创建网关并返回事件接收端。`state` 传上次落库的会话可尝试 Resume。
    pub fn new(client: Client, intents: Intents, state: SessionState) -> (Self, mpsc::Receiver<GatewayEvent>) {
        let (tx, rx) = mpsc::channel(256);
        (Self { client, intents, state, tx }, rx)
    }

    /// 一直跑到接收端被丢弃。内部处理心跳、重连、Resume。
    pub async fn run(mut self) {
        let mut backoff = Duration::from_secs(1);
        loop {
            let started = tokio::time::Instant::now();
            let next = match self.session().await {
                Ok(n) => n,
                Err(e) => {
                    tracing::warn!(%e, "gateway session ended with error");
                    if matches!(e, Error::InvalidSession) {
                        Next::Identify
                    } else {
                        Next::Resume
                    }
                }
            };
            match next {
                Next::Stop => return,
                Next::Identify => self.state = SessionState::default(),
                Next::Resume => {}
            }
            /* 连上过一阵子再断，退避从头算 */
            if started.elapsed() > Duration::from_secs(60) {
                backoff = Duration::from_secs(1);
            }
            tracing::info!(?backoff, resume = self.state.can_resume(), "gateway reconnecting");
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(60));
        }
    }

    async fn session(&mut self) -> Result<Next> {
        let GatewayUrl { url } = self.client.get("/gateway").await?;
        tracing::debug!(%url, "gateway url");
        let (ws, _) = tokio_tungstenite::connect_async(&url).await?;
        let (mut sink, mut stream) = ws.split();

        /* Hello */
        let hello = loop {
            let msg = stream.next().await.ok_or_else(|| Error::Gateway("closed before hello".into()))??;
            if let Some(p) = decode(&msg)? {
                if p.opcode() == Some(Opcode::Hello) {
                    break serde_json::from_value::<Hello>(p.d)?;
                }
            }
        };
        let interval = Duration::from_millis(hello.heartbeat_interval.max(1000));

        /* Identify / Resume */
        let token = self.client.tokens().authorization().await?;
        let frame = if self.state.can_resume() {
            Payload {
                op: Opcode::Resume as u8,
                d: json!({ "token": token, "session_id": self.state.session_id, "seq": self.state.last_seq }),
                s: None,
                t: None,
            }
        } else {
            Payload {
                op: Opcode::Identify as u8,
                d: json!({
                    "token": token,
                    "intents": self.intents.bits(),
                    "shard": [0, 1],
                    "properties": { "$os": std::env::consts::OS, "$browser": "qqbot-rs", "$device": "qqbot-rs" },
                }),
                s: None,
                t: None,
            }
        };
        sink.send(Message::Text(serde_json::to_string(&frame)?.into())).await?;

        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await; // 第一次立即触发，跳过
        let mut acked = true;

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    if !acked {
                        tracing::warn!("heartbeat not acked, reconnecting");
                        let _ = sink.close().await;
                        return Ok(Next::Resume);
                    }
                    acked = false;
                    let hb = Payload { op: Opcode::Heartbeat as u8, d: self.state.last_seq.map_or(Value::Null, Value::from), s: None, t: None };
                    sink.send(Message::Text(serde_json::to_string(&hb)?.into())).await?;
                }
                msg = stream.next() => {
                    let msg = match msg {
                        Some(Ok(m)) => m,
                        Some(Err(e)) => return Err(e.into()),
                        None => return Err(Error::GatewayClosed { code: None, reason: "stream ended".into() }),
                    };
                    match msg {
                        Message::Close(frame) => {
                            let (code, reason) = frame.map(|f| (u16::from(f.code), f.reason.to_string())).unwrap_or((0, String::new()));
                            tracing::warn!(code, %reason, "gateway closed by server");
                            /* 4009 = session 过期需重新 identify；4900+ 内部错误可 resume */
                            return if matches!(code, 4006 | 4007 | 4008 | 4009 | 4914 | 4915) {
                                Ok(Next::Identify)
                            } else {
                                Err(Error::GatewayClosed { code: Some(code), reason })
                            };
                        }
                        Message::Ping(d) => { sink.send(Message::Pong(d)).await?; }
                        other => {
                            let Some(p) = decode(&other)? else { continue };
                            match p.opcode() {
                                Some(Opcode::HeartbeatAck) => acked = true,
                                Some(Opcode::Heartbeat) => {
                                    let hb = Payload { op: Opcode::Heartbeat as u8, d: self.state.last_seq.map_or(Value::Null, Value::from), s: None, t: None };
                                    sink.send(Message::Text(serde_json::to_string(&hb)?.into())).await?;
                                }
                                Some(Opcode::Reconnect) => {
                                    tracing::info!("server asked to reconnect");
                                    let _ = sink.close().await;
                                    return Ok(Next::Resume);
                                }
                                Some(Opcode::InvalidSession) => {
                                    tracing::warn!("invalid session");
                                    let _ = sink.close().await;
                                    return Ok(Next::Identify);
                                }
                                Some(Opcode::Dispatch) => {
                                    if let Some(s) = p.s { self.state.last_seq = Some(s); }
                                    let t = p.t.clone().unwrap_or_default();
                                    let event = match Event::parse(&t, p.d) {
                                        Ok(e) => e,
                                        Err(e) => { tracing::warn!(%t, %e, "bad event payload"); continue }
                                    };
                                    if let Event::Ready(r) = &event {
                                        self.state.session_id = Some(r.session_id.clone());
                                        tracing::info!(session = %r.session_id, "gateway ready");
                                    }
                                    if matches!(event, Event::Resumed) { tracing::info!("gateway resumed"); }
                                    if self.tx.send(GatewayEvent { event, state: self.state.clone() }).await.is_err() {
                                        let _ = sink.close().await;
                                        return Ok(Next::Stop);
                                    }
                                }
                                _ => tracing::debug!(op = p.op, "ignored gateway frame"),
                            }
                        }
                    }
                }
            }
        }
    }
}

fn decode(msg: &Message) -> Result<Option<Payload>> {
    Ok(match msg {
        Message::Text(t) => Some(serde_json::from_str(t)?),
        Message::Binary(b) => Some(serde_json::from_slice(b)?),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_roundtrip() {
        let p: Payload = serde_json::from_str(r#"{"op":0,"s":42,"t":"READY","d":{"session_id":"x"}}"#).unwrap();
        assert_eq!(p.opcode(), Some(Opcode::Dispatch));
        assert_eq!(p.s, Some(42));
        let hb = Payload { op: 1, d: Value::Null, s: None, t: None };
        assert_eq!(serde_json::to_string(&hb).unwrap(), r#"{"op":1}"#);
        let hb = Payload { op: 1, d: Value::from(7), s: None, t: None };
        assert_eq!(serde_json::to_string(&hb).unwrap(), r#"{"op":1,"d":7}"#);
    }

    #[test]
    fn intents_bits() {
        let i = Intents::GROUP_AND_C2C_EVENT | Intents::PUBLIC_GUILD_MESSAGES;
        assert!(i.contains(Intents::GROUP_AND_C2C_EVENT));
        assert!(!i.contains(Intents::GUILDS));
        assert_eq!(Intents::GROUP_AND_C2C_EVENT.bits(), 1 << 25);
    }

    #[test]
    fn resume_needs_both() {
        assert!(!SessionState::default().can_resume());
        assert!(!SessionState { session_id: Some("s".into()), last_seq: None }.can_resume());
        assert!(SessionState { session_id: Some("s".into()), last_seq: Some(1) }.can_resume());
    }
}
