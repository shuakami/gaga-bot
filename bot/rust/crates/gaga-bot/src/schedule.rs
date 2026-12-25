//! 推送时间点解析与「现在该不该发」判定。纯函数，便于测试。

use crate::render::Mode;
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Weekday};
use chrono_tz::Tz;

/// `HH:MM`
pub fn parse_hm(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

/// `SUN 20:00` / `周日 20:00` / `7 20:00`
pub fn parse_weekly(s: &str) -> Option<(Weekday, NaiveTime)> {
    let mut it = s.split_whitespace();
    let d = it.next()?;
    let t = parse_hm(it.next()?)?;
    let wd = match d.to_ascii_uppercase().as_str() {
        "MON" | "周一" | "1" => Weekday::Mon,
        "TUE" | "周二" | "2" => Weekday::Tue,
        "WED" | "周三" | "3" => Weekday::Wed,
        "THU" | "周四" | "4" => Weekday::Thu,
        "FRI" | "周五" | "5" => Weekday::Fri,
        "SAT" | "周六" | "6" => Weekday::Sat,
        "SUN" | "周日" | "周天" | "7" | "0" => Weekday::Sun,
        _ => return None,
    };
    Some((wd, t))
}

/// 补发窗口。
pub fn grace(mode: Mode) -> Duration {
    match mode {
        Mode::Day => Duration::hours(3),
        Mode::Evening => Duration::hours(2),
        Mode::Week => Duration::hours(6),
        _ => Duration::zero(),
    }
}

/// 一次到点的推送任务：`date` 是 sent_log 的键（触发当天本地日期），`render_date` 是给渲染服务的日期。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub mode: Mode,
    pub date: NaiveDate,
    pub render_date: NaiveDate,
}

/// 给定当前本地时间和群设置，返回处于「到点 ~ 到点 + 补发窗口」内的任务。
pub fn due_now(now: DateTime<Tz>, morning: &str, evening: &str, weekly: &str) -> Vec<Due> {
    let tz = now.timezone();
    let mut out = Vec::new();
    let today = now.date_naive();

    /* 早报 / 晚报：只看今天与昨天（窗口最长 3 小时，跨天时昨天的点仍可能在窗口内） */
    for (mode, hm) in [(Mode::Day, morning), (Mode::Evening, evening)] {
        let Some(t) = parse_hm(hm) else { continue };
        for d in [today - Duration::days(1), today] {
            if let Some(at) = tz.from_local_datetime(&d.and_time(t)).single() {
                if at <= now && now < at + grace(mode) {
                    /* 晚报渲染的是「明天」，由渲染服务按 mode 自行 +1，这里传触发日 */
                    out.push(Due { mode, date: d, render_date: d });
                }
            }
        }
    }

    if let Some((wd, t)) = parse_weekly(weekly) {
        for back in 0..=1 {
            let d = today - Duration::days(back);
            if d.weekday() != wd {
                continue;
            }
            if let Some(at) = tz.from_local_datetime(&d.and_time(t)).single() {
                if at <= now && now < at + grace(Mode::Week) {
                    /* 周报看下周：渲染日期取下一个周一 */
                    let days_to_mon = (7 - d.weekday().num_days_from_monday()) % 7;
                    let render_date = d + Duration::days(if days_to_mon == 0 { 7 } else { days_to_mon as i64 });
                    out.push(Due { mode: Mode::Week, date: d, render_date });
                }
            }
        }
    }
    out
}

/// 「下节课」推送的补发窗口：错过到点后还能追发的分钟数（不能晚到课已开始）。
const NEXT_GRACE_MIN: i64 = 3;

/// 与上一节空档 ≥ 这么多分钟，算新的一段（下午 / 晚上），人大概在宿舍，多推一张 `Lead::first`。
/// 全天第一节不算：早报已经提醒过，只推 `within` 那张。
pub const SEGMENT_GAP_MIN: i64 = 60;

/// 「下节课」提前量（分钟）：`within` 每节课都推；段首的课在 `first` 分钟前额外多推一张（须大于 within）。为 0 的不推。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lead {
    pub first: u32,
    pub within: u32,
}

impl Lead {
    pub fn enabled(self) -> bool {
        self.first > 0 || self.within > 0
    }
}

/// 一次到点的「下节课」推送：`kind` 是 sent_log 的键（`next:HH:MM`，按课的开始时间）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextDue {
    pub kind: String,
    pub start: NaiveTime,
}

