use crate::render::Class;
use anyhow::{anyhow, bail, Result};
use chrono::{Datelike, Duration, NaiveDate};

#[derive(Debug, Clone)]
pub struct SelectedClass {
    pub class: Class,
    pub start_node: u32,
    pub end_node: u32,
}

pub fn parse_date(token: &str, today: NaiveDate) -> Option<NaiveDate> {
    match token {
        "今天" => return Some(today),
        "明天" => return Some(today + Duration::days(1)),
        "后天" => return Some(today + Duration::days(2)),
        "大后天" => return Some(today + Duration::days(3)),
        _ => {}
    }

    let weekdays = ["一", "二", "三", "四", "五", "六", "日"];
    for (prefix, weeks_ahead) in [("下星期", 1), ("下周", 1), ("星期", 0), ("礼拜", 0), ("周", 0)] {
        if let Some(day) = token.strip_prefix(prefix) {
            let index = weekdays
                .iter()
                .position(|x| *x == day)
                .or_else(|| (day == "天").then_some(6))
                .or_else(|| (1..=7).find(|n| day == n.to_string()).map(|n| n - 1))?;
            let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
            return Some(monday + Duration::days((weeks_ahead * 7 + index) as i64));
        }
    }

    if let Some((month, day)) = token.split_once('月') {
        let day = day.strip_suffix('日').or_else(|| day.strip_suffix('号')).unwrap_or(day);
        return NaiveDate::from_ymd_opt(today.year(), month.parse().ok()?, day.parse().ok()?);
    }

    let sep = if token.contains('-') {
        '-'
    } else if token.contains('.') {
        '.'
    } else if token.contains('/') {
        '/'
    } else {
        return None;
    };
    let parts: Vec<_> = token.split(sep).collect();
    match parts.as_slice() {
        [month, day] => NaiveDate::from_ymd_opt(today.year(), month.parse().ok()?, day.parse().ok()?),
        [year, month, day] if year.len() == 4 => NaiveDate::from_ymd_opt(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?),
        _ => None,
    }
}

pub fn parse_nodes(token: &str) -> Option<(u32, u32)> {
    let token = token
        .trim()
        .strip_prefix("第")
        .unwrap_or(token.trim())
        .strip_suffix('节')
        .unwrap_or_else(|| token.trim().strip_prefix("第").unwrap_or(token.trim()));
    let normalized = token.replace("到", "-").replace(['~', '–', '—'], "-");
    let nodes: Vec<u32> = if normalized.contains(',') {
        normalized.split(',').map(str::parse).collect::<std::result::Result<_, _>>().ok()?
    } else if normalized.contains('-') {
        let (start, end) = normalized.split_once('-')?;
        vec![start.parse().ok()?, end.parse().ok()?]
    } else {
        vec![normalized.parse().ok()?]
    };
    if nodes.is_empty() || nodes[0] == 0 {
        return None;
    }
    if nodes.windows(2).any(|w| w[1] != w[0] + 1) {
        return None;
    }
    Some((*nodes.first()?, *nodes.last()?))
}

fn normalize_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).map(|c| if c.is_ascii() { c.to_ascii_lowercase() } else { c }).collect()
}

fn class_list(classes: &[Class]) -> String {
    if classes.is_empty() {
        return "当天没有课".into();
    }
    classes.iter().map(|c| format!("{}–{} {}（{}）", c.start, c.end, c.name, c.periods)).collect::<Vec<_>>().join("；")
}

