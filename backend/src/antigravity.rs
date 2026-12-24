use crate::{
    cli::run_json,
    model::{ProviderStatus, QuotaWindow},
    paths::Roots,
    timeparse::parse_rfc3339_unix,
};
use serde_json::Value;

pub fn snapshot(roots: &Roots, now: u64) -> ProviderStatus {
    match run_json(&roots.agy_bin, &["usage", "--json"])
        .ok()
        .and_then(|value| parse_usage(&value, now))
    {
        Some(status) => status,
        None => ProviderStatus::connected_without_quota("antigravity", "Antigravity"),
    }
}

pub fn parse_usage(value: &Value, now: u64) -> Option<ProviderStatus> {
    let groups = value
        .pointer("/command/data/groups")
        .or_else(|| value.pointer("/data/groups"))
        .or_else(|| value.get("groups"))
        .and_then(Value::as_array)?;
    let mut windows = Vec::new();
    for group in groups {
        let group_name = group
            .get("name")
            .or_else(|| group.get("displayName"))
            .and_then(Value::as_str)
            .unwrap_or("Quota");
        let Some(buckets) = group.get("buckets").and_then(Value::as_array) else {
            continue;
        };
        for bucket in buckets {
            let Some(remaining) = remaining_percent(bucket) else {
                continue;
            };
            let Some(resets_at) = reset_unix(bucket) else {
                continue;
            };
            let window = bucket
                .get("window")
                .or_else(|| bucket.get("kind"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let label = quota_label(group_name, window, bucket);
            windows.push(QuotaWindow {
                label,
                remaining,
                resets_at,
            });
        }
    }
    if windows.is_empty() {
        return None;
    }
    Some(ProviderStatus {
        id: "antigravity",
        name: "Antigravity",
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

fn remaining_percent(bucket: &Value) -> Option<f64> {
    if let Some(fraction) = bucket
        .get("remaining_fraction")
        .or_else(|| bucket.get("remainingFraction"))
        .and_then(Value::as_f64)
    {
        if (0.0..=1.0).contains(&fraction) {
            return Some((fraction * 100.0).clamp(0.0, 100.0));
        }
        return None;
    }
    let remaining = bucket
        .get("remainingPercent")
        .or_else(|| bucket.get("remaining"))
        .and_then(Value::as_f64)?;
    (0.0..=100.0).contains(&remaining).then_some(remaining)
}

fn reset_unix(bucket: &Value) -> Option<u64> {
    if let Some(stamp) = bucket
        .get("reset_time")
        .or_else(|| bucket.get("resetTime"))
        .or_else(|| bucket.get("resetsAt"))
        .and_then(Value::as_str)
    {
        return parse_rfc3339_unix(stamp);
    }
    bucket
        .get("resetsAt")
        .or_else(|| bucket.get("reset_time"))
        .and_then(Value::as_u64)
}

fn quota_label(group_name: &str, window: &str, bucket: &Value) -> String {
    let window_label = match window {
        "weekly" | "7d" => "Weekly",
        "5h" | "five_hour" | "session" => "Session",
        _ => bucket
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("Quota"),
    };
    let window_label = crate::model::safe_quota_label(window_label);
    let group_name = crate::model::safe_quota_label(group_name);
    if group_name.is_empty() || group_name == "Quota" {
        window_label
    } else {
        crate::model::safe_quota_label(&format!("{group_name} · {window_label}"))
    }
}

#[cfg(test)]
mod tests {
    use super::parse_usage;
    use serde_json::json;

    #[test]
    fn reads_group_windows_from_cli_json() {
        let status = parse_usage(
            &json!({
                "command": {
                    "data": {
                        "groups": [{
                            "name": "GEMINI MODELS",
                            "buckets": [
                                {"id":"gemini-weekly","window":"weekly","remaining_fraction":0.91,"reset_time":"2026-12-23T11:21:04Z"},
                                {"id":"gemini-5h","window":"5h","remaining_fraction":0.40,"reset_time":"2026-12-19T18:00:00Z"}
                            ]
                        }]
                    }
                }
            }),
            1_800_000_000,
        )
        .unwrap();
        assert_eq!(status.windows.len(), 2);
        assert_eq!(status.windows[0].label, "GEMINI MODELS · Weekly");
        assert!((status.windows[0].remaining - 91.0).abs() < 0.001);
        assert_eq!(status.windows[1].label, "GEMINI MODELS · Session");
        assert!((status.windows[1].remaining - 40.0).abs() < 0.001);
    }

    #[test]
    fn rejects_missing_remaining_instead_of_inventing_quota() {
        assert!(parse_usage(&json!({"groups":[{"name":"GEMINI","buckets":[{"window":"weekly"}]}]}), 1).is_none());
    }
}
