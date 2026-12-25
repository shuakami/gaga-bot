//! SQLite 持久化。所有时间戳为 Unix 秒（UTC）；日期字段为本地 `YYYY-MM-DD`。

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::path::Path;
use std::str::FromStr;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS qq_groups (
  group_openid   TEXT PRIMARY KEY,
  first_seen     INTEGER NOT NULL,
  last_seen      INTEGER NOT NULL,
  discovered_via TEXT NOT NULL,
  bot_in_group   INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE IF NOT EXISTS group_admin_binding (
  group_openid  TEXT NOT NULL,
  member_openid TEXT NOT NULL,
  c2c_openid    TEXT NOT NULL,
  role_at_bind  TEXT NOT NULL,
  bound_at      INTEGER NOT NULL,
  PRIMARY KEY (group_openid, member_openid)
);
CREATE INDEX IF NOT EXISTS idx_binding_c2c ON group_admin_binding(c2c_openid);
CREATE TABLE IF NOT EXISTS bind_challenge (
  code_hash  TEXT PRIMARY KEY,
  c2c_openid TEXT NOT NULL,
  expires_at INTEGER NOT NULL,
  used       INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS timetables (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  name       TEXT NOT NULL,
  json       TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS group_timetable (
  group_openid TEXT PRIMARY KEY,
  timetable_id INTEGER NOT NULL REFERENCES timetables(id)
);
CREATE TABLE IF NOT EXISTS timetable_history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  group_openid TEXT NOT NULL,
  timetable_id INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS group_settings (
  group_openid TEXT PRIMARY KEY,
  morning      TEXT NOT NULL DEFAULT '07:00',
  evening      TEXT NOT NULL DEFAULT '21:30',
  weekly       TEXT NOT NULL DEFAULT 'SUN 20:00',
  enabled      INTEGER NOT NULL DEFAULT 1,
  lead         INTEGER NOT NULL DEFAULT 15,
  lead_first   INTEGER NOT NULL DEFAULT 30
);
CREATE TABLE IF NOT EXISTS sent_log (
  group_openid TEXT NOT NULL,
  date         TEXT NOT NULL,
  kind         TEXT NOT NULL,
  status       TEXT NOT NULL,
  sent_at      INTEGER NOT NULL,
  msg_id       TEXT,
  error        TEXT,
  PRIMARY KEY (group_openid, date, kind)
);
CREATE TABLE IF NOT EXISTS gateway_state (
  id         INTEGER PRIMARY KEY CHECK (id = 1),
  session_id TEXT,
  last_seq   INTEGER
);
CREATE TABLE IF NOT EXISTS pending (
  id         TEXT PRIMARY KEY,
  c2c_openid TEXT NOT NULL,
  group_openid TEXT NOT NULL,
  kind       TEXT NOT NULL,
  payload    TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);
"#;

#[derive(Debug, Clone)]
pub struct Db {
    pool: SqlitePool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupSettings {
    pub group_openid: String,
    pub morning: String,
    pub evening: String,
    pub weekly: String,
    pub enabled: bool,
    /// 每节课「下节课」提前几分钟推，0 = 关闭。
    pub lead: u32,
    /// 午休后 / 晚饭后第一节额外提前几分钟再推一张（早上第一节有早报，不多推），0 = 关闭。
    pub lead_first: u32,
}

/// 默认开课前 15 分钟推「下节课」。
pub const DEFAULT_LEAD: u32 = 15;
/// 段首默认提前 30 分钟多推一张（从宿舍出发要时间）。
pub const DEFAULT_LEAD_FIRST: u32 = 30;

impl GroupSettings {
    pub fn defaults(group: &str) -> Self {
        GroupSettings {
            group_openid: group.into(),
            morning: "07:00".into(),
            evening: "21:30".into(),
            weekly: "SUN 20:00".into(),
            enabled: true,
            lead: DEFAULT_LEAD,
            lead_first: DEFAULT_LEAD_FIRST,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Binding {
    pub group_openid: String,
    pub member_openid: String,
    pub role_at_bind: String,
    pub bound_at: i64,
}

#[derive(Debug, Clone)]
pub struct SentRow {
    pub date: String,
    pub kind: String,
    pub status: String,
    pub sent_at: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pending {
    pub id: String,
    pub c2c_openid: String,
    pub group_openid: String,
    pub kind: String,
    pub payload: serde_json::Value,
    pub expires_at: i64,
}

#[derive(Debug, Clone)]
pub struct SeenGroup {
    pub group_openid: String,
    pub first_seen: i64,
    pub via: String,
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// 老库补列（`CREATE TABLE IF NOT EXISTS` 不会改已存在的表）。
async fn migrate(pool: &SqlitePool) -> Result<()> {
    let cols: Vec<String> =
        sqlx::query("PRAGMA table_info(group_settings)").fetch_all(pool).await?.iter().map(|r| r.get::<String, _>("name")).collect();
    if !cols.iter().any(|c| c == "lead") {
        sqlx::query("ALTER TABLE group_settings ADD COLUMN lead INTEGER NOT NULL DEFAULT 15").execute(pool).await.context("add lead")?;
    }
    if !cols.iter().any(|c| c == "lead_first") {
        sqlx::query("ALTER TABLE group_settings ADD COLUMN lead_first INTEGER NOT NULL DEFAULT 30")
            .execute(pool)
            .await
            .context("add lead_first")?;
    }
    Ok(())
}

impl Db {
    pub async fn open(path: &Path) -> Result<Self> {
        let url = format!("sqlite://{}", path.display());
        let opts = SqliteConnectOptions::from_str(&url)?.create_if_missing(true).journal_mode(SqliteJournalMode::Wal).foreign_keys(true);
        let pool = SqlitePoolOptions::new().max_connections(4).connect_with(opts).await.context("open sqlite")?;
        sqlx::raw_sql(SCHEMA).execute(&pool).await.context("migrate")?;
        migrate(&pool).await?;
        Ok(Db { pool })
    }

    #[cfg(test)]
    pub async fn memory() -> Result<Self> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")?;
        let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await?;
        sqlx::raw_sql(SCHEMA).execute(&pool).await?;
        migrate(&pool).await?;
        Ok(Db { pool })
    }

    /* ---------- 群发现 ---------- */

    /// 记下见过的群。`in_group = Some(true)`（机器人被加进群）时把 first_seen 也重置为现在，当作“入群时间”。
    pub async fn touch_group(&self, group: &str, via: &str, in_group: Option<bool>) -> Result<()> {
        let t = now();
        let joined = in_group == Some(true);
        sqlx::query(
            "INSERT INTO qq_groups(group_openid, first_seen, last_seen, discovered_via, bot_in_group)
             VALUES (?, ?, ?, ?, COALESCE(?, 1))
             ON CONFLICT(group_openid) DO UPDATE SET last_seen = excluded.last_seen,
               first_seen = CASE WHEN ? THEN excluded.first_seen ELSE qq_groups.first_seen END,
               discovered_via = CASE WHEN ? THEN excluded.discovered_via ELSE qq_groups.discovered_via END,
               bot_in_group = COALESCE(?, qq_groups.bot_in_group)",
        )
        .bind(group)
        .bind(t)
        .bind(t)
        .bind(via)
        .bind(in_group.map(|b| b as i64))
        .bind(joined)
        .bind(joined)
        .bind(in_group.map(|b| b as i64))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// 机器人还在的、尚无任何绑定的群，按最近活动倒序。
    pub async fn unbound_groups(&self, limit: i64) -> Result<Vec<SeenGroup>> {
        let rows = sqlx::query(
            "SELECT g.group_openid, g.first_seen, g.discovered_via FROM qq_groups g
             WHERE g.bot_in_group = 1
               AND NOT EXISTS (SELECT 1 FROM group_admin_binding b WHERE b.group_openid = g.group_openid)
             ORDER BY g.last_seen DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| SeenGroup { group_openid: r.get(0), first_seen: r.get(1), via: r.get(2) }).collect())
    }

    /* ---------- 绑定 ---------- */

    pub async fn put_challenge(&self, code_hash: &str, c2c: &str, expires_at: i64) -> Result<()> {
        sqlx::query("DELETE FROM bind_challenge WHERE expires_at < ? OR c2c_openid = ?").bind(now()).bind(c2c).execute(&self.pool).await?;
        sqlx::query("INSERT INTO bind_challenge(code_hash, c2c_openid, expires_at, used) VALUES (?, ?, ?, 0)")
            .bind(code_hash)
            .bind(c2c)
            .bind(expires_at)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 消费绑定码：有效且未用 → 标记已用并返回发起者 c2c_openid。
    pub async fn take_challenge(&self, code_hash: &str) -> Result<Option<String>> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query("SELECT c2c_openid FROM bind_challenge WHERE code_hash = ? AND used = 0 AND expires_at >= ?")
            .bind(code_hash)
            .bind(now())
            .fetch_optional(&mut *tx)
            .await?;
        let Some(row) = row else { return Ok(None) };
        sqlx::query("UPDATE bind_challenge SET used = 1 WHERE code_hash = ?").bind(code_hash).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(Some(row.get::<String, _>(0)))
    }

    pub async fn put_binding(&self, group: &str, member: &str, c2c: &str, role: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO group_admin_binding(group_openid, member_openid, c2c_openid, role_at_bind, bound_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(group_openid, member_openid) DO UPDATE SET c2c_openid = excluded.c2c_openid,
               role_at_bind = excluded.role_at_bind, bound_at = excluded.bound_at",
        )
        .bind(group)
        .bind(member)
        .bind(c2c)
        .bind(role)
        .bind(now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// 某个单聊用户绑定的群，按绑定时间排序（序号从 1 起）。
    pub async fn bindings_of(&self, c2c: &str) -> Result<Vec<Binding>> {
        let rows = sqlx::query(
            "SELECT group_openid, member_openid, role_at_bind, bound_at FROM group_admin_binding
             WHERE c2c_openid = ? ORDER BY bound_at, group_openid",
        )
        .bind(c2c)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Binding { group_openid: r.get(0), member_openid: r.get(1), role_at_bind: r.get(2), bound_at: r.get(3) })
            .collect())
    }

    pub async fn binding_c2cs_of_group(&self, group: &str) -> Result<Vec<String>> {
        let rows = sqlx::query("SELECT DISTINCT c2c_openid FROM group_admin_binding WHERE group_openid = ?")
            .bind(group)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().map(|r| r.get(0)).collect())
    }

    /* ---------- 课表 ---------- */

    pub async fn set_timetable(&self, group: &str, name: &str, json: &str) -> Result<i64> {
        let mut tx = self.pool.begin().await?;
        if let Some(row) =
            sqlx::query("SELECT timetable_id FROM group_timetable WHERE group_openid = ?").bind(group).fetch_optional(&mut *tx).await?
        {
            let previous_id: i64 = row.get(0);
            sqlx::query("INSERT INTO timetable_history(group_openid, timetable_id, created_at) VALUES (?, ?, ?)")
                .bind(group)
                .bind(previous_id)
                .bind(now())
                .execute(&mut *tx)
                .await?;
        }
        let id: i64 = sqlx::query("INSERT INTO timetables(name, json, created_at) VALUES (?, ?, ?) RETURNING id")
            .bind(name)
            .bind(json)
            .bind(now())
            .fetch_one(&mut *tx)
            .await?
            .get(0);
        sqlx::query(
            "INSERT INTO group_timetable(group_openid, timetable_id) VALUES (?, ?)
             ON CONFLICT(group_openid) DO UPDATE SET timetable_id = excluded.timetable_id",
        )
        .bind(group)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT OR IGNORE INTO group_settings(group_openid) VALUES (?)").bind(group).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(id)
    }

    pub async fn undo_timetable(&self, group: &str) -> Result<Option<(String, String)>> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT h.id, t.id, t.name, t.json FROM timetable_history h
             JOIN timetables t ON t.id = h.timetable_id
             WHERE h.group_openid = ? ORDER BY h.id DESC LIMIT 1",
        )
        .bind(group)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else { return Ok(None) };
        let history_id: i64 = row.get(0);
        let timetable_id: i64 = row.get(1);
        let name: String = row.get(2);
        let json: String = row.get(3);
        sqlx::query("DELETE FROM timetable_history WHERE id = ?").bind(history_id).execute(&mut *tx).await?;
        sqlx::query("UPDATE group_timetable SET timetable_id = ? WHERE group_openid = ?")
            .bind(timetable_id)
            .bind(group)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some((name, json)))
    }

    /// 群当前课表 `(name, json)`。
    pub async fn timetable_of(&self, group: &str) -> Result<Option<(String, String)>> {
        let row =
            sqlx::query("SELECT t.name, t.json FROM group_timetable g JOIN timetables t ON t.id = g.timetable_id WHERE g.group_openid = ?")
                .bind(group)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map(|r| (r.get(0), r.get(1))))
    }

    /* ---------- 设置 ---------- */

    pub async fn settings_of(&self, group: &str) -> Result<GroupSettings> {
        let row = sqlx::query("SELECT morning, evening, weekly, enabled, lead, lead_first FROM group_settings WHERE group_openid = ?")
            .bind(group)
            .fetch_optional(&self.pool)
            .await?;
        Ok(match row {
            Some(r) => GroupSettings {
                group_openid: group.into(),
                morning: r.get(0),
                evening: r.get(1),
                weekly: r.get(2),
                enabled: r.get::<i64, _>(3) != 0,
                lead: r.get::<i64, _>(4).clamp(0, 120) as u32,
                lead_first: r.get::<i64, _>(5).clamp(0, 120) as u32,
            },
            None => GroupSettings::defaults(group),
        })
    }

    pub async fn put_settings(&self, s: &GroupSettings) -> Result<()> {
        sqlx::query(
            "INSERT INTO group_settings(group_openid, morning, evening, weekly, enabled, lead, lead_first) VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(group_openid) DO UPDATE SET morning = excluded.morning, evening = excluded.evening,
               weekly = excluded.weekly, enabled = excluded.enabled, lead = excluded.lead, lead_first = excluded.lead_first",
        )
        .bind(&s.group_openid)
        .bind(&s.morning)
        .bind(&s.evening)
        .bind(&s.weekly)
        .bind(s.enabled as i64)
        .bind(s.lead as i64)
        .bind(s.lead_first as i64)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// 启用且有课表的群设置列表（调度用）。
    pub async fn scheduled_groups(&self) -> Result<Vec<GroupSettings>> {
        let rows = sqlx::query(
            "SELECT s.group_openid, s.morning, s.evening, s.weekly, s.lead, s.lead_first FROM group_settings s
             JOIN group_timetable g ON g.group_openid = s.group_openid
             LEFT JOIN qq_groups q ON q.group_openid = s.group_openid
             WHERE s.enabled = 1 AND COALESCE(q.bot_in_group, 1) = 1",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| GroupSettings {
                group_openid: r.get(0),
                morning: r.get(1),
                evening: r.get(2),
                weekly: r.get(3),
                enabled: true,
                lead: r.get::<i64, _>(4).clamp(0, 120) as u32,
                lead_first: r.get::<i64, _>(5).clamp(0, 120) as u32,
            })
            .collect())
    }

    /* ---------- 发送记录 ---------- */

    /// 抢占 `(group, date, kind)`：无记录 → 写 `sending` 返回 true；已有 → false。
    pub async fn claim_send(&self, group: &str, date: &str, kind: &str) -> Result<bool> {
        let r = sqlx::query("INSERT OR IGNORE INTO sent_log(group_openid, date, kind, status, sent_at) VALUES (?, ?, ?, 'sending', ?)")
            .bind(group)
            .bind(date)
            .bind(kind)
            .bind(now())
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() == 1)
    }

    pub async fn finish_send(
        &self,
        group: &str,
        date: &str,
        kind: &str,
        status: &str,
        msg_id: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        sqlx::query("UPDATE sent_log SET status = ?, sent_at = ?, msg_id = ?, error = ? WHERE group_openid = ? AND date = ? AND kind = ?")
            .bind(status)
            .bind(now())
            .bind(msg_id)
            .bind(error)
            .bind(group)
            .bind(date)
            .bind(kind)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 启动清理：超过 10 分钟仍是 `sending` 的占位删掉，允许重试一次。
    pub async fn reap_stale_sending(&self) -> Result<u64> {
        let r = sqlx::query("DELETE FROM sent_log WHERE status = 'sending' AND sent_at < ?").bind(now() - 600).execute(&self.pool).await?;
        Ok(r.rows_affected())
    }

    /// 失败的记录删掉让下一 tick 在补发窗口内重试。
    pub async fn clear_failed(&self, group: &str, date: &str, kind: &str) -> Result<()> {
        sqlx::query("DELETE FROM sent_log WHERE group_openid = ? AND date = ? AND kind = ? AND status = 'failed'")
            .bind(group)
            .bind(date)
            .bind(kind)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn recent_sent(&self, group: &str, limit: i64) -> Result<Vec<SentRow>> {
        let rows =
            sqlx::query("SELECT date, kind, status, sent_at, error FROM sent_log WHERE group_openid = ? ORDER BY sent_at DESC LIMIT ?")
                .bind(group)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .map(|r| SentRow { date: r.get(0), kind: r.get(1), status: r.get(2), sent_at: r.get(3), error: r.get(4) })
            .collect())
    }

    /// 某天起（含）的全部推送记录，按 date, kind 排序（status debug 用）。
    pub async fn sent_since(&self, group: &str, from_date: &str) -> Result<Vec<SentRow>> {
        let rows = sqlx::query(
            "SELECT date, kind, status, sent_at, error FROM sent_log WHERE group_openid = ? AND date >= ? ORDER BY date, sent_at",
        )
        .bind(group)
        .bind(from_date)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| SentRow { date: r.get(0), kind: r.get(1), status: r.get(2), sent_at: r.get(3), error: r.get(4) })
            .collect())
    }

    /* ---------- 网关会话 ---------- */

    pub async fn load_gateway_state(&self) -> Result<qqbot::gateway::SessionState> {
        let row = sqlx::query("SELECT session_id, last_seq FROM gateway_state WHERE id = 1").fetch_optional(&self.pool).await?;
        Ok(match row {
            Some(r) => qqbot::gateway::SessionState { session_id: r.get(0), last_seq: r.get::<Option<i64>, _>(1).map(|v| v as u64) },
            None => Default::default(),
        })
    }

    pub async fn save_gateway_state(&self, s: &qqbot::gateway::SessionState) -> Result<()> {
        sqlx::query(
            "INSERT INTO gateway_state(id, session_id, last_seq) VALUES (1, ?, ?)
             ON CONFLICT(id) DO UPDATE SET session_id = excluded.session_id, last_seq = excluded.last_seq",
        )
        .bind(&s.session_id)
        .bind(s.last_seq.map(|v| v as i64))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /* ---------- 待确认 ---------- */

    pub async fn put_pending(&self, p: &Pending) -> Result<()> {
        sqlx::query("DELETE FROM pending WHERE expires_at < ?").bind(now()).execute(&self.pool).await?;
        sqlx::query("INSERT OR REPLACE INTO pending(id, c2c_openid, group_openid, kind, payload, expires_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(&p.id)
            .bind(&p.c2c_openid)
            .bind(&p.group_openid)
            .bind(&p.kind)
            .bind(serde_json::to_string(&p.payload)?)
            .bind(p.expires_at)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 取出并删除；只允许发起者本人取。
    pub async fn take_pending(&self, id: &str, c2c: &str) -> Result<Option<Pending>> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query("SELECT group_openid, kind, payload, expires_at FROM pending WHERE id = ? AND c2c_openid = ?")
            .bind(id)
            .bind(c2c)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(r) = row else { return Ok(None) };
        sqlx::query("DELETE FROM pending WHERE id = ?").bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        let expires_at: i64 = r.get(3);
        if expires_at < now() {
            return Ok(None);
        }
        Ok(Some(Pending {
            id: id.into(),
            c2c_openid: c2c.into(),
            group_openid: r.get(0),
            kind: r.get(1),
            payload: serde_json::from_str(&r.get::<String, _>(2))?,
            expires_at,
        }))
    }

    pub async fn latest_pending(&self, c2c: &str, kind: Option<&str>) -> Result<Option<Pending>> {
        let row = match kind {
            Some(kind) => {
                sqlx::query(
                    "SELECT id, group_openid, kind, payload, expires_at FROM pending
                     WHERE c2c_openid = ? AND kind = ? AND expires_at >= ?
                     ORDER BY expires_at DESC LIMIT 1",
                )
                .bind(c2c)
                .bind(kind)
                .bind(now())
                .fetch_optional(&self.pool)
                .await?
            }
            None => {
                sqlx::query(
                    "SELECT id, group_openid, kind, payload, expires_at FROM pending
                     WHERE c2c_openid = ? AND expires_at >= ?
                     ORDER BY expires_at DESC LIMIT 1",
                )
                .bind(c2c)
                .bind(now())
                .fetch_optional(&self.pool)
                .await?
            }
        };
        row.map(|r| {
            Ok(Pending {
                id: r.get(0),
                c2c_openid: c2c.into(),
                group_openid: r.get(1),
                kind: r.get(2),
                payload: serde_json::from_str(&r.get::<String, _>(3))?,
                expires_at: r.get(4),
            })
        })
        .transpose()
    }

    pub async fn latest_pending_for_group(&self, c2c: &str, kind: &str, group: &str) -> Result<Option<Pending>> {
        let row = sqlx::query(
            "SELECT id, group_openid, kind, payload, expires_at FROM pending
             WHERE c2c_openid = ? AND kind = ? AND group_openid = ? AND expires_at >= ?
             ORDER BY expires_at DESC LIMIT 1",
        )
        .bind(c2c)
        .bind(kind)
        .bind(group)
        .bind(now())
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(Pending {
                id: r.get(0),
                c2c_openid: c2c.into(),
                group_openid: r.get(1),
                kind: r.get(2),
                payload: serde_json::from_str(&r.get::<String, _>(3))?,
                expires_at: r.get(4),
            })
        })
        .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bind_flow_and_timetable() {
        let db = Db::memory().await.unwrap();
        db.put_challenge("h1", "C1", now() + 100).await.unwrap();
        assert_eq!(db.take_challenge("h1").await.unwrap(), Some("C1".into()));
        assert_eq!(db.take_challenge("h1").await.unwrap(), None);

        db.put_binding("G1", "M1", "C1", "owner").await.unwrap();
        let b = db.bindings_of("C1").await.unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].group_openid, "G1");

        assert!(db.timetable_of("G1").await.unwrap().is_none());
        db.set_timetable("G1", "表", "{}").await.unwrap();
        assert_eq!(db.timetable_of("G1").await.unwrap().unwrap().0, "表");
        assert_eq!(db.settings_of("G1").await.unwrap().morning, "07:00");
        assert_eq!(db.scheduled_groups().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn timetable_history_undoes_to_first_and_exhausts() {
        let db = Db::memory().await.unwrap();
        db.set_timetable("G", "one", r#"{"version":1}"#).await.unwrap();
        db.set_timetable("G", "two", r#"{"version":2}"#).await.unwrap();
        db.set_timetable("G", "three", r#"{"version":3}"#).await.unwrap();

        assert_eq!(db.undo_timetable("G").await.unwrap(), Some(("two".into(), r#"{"version":2}"#.into())));
        assert_eq!(db.timetable_of("G").await.unwrap().unwrap().0, "two");
        assert_eq!(db.undo_timetable("G").await.unwrap(), Some(("one".into(), r#"{"version":1}"#.into())));
        assert_eq!(db.timetable_of("G").await.unwrap().unwrap().0, "one");
        assert_eq!(db.undo_timetable("G").await.unwrap(), None);
    }

    #[tokio::test]
    async fn unbound_groups_tracks_join() {
        let db = Db::memory().await.unwrap();
        db.touch_group("G1", "GROUP_AT_MESSAGE_CREATE", None).await.unwrap();
        db.touch_group("G2", "GROUP_ADD_ROBOT", Some(true)).await.unwrap();
        db.touch_group("G3", "GROUP_ADD_ROBOT", Some(true)).await.unwrap();
        db.touch_group("G3", "GROUP_DEL_ROBOT", Some(false)).await.unwrap();
        let g = db.unbound_groups(10).await.unwrap();
        let ids: Vec<&str> = g.iter().map(|x| x.group_openid.as_str()).collect();
        assert!(ids.contains(&"G1") && ids.contains(&"G2") && !ids.contains(&"G3"));
        assert_eq!(g.iter().find(|x| x.group_openid == "G2").unwrap().via, "GROUP_ADD_ROBOT");

        db.put_binding("G2", "c2c:C1", "C1", "c2c").await.unwrap();
        assert!(db.unbound_groups(10).await.unwrap().iter().all(|x| x.group_openid != "G2"));
    }

    #[tokio::test]
    async fn claim_is_exclusive() {
        let db = Db::memory().await.unwrap();
        assert!(db.claim_send("G", "2026-10-15", "day").await.unwrap());
        assert!(!db.claim_send("G", "2026-10-15", "day").await.unwrap());
        db.finish_send("G", "2026-10-15", "day", "failed", None, Some("x")).await.unwrap();
        db.clear_failed("G", "2026-10-15", "day").await.unwrap();
        assert!(db.claim_send("G", "2026-10-15", "day").await.unwrap());
    }

    #[tokio::test]
    async fn gateway_state_roundtrip() {
        let db = Db::memory().await.unwrap();
        let s = qqbot::gateway::SessionState { session_id: Some("s".into()), last_seq: Some(9) };
        db.save_gateway_state(&s).await.unwrap();
        assert_eq!(db.load_gateway_state().await.unwrap(), s);
    }
}
