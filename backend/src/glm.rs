use crate::{
    model::{ProviderStatus, QuotaWindow},
    paths::{Roots, is_symlink},
};
use serde_json::Value;
use std::{fs::File, io::Read};

pub fn snapshot(roots: &Roots, now: u64) -> ProviderStatus {
    let path = roots.zcode_home.join("agentboard-zai.json");
    if is_symlink(&roots.zcode_home) {
        return ProviderStatus::connected_without_quota("glm", "GLM");
    }
    path.symlink_metadata()
        .ok()
        .filter(|m| m.is_file() && m.len() <= 4096)
        .and_then(|_| File::open(path).ok())
        .and_then(|file| serde_json::from_reader(file.take(4096)).ok())
        .and_then(|data| parse(&data, now))
        .unwrap_or_else(|| ProviderStatus::connected_without_quota("glm", "GLM"))
}

fn parse(data: &Value, now: u64) -> Option<ProviderStatus> {
    let fetched_at = data["fetchedAt"].as_u64()?;
    if now.checked_sub(fetched_at)? >= 300 || data.get("issue").is_some() {
        return None;
    }
    let mut status = ProviderStatus::connected_without_quota("glm", "GLM");
    for (field, label, duration) in [
        ("fiveHours", "5h", 5 * 3600),
        ("weekly", "Weekly", 7 * 86400),
    ] {
        let item = &data[field];
        let (Some(used), Some(resets_at)) = (item["used"].as_f64(), item["reset"].as_u64()) else {
            continue;
        };
        if (0.0..=100.0).contains(&used) && resets_at > now && resets_at - fetched_at <= duration {
            status.windows.push(QuotaWindow {
                label: label.into(),
                remaining: 100.0 - used,
                resets_at,
            });
        }
    }
    if status.windows.is_empty() {
        return None;
    }
    status.status = "ok";
    status.message.clear();
    status.fetched_at = fetched_at;
    Some(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reset_must_fit_the_window_at_fetch_time() {
        let mut data = json!({
            "fetchedAt": 1000,
            "fiveHours": {"used": 0, "reset": 1000 + 5 * 3600},
            "weekly": {"used": 50, "reset": 1000 + 7 * 86400},
        });
        assert_eq!(parse(&data, 1100).unwrap().windows.len(), 2);
        data["fiveHours"]["reset"] = json!(1001 + 5 * 3600);
        assert_eq!(parse(&data, 1100).unwrap().windows[0].label, "Weekly");
        data["weekly"]["reset"] = json!(1001 + 7 * 86400);
        assert!(parse(&data, 1100).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_skips_symlinked_cache() {
        let dir = std::env::temp_dir().join(format!("agentboard-glm-{}", std::process::id()));
        let roots = Roots::blank(&dir);
        std::fs::create_dir(&dir).unwrap();
        std::fs::create_dir(&roots.zcode_home).unwrap();
        let cache = roots.zcode_home.join("agentboard-zai.json");
        let target = dir.join("fixture.json");
        let data = json!({"fetchedAt": 1000, "fiveHours": {"used": 10, "reset": 1200}});
        std::fs::write(&cache, data.to_string()).unwrap();
        assert_eq!(snapshot(&roots, 1100).windows.len(), 1);
        std::fs::rename(&cache, &target).unwrap();
        std::os::unix::fs::symlink(&target, &cache).unwrap();
        assert!(snapshot(&roots, 1100).windows.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_current_valid_windows() {
        let mut data = json!({"fetchedAt":1000, "fiveHours":{"used":100,"reset":1200},
            "weekly":{"used":25.5,"reset":2000}, "other":"hidden"});
        let status = parse(&data, 1100).unwrap();
        assert_eq!(status.windows[0].remaining, 0.0);
        assert_eq!(status.windows[1].remaining, 74.5);
        assert!(!status.to_json().to_string().contains("hidden"));
        assert_eq!(parse(&data, 1200).unwrap().windows.len(), 1);
        assert!(parse(&data, 1300).is_none());
        assert!(parse(&data, 999).is_none());
        data["weekly"]["used"] = json!(101);
        assert!(parse(&data, 1200).is_none());
        data["issue"] = json!("key");
        assert!(parse(&data, 1100).is_none());
    }
}
