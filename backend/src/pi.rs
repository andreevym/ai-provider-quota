use crate::{
    cli::run_json,
    model::{ProviderStatus, QuotaWindow},
    paths::Roots,
    timeparse::parse_rfc3339_unix,
};
use serde_json::Value;

pub fn snapshot(roots: &Roots, now: u64) -> ProviderStatus {
    match run_json(&roots.pi_bin, &["usage", "--format", "json"])
        .ok()
        .and_then(|value| parse_usage(&value, now))
    {
        Some(status) => status,
        None => ProviderStatus::connected_without_quota("pi", "Pi"),
    }
}

pub fn parse_usage(value: &Value, now: u64) -> Option<ProviderStatus> {
    if let Some(schema) = value.get("schema").and_then(Value::as_str)
        && schema != "pi.usage.v1"
    {
        return None;
    }
    let providers = value.get("providers").and_then(Value::as_array)?;
    let mut windows = Vec::new();
    for provider in providers {
        collect_windows(provider, &mut windows);
    }
    if windows.is_empty() {
        return None;
    }
    Some(ProviderStatus {
        id: "pi",
        name: "Pi",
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
    if let Some(items) = value.get("windows").and_then(Value::as_array) {
        for item in items {
            if let Some(window) = window_from(item) {
                windows.push(window);
            }
        }
    }
}

fn window_from(value: &Value) -> Option<QuotaWindow> {
    let remaining = remaining_percent(value)?;
    let resets_at = reset_unix(value)?;
    let label = value
        .get("label")
        .or_else(|| value.get("window"))
        .and_then(Value::as_str)
        .unwrap_or("Quota");
    let label = match label {
        "weekly" | "Weekly" => "Weekly",
        "session" | "Session" | "5h" => "Session",
        other => return Some(QuotaWindow {
            label: crate::model::safe_quota_label(other),
            remaining,
            resets_at,
        }),
    };
    Some(QuotaWindow {
        label: label.into(),
        remaining,
        resets_at,
    })
}

fn remaining_percent(value: &Value) -> Option<f64> {
    if let Some(remaining) = value
        .get("remainingPercent")
        .or_else(|| value.get("remaining"))
        .and_then(Value::as_f64)
    {
        return (0.0..=100.0).contains(&remaining).then_some(remaining);
    }
    let used = value.get("usedPercent").and_then(Value::as_f64)?;
    (0.0..=100.0)
        .contains(&used)
        .then_some((100.0 - used).clamp(0.0, 100.0))
}

fn reset_unix(value: &Value) -> Option<u64> {
    if let Some(stamp) = value
        .get("resetsAt")
        .or_else(|| value.get("resetTime"))
        .and_then(Value::as_str)
    {
        return parse_rfc3339_unix(stamp);
    }
    if let Some(ms) = value.get("resetsAtMs").and_then(Value::as_u64) {
        return Some(if ms > 10_000_000_000 { ms / 1000 } else { ms });
    }
    value.get("resetsAt").and_then(Value::as_u64)
}

#[cfg(test)]
mod tests {
    use super::parse_usage;
    use serde_json::json;

    #[test]
    fn empty_provider_list_is_not_quota() {
        assert!(parse_usage(&json!({"providers":[],"schema":"pi.usage.v1"}), 1).is_none());
    }

    #[test]
    fn reads_remaining_percent_when_cli_reports_it() {
        let status = parse_usage(
            &json!({
                "schema": "pi.usage.v1",
                "providers": [{
                    "id": "example",
                    "remainingPercent": 42.0,
                    "resetsAt": "2026-12-23T11:21:04Z",
                    "window": "weekly"
                }]
            }),
            1_800_000_000,
        )
        .unwrap();
        assert_eq!(status.windows[0].remaining, 42.0);
        assert_eq!(status.windows[0].label, "Weekly");
    }

    #[test]
    fn unknown_window_labels_are_sanitized() {
        let status = parse_usage(
            &json!({
                "schema": "pi.usage.v1",
                "providers": [{
                    "remainingPercent": 42.0,
                    "resetsAt": "2026-12-23T11:21:04Z",
                    "window": "<img src=x onerror=alert(1)>"
                }]
            }),
            1_800_000_000,
        )
        .unwrap();
        assert_eq!(status.windows[0].label, "img srcx onerroralert1");
    }
}
