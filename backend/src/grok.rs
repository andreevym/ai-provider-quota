use crate::{
    cli::run_json,
    model::{ProviderStatus, QuotaWindow},
    paths::Roots,
    timeparse::parse_rfc3339_unix,
};
use serde_json::Value;

pub fn snapshot(roots: &Roots, now: u64) -> ProviderStatus {
    match run_json(&roots.grok_bin, &["usage", "--json"])
        .ok()
        .and_then(|value| parse_usage(&value, now))
    {
        Some(status) => status,
        None => ProviderStatus::connected_without_quota("grok", "Grok"),
    }
}

pub fn parse_usage(value: &Value, now: u64) -> Option<ProviderStatus> {
    if value.get("status").and_then(Value::as_str) != Some("ok") {
        return None;
    }
    let used = value.get("usedPercent").and_then(Value::as_f64)?;
    if !(0.0..=100.0).contains(&used) {
        return None;
    }
    let resets_at = value
        .get("resetsAt")
        .and_then(Value::as_str)
        .and_then(parse_rfc3339_unix)?;
    let period = value
        .get("period")
        .and_then(Value::as_str)
        .unwrap_or("weekly");
    let label = if period.eq_ignore_ascii_case("weekly") {
        "Weekly"
    } else {
        "Session"
    };
    Some(ProviderStatus {
        id: "grok",
        name: "Grok",
        windows: vec![QuotaWindow {
            label: label.into(),
            remaining: (100.0 - used).clamp(0.0, 100.0),
            resets_at,
        }],
        fetched_at: now,
        stale: false,
        status: "ok",
        message: String::new(),
        agents: 0,
        subagents: 0,
        connected: true,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_usage;
    use serde_json::json;

    #[test]
    fn reads_weekly_remaining_from_cli_json() {
        let status = parse_usage(
            &json!({
                "status": "ok",
                "plan": "Premium",
                "period": "weekly",
                "usedPercent": 12.3,
                "resetsAt": "2026-12-23T11:21:04Z"
            }),
            1_800_000_000,
        )
        .unwrap();
        assert_eq!(status.status, "ok");
        assert_eq!(status.windows[0].label, "Weekly");
        assert!((status.windows[0].remaining - 87.7).abs() < 0.001);
        assert_eq!(status.windows[0].resets_at, 1_798_024_864);
        assert!(status.connected);
    }

    #[test]
    fn rejects_missing_or_out_of_range_percent() {
        assert!(parse_usage(&json!({"status":"ok","period":"weekly","resetsAt":"2026-12-23T11:21:04Z"}), 1).is_none());
        assert!(parse_usage(&json!({"status":"ok","usedPercent":140.0,"resetsAt":"2026-12-23T11:21:04Z"}), 1).is_none());
        assert!(parse_usage(&json!({"status":"error","usedPercent":10.0,"resetsAt":"2026-12-23T11:21:04Z"}), 1).is_none());
    }
}
