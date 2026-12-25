//! 主动消息限频（官方口径，2026-09）：单群 20 条/分钟、每群 1000 条/天；
//! 机器人总量 已认证 60 条/分钟、未认证 30 条/分钟。这里做客户端侧令牌桶，避免撞 40034100。

use crate::GroupOpenId;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const PER_GROUP_QPM: u32 = 20;
pub const GLOBAL_QPM_VERIFIED: u32 = 60;
pub const GLOBAL_QPM_UNVERIFIED: u32 = 30;

#[derive(Debug, Clone)]
struct Bucket {
    capacity: f64,
    tokens: f64,
    refill_per_sec: f64,
    updated: Instant,
}

impl Bucket {
    fn new(per_minute: u32) -> Self {
        Self { capacity: per_minute as f64, tokens: per_minute as f64, refill_per_sec: per_minute as f64 / 60.0, updated: Instant::now() }
    }

    fn refill(&mut self, now: Instant) {
        let dt = now.duration_since(self.updated).as_secs_f64();
        self.tokens = (self.tokens + dt * self.refill_per_sec).min(self.capacity);
        self.updated = now;
    }

    /// 还要等多久才有一个令牌。
    fn wait_for_one(&mut self, now: Instant) -> Duration {
        self.refill(now);
        if self.tokens >= 1.0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64((1.0 - self.tokens) / self.refill_per_sec)
        }
    }

    fn take(&mut self) {
        self.tokens -= 1.0;
    }
}

pub struct RateLimiter {
    inner: Mutex<Inner>,
}

struct Inner {
    global: Bucket,
    groups: HashMap<GroupOpenId, Bucket>,
}

impl RateLimiter {
    pub fn new(verified: bool) -> Self {
        Self::with_limits(if verified { GLOBAL_QPM_VERIFIED } else { GLOBAL_QPM_UNVERIFIED })
    }

    pub fn with_limits(global_qpm: u32) -> Self {
        Self { inner: Mutex::new(Inner { global: Bucket::new(global_qpm), groups: HashMap::new() }) }
    }

    /// 等到可以给该群发一条主动消息（同时扣全局和该群的令牌）。
    pub async fn acquire_group(&self, group: &GroupOpenId) {
        loop {
            let wait = {
                let mut g = self.inner.lock().unwrap();
                let now = Instant::now();
                let gw = g.global.wait_for_one(now);
                let b = g.groups.entry(group.clone()).or_insert_with(|| Bucket::new(PER_GROUP_QPM));
                let bw = b.wait_for_one(now);
                let wait = gw.max(bw);
                if wait.is_zero() {
                    b.take();
                    g.global.take();
                }
                wait
            };
            if wait.is_zero() {
                return;
            }
            tokio::time::sleep(wait).await;
        }
    }

    /// 只扣全局（私聊等）。
    pub async fn acquire_global(&self) {
        loop {
            let wait = {
                let mut g = self.inner.lock().unwrap();
                let w = g.global.wait_for_one(Instant::now());
                if w.is_zero() {
                    g.global.take();
                }
                w
            };
            if wait.is_zero() {
                return;
            }
            tokio::time::sleep(wait).await;
        }
    }

    /// 定期清掉长时间没用的群桶。
    pub fn gc(&self) {
        let mut g = self.inner.lock().unwrap();
        let now = Instant::now();
        g.groups.retain(|_, b| now.duration_since(b.updated) < Duration::from_secs(600));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_drains_and_refills() {
        let mut b = Bucket::new(60);
        let t0 = Instant::now();
        for _ in 0..60 {
            assert!(b.wait_for_one(t0).is_zero());
            b.take();
        }
        let w = b.wait_for_one(t0);
        assert!(w > Duration::from_millis(900) && w <= Duration::from_secs(1));
        assert!(b.wait_for_one(t0 + Duration::from_secs(1)).is_zero());
    }

    #[tokio::test(start_paused = true)]
    async fn group_limit_is_twenty() {
        let rl = RateLimiter::with_limits(1000);
        let g = GroupOpenId::new("g");
        let start = tokio::time::Instant::now();
        for _ in 0..20 {
            rl.acquire_group(&g).await;
        }
        assert_eq!(start.elapsed(), Duration::ZERO);
    }
}
