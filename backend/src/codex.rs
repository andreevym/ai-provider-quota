use crate::{
    jsonl::{read_first_json, read_jsonl_tail},
    model::{ProviderStatus, QuotaWindow},
    paths::{is_symlink, Roots},
    timeparse::parse_rfc3339_unix,
};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

const STALE_AFTER_SECS: u64 = 900;
const RECENT_DAYS: usize = 14;
const RECENT_FILES: usize = 12;

pub fn snapshot(roots: &Roots, now: u64) -> ProviderStatus {
    let sessions = roots.codex_sessions();
    let mut latest = 0u64;
    let mut windows = Vec::new();
    for path in recent_rollouts(&sessions) {
        if let Some((stamp, rows)) = snapshot_file(&path)
            && stamp > latest
        {
            latest = stamp;
            windows = rows;
        }
    }
    let stale = latest > 0 && now.saturating_sub(latest) > STALE_AFTER_SECS;
    let (status, message) = if windows.is_empty() {
        ("empty", "No quota in recent Codex sessions".to_string())
    } else if stale {
        ("stale", "Last known quota from local Codex logs".to_string())
    } else {
        ("ok", String::new())
    };
    ProviderStatus {
        id: "codex",
        name: "Codex",
        windows,
        fetched_at: latest,
        stale,
        status,
        message,
        agents: 0,
        subagents: 0,
        connected: true,
    }
}

pub fn recent_rollouts(root: &Path) -> Vec<PathBuf> {
    if is_symlink(root) || !root.is_dir() {
        return Vec::new();
    }
    let mut days = Vec::new();
    collect_day_dirs(root, &mut days);
    days.sort();
    days.reverse();
    let mut files = Vec::new();
    for day in days.into_iter().take(RECENT_DAYS) {
        if is_symlink(&day)
            || day.parent().is_some_and(is_symlink)
            || day
                .parent()
                .and_then(Path::parent)
                .is_some_and(is_symlink)
        {
            continue;
        }
        let Ok(entries) = fs::read_dir(&day) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !name.starts_with("rollout-") || path.extension().and_then(|ext| ext.to_str()) != Some("jsonl")
            {
                continue;
            }
            if is_symlink(&path) || !path.is_file() {
                continue;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            files.push((modified, path));
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().take(RECENT_FILES).map(|(_, path)| path).collect()
}

fn collect_day_dirs(root: &Path, days: &mut Vec<PathBuf>) {
    let Ok(years) = fs::read_dir(root) else {
        return;
    };
    for year in years.flatten() {
        let year_path = year.path();
        if !is_digit_name(&year_path, 4) || is_symlink(&year_path) {
            continue;
        }
        let Ok(months) = fs::read_dir(&year_path) else {
            continue;
        };
        for month in months.flatten() {
            let month_path = month.path();
            if !is_digit_name(&month_path, 2) || is_symlink(&month_path) {
                continue;
            }
            let Ok(day_entries) = fs::read_dir(&month_path) else {
                continue;
            };
            for day in day_entries.flatten() {
                let day_path = day.path();
                if is_digit_name(&day_path, 2) && day_path.is_dir() && !is_symlink(&day_path) {
                    days.push(day_path);
                }
            }
        }
    }
}

fn is_digit_name(path: &Path, len: usize) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.len() == len && name.bytes().all(|b| b.is_ascii_digit()))
}

pub fn snapshot_file(path: &Path) -> Option<(u64, Vec<QuotaWindow>)> {
    let events = read_jsonl_tail(path);
    for event in events.into_iter().rev() {
        if let Some(parsed) = parse_token_count(&event) {
            return Some(parsed);
        }
    }
    None
}

pub fn parse_token_count(event: &Value) -> Option<(u64, Vec<QuotaWindow>)> {
    if event.get("type").and_then(Value::as_str) != Some("event_msg") {
        return None;
    }
    let payload = event.get("payload")?;
    if payload.get("type").and_then(Value::as_str) != Some("token_count") {
        return None;
    }
    let limits = payload.get("rate_limits")?;
    if !limits.is_object() {
        return None;
    }
    match limits.get("limit_id").and_then(Value::as_str) {
        None | Some("codex") => {}
        Some(_) => return None,
    }
    let stamp = event
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(parse_rfc3339_unix)?;
    let mut windows = Vec::new();
    for key in ["primary", "secondary"] {
        if let Some(window) = parse_window(limits.get(key)) {
            windows.push(window);
        }
    }
    if windows.is_empty() {
        None
    } else {
        Some((stamp, windows))
    }
}