pub fn select_classes(classes: &[Class], terms: &[String]) -> Result<Vec<SelectedClass>> {
    let mut selected: Vec<_> = classes
        .iter()
        .filter(|c| c.start_node > 0 && c.end_node >= c.start_node)
        .map(|c| SelectedClass { class: c.clone(), start_node: c.start_node, end_node: c.end_node })
        .collect();
    let mut name_terms = Vec::new();
    for term in terms {
        if let Some(nodes) = parse_nodes(term) {
            selected.retain_mut(|x| {
                let start = x.start_node.max(nodes.0);
                let end = x.end_node.min(nodes.1);
                if start > end {
                    false
                } else {
                    x.start_node = start;
                    x.end_node = end;
                    true
                }
            });
        } else if matches!(term.as_str(), "上午" | "下午" | "晚上") {
            selected.retain(|x| {
                let Some((hour, minute)) = x.class.start.split_once(':') else { return false };
                let Ok(hour) = hour.parse::<u32>() else { return false };
                let Ok(minute) = minute.parse::<u32>() else { return false };
                let start = hour * 60 + minute;
                match term.as_str() {
                    "上午" => start < 12 * 60 + 30,
                    "下午" => (12 * 60 + 30..17 * 60 + 50).contains(&start),
                    _ => start >= 17 * 60 + 50,
                }
            });
        } else {
            name_terms.push(term.as_str());
        }
    }

    if !name_terms.is_empty() {
        let query = normalize_name(&name_terms.join(""));
        let names: std::collections::BTreeSet<_> =
            selected.iter().map(|x| x.class.name.clone()).filter(|name| normalize_name(name).contains(&query)).collect();
        if names.len() > 1 {
            bail!("匹配到多门课：{}，请写全课名", names.iter().cloned().collect::<Vec<_>>().join("、"));
        }
        if names.is_empty() {
            bail!("没找到“{}”。当天课程：{}", name_terms.join(" "), class_list(classes));
        }
        let name = names.into_iter().next().unwrap();
        selected.retain(|x| x.class.name == name);
    }
    if selected.is_empty() {
        bail!("当天没有匹配课程。当天课程：{}", class_list(classes));
    }
    Ok(selected)
}

pub fn parse_node_selector(token: &str) -> Result<(u32, u32)> {
    parse_nodes(token).ok_or_else(|| anyhow!("节次格式示例：6、6-7、6到7"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 14).unwrap()
    }

    #[test]
    fn parses_relative_weekday_and_calendar_dates() {
        assert_eq!(parse_date("今天", today()), Some(today()));
        assert_eq!(parse_date("大后天", today()), Some(NaiveDate::from_ymd_opt(2026, 10, 17).unwrap()));
        assert_eq!(parse_date("周一", today()), Some(NaiveDate::from_ymd_opt(2026, 10, 12).unwrap()));
        assert_eq!(parse_date("下星期天", today()), Some(NaiveDate::from_ymd_opt(2026, 10, 25).unwrap()));
        assert_eq!(parse_date("礼拜天", today()), Some(NaiveDate::from_ymd_opt(2026, 10, 18).unwrap()));
        assert_eq!(parse_date("10月14号", today()), Some(today()));
        assert_eq!(parse_date("2026/10/14", today()), Some(today()));
        assert_eq!(parse_date("2/30", today()), None);
    }

    #[test]
    fn parses_node_ranges_and_requires_contiguous_lists() {
        assert_eq!(parse_nodes("6"), Some((6, 6)));
        assert_eq!(parse_nodes("第6-7节"), Some((6, 7)));
        assert_eq!(parse_nodes("6,7"), Some((6, 7)));
        assert_eq!(parse_nodes("6,8"), None);
    }

    #[test]
    fn selects_partial_nodes_and_combined_time_and_name_filters() {
        let classes: Vec<Class> = serde_json::from_value(serde_json::json!([
            {"start":"11:30","end":"12:10","name":"英语 A","startNode":5,"endNode":5,"teacher":"","location":"","source":"regular"},
            {"start":"14:30","end":"16:00","name":"英语 B","startNode":6,"endNode":7,"teacher":"","location":"","source":"regular"}
        ]))
        .unwrap();
        let selected = select_classes(&classes, &["下午".into(), "英语".into(), "7".into()]).unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!((selected[0].start_node, selected[0].end_node), (7, 7));
        assert!(select_classes(&classes, &["英语".into()]).is_err());
    }
}