/// 今天的课（`(start, end)`，已排序）中，现在处于「开课前 lead 分钟 ~ 往后 NEXT_GRACE_MIN」窗口内的那节。
/// 每节课在 `lead.within` 推一次；午休后 / 晚饭后段首（与上节空档 ≥ SEGMENT_GAP_MIN）在 `lead.first` 再提前推一次（键带 `:early`）。
/// 与上一节无空隙的连堂不单独推（上一张卡的「之后」里已列出）。
pub fn next_due(now: NaiveTime, lead: Lead, classes: &[(NaiveTime, NaiveTime)]) -> Option<NextDue> {
    next_fires(lead, classes).into_iter().find(|f| f.fire <= now && now < f.until).map(|f| NextDue { kind: f.kind, start: f.start })
}

/// 一天里某次「下节课」推送的计划：`fire` 到点，`until` 之前仍算在窗口内。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextFire {
    pub kind: String,
    pub start: NaiveTime,
    pub fire: NaiveTime,
    pub until: NaiveTime,
}

/// 按今天的课列出全部「下节课」推送计划（时间顺序），`next_due` 与 status 的 debug 视图共用。
pub fn next_fires(lead: Lead, classes: &[(NaiveTime, NaiveTime)]) -> Vec<NextFire> {
    let mut out = Vec::new();
    let mut prev_end: Option<NaiveTime> = None;
    for &(start, end) in classes {
        let joined = prev_end.is_some_and(|e| e >= start);
        let head = prev_end.is_some_and(|e| start - e >= Duration::minutes(SEGMENT_GAP_MIN));
        prev_end = Some(end);
        if joined {
            continue;
        }
        let hm = start.format("%H:%M");
        let mut windows = vec![(lead.within, format!("next:{hm}"))];
        if head && lead.first > lead.within {
            windows.push((lead.first, format!("next:{hm}:early")));
        }
        for (minutes, kind) in windows {
            if minutes == 0 {
                continue;
            }
            let fire = start - Duration::minutes(minutes as i64);
            let until = (fire + Duration::minutes(NEXT_GRACE_MIN)).min(start);
            out.push(NextFire { kind, start, fire, until });
        }
    }
    out.sort_by_key(|f| f.fire);
    out
}

