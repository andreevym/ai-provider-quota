use crate::{
    cli::run_json,
    model::{ProviderStatus, QuotaWindow},
    paths::Roots,
    timeparse::parse_rfc3339_unix,
};
use serde_json::Value;

pub fn snapshot(roots: &Roots, now: u64) -> ProviderStatus {
    match run_json(&roots.muse_bin, &["usage", "--json"])
        .ok()
        .and_then(|value| parse_usage(&value, now))
    {
        Some(status) => status,
        None => ProviderStatus::connected_without_quota("muse", "Muse"),
    }
}

pub fn parse_usage(value: &Value, now: u64) -> Option<ProviderStatus> {
    let mut windows = Vec::new();
    collect_windows(value, &mut windows);
    if windows.is_empty() {
        return None;
    }
    Some(ProviderStatus {
        id: "muse",
        name: "Muse",
        windows,
        fetched_at: now,
        stale: false,
        status: "ok",
        message: String::new(),
        agents: 0,
        subagents: 0,
        connected: true,
    })
}

fn collect_windows(value: &Value, windows: &mut Vec<QuotaWindow>) {
    if let Some(window) = window_from(value) {
        windows.push(window);
    }
    match value {
        Value::Array(items) => {
            for item in items {
                collect_windows(item, windows);
            }
        }
        Value::Object(map) => {
            for (key, child) in map {
                if key == "usedPercent" || key == "resetsAtMs" || key == "windowDurationMins" {
                    continue;
                }
                collect_windows(child, windows);
            }
        }
        _ => {}
    }
}

fn window_from(value: &Value) -> Option<QuotaWindow> {
    let used = value.get("usedPercent").and_then(Value::as_f64)?;
    if !(0.0..=100.0).contains(&used) {
        return None;
    }
    let resets_at = reset_unix(value)?;
    let label = match value.get("window").and_then(Value::as_str) {
        Some("weekly") => "Weekly",
        Some("session") | Some("five_hour") | Some("5h") => "Session",
        _ => match value.get("windowDurationMins").and_then(Value::as_u64) {
            Some(10080) => "Weekly",
            Some(300) => "Session",
            _ => "Quota",
        },
    };
    Some(QuotaWindow {
        label: label.into(),
        remaining: (100.0 - used).clamp(0.0, 100.0),
        resets_at,
    })
}

fn reset_unix(value: &Value) -> Option<u64> {
    if let Some(ms) = value.get("resetsAtMs").and_then(Value::as_u64) {
        return Some(if ms > 10_000_000_000 { ms / 1000 } else { ms });
    }
    if let Some(stamp) = value.get("resetsAt").and_then(Value::as_str) {
        return parse_rfc3339_unix(stamp);
    }
    value.get("resetsAt").and_then(Value::as_u64)
}

#[cfg(test)]
mod tests {
    use super::parse_usage;
    use serde_json::json;

    #[test]
    fn reads_used_percent_and_reset_without_inventing_quota() {
        let status = parse_usage(
            &json!({
                "weekly": {
                    "window": "weekly",
                    "usedPercent": 20.0,
                    "windowDurationMins": 10080,
                    "resetsAtMs": 1_798_024_864_000u64
                }
            }),
            1_800_000_000,
        )
        .unwrap();
        assert_eq!(status.windows[0].label, "Weekly");
        assert!((status.windows[0].remaining - 80.0).abs() < 0.001);
        assert_eq!(status.windows[0].resets_at, 1_798_024_864);
    }

    #[test]
    fn rejects_missing_reset() {
        assert!(parse_usage(&json!({"usedPercent": 10.0}), 1).is_none());
    }
}