fn parse_window(row: Option<&Value>) -> Option<QuotaWindow> {
    let row = row?;
    if !row.is_object() {
        return None;
    }
    let used = json_number(row.get("used_percent")?)?;
    if !(0.0..=100.0).contains(&used) {
        return None;
    }
    let resets_at = json_u64(row.get("resets_at")?)?;
    let minutes = json_u64(row.get("window_minutes")?)?;
    if minutes == 0 {
        return None;
    }
    let label = match minutes {
        300 => "Session".to_string(),
        10080 => "Weekly".to_string(),
        other => format!("{other} min"),
    };
    Some(QuotaWindow {
        label,
        remaining: ((100.0 - used) * 1000.0).round() / 1000.0,
        resets_at,
    })
}

fn json_number(value: &Value) -> Option<f64> {
    if value.is_boolean() {
        return None;
    }
    value.as_f64().or_else(|| value.as_i64().map(|n| n as f64))
}

fn json_u64(value: &Value) -> Option<u64> {
    if let Some(number) = value.as_u64() {
        return Some(number);
    }
    let number = value.as_i64()?;
    u64::try_from(number).ok()
}

pub fn session_kind(path: &Path) -> Option<&'static str> {
    let event = read_first_json(path)?;
    if event.get("type").and_then(Value::as_str) != Some("session_meta") {
        return Some("user");
    }
    let payload = event.get("payload")?;
    if payload.get("thread_source").and_then(Value::as_str) == Some("subagent")
        || payload.get("parent_thread_id").is_some()
    {
        Some("subagent")
    } else {
        Some("user")
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_token_count, snapshot_file};
    use serde_json::json;
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn sample_event(timestamp: &str, used: f64) -> serde_json::Value {
        json!({
            "timestamp": timestamp,
            "type": "event_msg",
            "payload": {
                "type": "token_count",
                "rate_limits": {
                    "limit_id": "codex",
                    "primary": {
                        "used_percent": used,
                        "window_minutes": 10080,
                        "resets_at": 1_797_895_299u64
                    },
                    "secondary": null
                }
            }
        })
    }

    #[test]
    fn reads_weekly_remaining_from_token_count() {
        let (stamp, windows) =
            parse_token_count(&sample_event("2026-12-18T15:49:33.068Z", 87.0)).unwrap();
        assert_eq!(stamp, 1_797_608_973);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].label, "Weekly");
        assert_eq!(windows[0].remaining, 13.0);
        assert_eq!(windows[0].resets_at, 1_797_895_299);
    }

    #[test]
    fn rejects_invalid_timestamp_instead_of_inventing_quota_time() {
        assert!(parse_token_count(&sample_event("20261218154933", 10.0)).is_none());
        assert!(parse_token_count(&sample_event("not-a-date", 10.0)).is_none());
    }

    #[test]
    fn skips_foreign_limit_id_and_out_of_range_percent() {
        let mut event = sample_event("2026-12-18T15:49:33Z", 10.0);
        event["payload"]["rate_limits"]["limit_id"] = json!("other");
        assert!(parse_token_count(&event).is_none());

        let event = sample_event("2026-12-18T15:49:33Z", 140.0);
        assert!(parse_token_count(&event).is_none());
    }

    #[test]
    fn ignores_broken_jsonl_lines_and_uses_latest_valid_event() {
        let dir = unique_temp_dir();
        let path = dir.join("rollout-test.jsonl");
        let body = concat!(
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\"}}\n",
            "this is not json\n",
            "{\"timestamp\":\"2026-12-18T15:49:33.068Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"limit_id\":\"codex\",\"primary\":{\"used_percent\":87.0,\"window_minutes\":10080,\"resets_at\":1797895299}}}}\n"
        );
        fs::write(&path, body).unwrap();
        let (stamp, windows) = snapshot_file(&path).unwrap();
        assert_eq!(stamp, 1_797_608_973);
        assert_eq!(windows[0].remaining, 13.0);
        let _ = fs::remove_dir_all(dir);
    }

    fn unique_temp_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("agentboard-codex-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }
}