/// 下一次任意推送的本地时间（status 用）。
pub fn next_fire(now: DateTime<Tz>, morning: &str, evening: &str, weekly: &str) -> Option<(Mode, DateTime<Tz>)> {
    let tz = now.timezone();
    let mut best: Option<(Mode, DateTime<Tz>)> = None;
    let mut consider = |mode: Mode, at: DateTime<Tz>| {
        if at > now && best.as_ref().is_none_or(|(_, b)| at < *b) {
            best = Some((mode, at));
        }
    };
    for day in 0..8 {
        let d = now.date_naive() + Duration::days(day);
        for (mode, hm) in [(Mode::Day, morning), (Mode::Evening, evening)] {
            if let Some(t) = parse_hm(hm) {
                if let Some(at) = tz.from_local_datetime(&d.and_time(t)).single() {
                    consider(mode, at);
                }
            }
        }
        if let Some((wd, t)) = parse_weekly(weekly) {
            if d.weekday() == wd {
                if let Some(at) = tz.from_local_datetime(&d.and_time(t)).single() {
                    consider(Mode::Week, at);
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Asia::Shanghai;

    fn at(y: i32, m: u32, d: u32, h: u32, mi: u32) -> DateTime<Tz> {
        Shanghai.with_ymd_and_hms(y, m, d, h, mi, 0).unwrap()
    }

    #[test]
    fn parses() {
        assert_eq!(parse_weekly("SUN 20:00").unwrap().0, Weekday::Sun);
        assert_eq!(parse_weekly("周三 08:05").unwrap().1, NaiveTime::from_hms_opt(8, 5, 0).unwrap());
        assert!(parse_weekly("xx 20:00").is_none());
        assert!(parse_hm("25:00").is_none());
    }

    #[test]
    fn morning_window() {
        let none = due_now(at(2026, 10, 15, 6, 59), "07:00", "21:30", "SUN 20:00");
        assert!(none.is_empty());
        let d = due_now(at(2026, 10, 15, 7, 0), "07:00", "21:30", "SUN 20:00");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].mode, Mode::Day);
        assert_eq!(d[0].date, NaiveDate::from_ymd_opt(2026, 10, 15).unwrap());
        let late = due_now(at(2026, 10, 15, 9, 59), "07:00", "21:30", "SUN 20:00");
        assert_eq!(late.len(), 1);
        let over = due_now(at(2026, 10, 15, 10, 0), "07:00", "21:30", "SUN 20:00");
        assert!(over.is_empty());
    }

    #[test]
    fn evening_across_midnight() {
        /* 23:30 晚报，次日 00:30 仍在 2 小时窗口内，键是前一天 */
        let d = due_now(at(2026, 10, 16, 0, 30), "07:00", "23:30", "SUN 20:00");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].mode, Mode::Evening);
        assert_eq!(d[0].date, NaiveDate::from_ymd_opt(2026, 10, 15).unwrap());
    }

    #[test]
    fn weekly_renders_next_monday() {
        /* 2026-10-18 是周日 */
        let d = due_now(at(2026, 10, 18, 20, 5), "07:00", "21:30", "SUN 20:00");
        let w = d.iter().find(|x| x.mode == Mode::Week).unwrap();
        assert_eq!(w.render_date, NaiveDate::from_ymd_opt(2026, 10, 19).unwrap());
    }

    #[test]
    fn next_class_window() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        /* 8:50 党史，10:40 AI，连堂 12:10 英语 */
        let cls = [(t(8, 50), t(10, 30)), (t(10, 40), t(12, 10)), (t(12, 10), t(13, 40))];
        let l = |first, within| Lead { first, within };
        assert!(next_due(t(8, 39), l(10, 10), &cls).is_none());
        let d = next_due(t(8, 40), l(10, 10), &cls).unwrap();
        assert_eq!(d.kind, "next:08:50");
        assert_eq!(next_due(t(8, 42), l(10, 10), &cls).unwrap().kind, "next:08:50");
        assert!(next_due(t(8, 43), l(10, 10), &cls).is_none());
        assert_eq!(next_due(t(10, 30), l(10, 10), &cls).unwrap().start, t(10, 40));
        /* 连堂不推 */
        assert!(next_due(t(12, 0), l(10, 10), &cls).is_none());
        /* lead 很小时窗口不超过开课时间 */
        assert!(next_due(t(8, 50), l(1, 1), &cls).is_none());
        assert!(next_due(t(8, 40), l(0, 0), &cls).is_none());
    }

    #[test]
    fn segment_head_uses_first_lead() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        /* 上午 8:50、10:40；午休后 14:30；晚上 18:40 */
        let cls = [(t(8, 50), t(10, 30)), (t(10, 40), t(12, 10)), (t(14, 30), t(16, 0)), (t(18, 40), t(21, 50))];
        let l = Lead { first: 40, within: 15 };
        /* 全天第一节：早报已提醒，只有 within 一张 */
        assert!(next_due(t(8, 10), l, &cls).is_none());
        assert_eq!(next_due(t(8, 35), l, &cls).unwrap().kind, "next:08:50");
        assert!(next_due(t(8, 20), l, &cls).is_none());
        /* 段内只有 within */
        assert_eq!(next_due(t(10, 25), l, &cls).unwrap().kind, "next:10:40");
        assert!(next_due(t(10, 0), l, &cls).is_none());
        assert_eq!(next_due(t(13, 50), l, &cls).unwrap().kind, "next:14:30:early");
        assert_eq!(next_due(t(14, 15), l, &cls).unwrap().kind, "next:14:30");
        assert_eq!(next_due(t(18, 0), l, &cls).unwrap().kind, "next:18:40:early");
        /* 只关段内提醒 */
        assert!(next_due(t(10, 25), Lead { first: 40, within: 0 }, &cls).is_none());
        assert_eq!(next_due(t(13, 50), Lead { first: 40, within: 0 }, &cls).unwrap().kind, "next:14:30:early");
        /* first 不大于 within 时段首不多推 */
        assert!(next_due(t(13, 50), Lead { first: 15, within: 15 }, &cls).is_none());
    }

    #[test]
    fn next_fires_lists_full_day_sorted() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        /* 12:10 连堂不推；13:40→14:30 空档 50 分不算段首；16:00→18:40 算段首 */
        let cls = [(t(8, 50), t(10, 30)), (t(10, 40), t(12, 10)), (t(12, 10), t(13, 40)), (t(14, 30), t(16, 0)), (t(18, 40), t(21, 50))];
        let f = next_fires(Lead { first: 40, within: 15 }, &cls);
        let kinds: Vec<&str> = f.iter().map(|x| x.kind.as_str()).collect();
        assert_eq!(kinds, ["next:08:50", "next:10:40", "next:14:30", "next:18:40:early", "next:18:40"]);
        assert_eq!(f[0].fire, t(8, 35));
        assert_eq!(f[0].until, t(8, 38));
        assert_eq!(f[3].fire, t(18, 0));
        assert!(f.windows(2).all(|w| w[0].fire <= w[1].fire));
        assert!(next_fires(Lead { first: 0, within: 0 }, &cls).is_empty());
    }

    #[test]
    fn next_is_soonest() {
        let (m, t) = next_fire(at(2026, 10, 15, 8, 0), "07:00", "21:30", "SUN 20:00").unwrap();
        assert_eq!(m, Mode::Evening);
        assert_eq!(t, at(2026, 10, 15, 21, 30));
    }
}
