use crate::{
    adapters::adapters_for,
    connections::Connections,
    harness::{count_for_provider, harness_json, snapshot_harnesses},
    model::{snapshot_json, ProviderStatus},
    paths::{now_unix, Roots},
};
use serde_json::Value;

pub fn collect(roots: &Roots) -> Value {
    collect_at(roots, now_unix())
}

pub fn collect_at(roots: &Roots, now: u64) -> Value {
    let harnesses = snapshot_harnesses(roots, now);
    let connections = Connections::load(&roots.connections_path);
    let mut providers: Vec<ProviderStatus> = adapters_for(&connections, roots)
        .into_iter()
        .map(|adapter| {
            let mut status = adapter.snapshot(roots, now);
            status.connected = connections.is_connected(adapter.id());
            let count = count_for_provider(&harnesses, adapter.id());
            status.agents = count.agents;
            status.subagents = count.subagents;
            status
        })
        .collect();
    providers.sort_by_key(|provider| match provider.id {
        "codex" => 0,
        "grok" => 1,
        "antigravity" => 2,
        "glm" => 3,
        "claude" => 4,
        "cursor" => 5,
        "muse" => 6,
        "pi" => 7,
        _ => 9,
    });
    let updated_at = providers
        .iter()
        .map(|provider| provider.fetched_at)
        .max()
        .unwrap_or(0);
    let running = harnesses.iter().map(|harness| harness.agents).sum();
    let subagents = harnesses.iter().map(|harness| harness.subagents).sum();
    let harness_values = harnesses.iter().map(harness_json).collect::<Vec<_>>();
    snapshot_json(
        updated_at,
        &providers,
        &harness_values,
        running,
        subagents,
        crate::allowlist::allowlist_json_for(Some(roots)),
    )
}

#[cfg(test)]
mod tests {
    use super::collect_at;
    use crate::paths::Roots;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn snapshot_lists_only_installed_providers_without_invented_offline_quotas() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("agentboard-snap-{nanos}"));
        let day = dir.join("codex/sessions/2026/12/18");
        fs::create_dir_all(&day).unwrap();
        fs::create_dir_all(dir.join("grok")).unwrap();
        fs::write(
            day.join("rollout-2026-12-18T18-49-13-test.jsonl"),
            concat!(
                "{\"timestamp\":\"2026-12-18T15:49:20.572Z\",\"type\":\"session_meta\",\"payload\":{\"thread_source\":\"user\"}}\n",
                "{\"timestamp\":\"2026-12-18T15:49:33.068Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"limit_id\":\"codex\",\"primary\":{\"used_percent\":87.0,\"window_minutes\":10080,\"resets_at\":1797895299},\"secondary\":null}}}\n"
            ),
        )
        .unwrap();
        let roots = Roots::blank(&dir);
        let json = collect_at(&roots, 1_797_608_973);
        let providers = json["providers"].as_array().unwrap();
        assert_eq!(providers.len(), 2);
        assert_eq!(providers[0]["id"], "codex");
        assert_eq!(providers[0]["windows"][0]["label"], "Weekly");
        assert_eq!(providers[0]["windows"][0]["remaining"], 13.0);
        assert_eq!(providers[0]["windows"][0]["resetsAt"], 1_797_895_299u64);
        assert_eq!(providers[1]["id"], "grok");
        assert_eq!(providers[1]["status"], "offline");
        assert_eq!(providers[1]["message"], "Provider quota not connected");
        assert_eq!(providers[1]["connected"], false);
        assert!(providers[1]["windows"].as_array().unwrap().is_empty());
        assert!(providers[1].get("remaining").is_none());
        assert_eq!(json["privacy"]["readsTokens"], false);
        assert_eq!(json["privacy"]["usesUserToken"], false);
        assert!(!json["allowlist"].as_array().unwrap().iter().any(|item| item["bin"] == "muse"));
        let harness_ids: Vec<_> = json["harnesses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert!(harness_ids.contains(&"codex"));
        assert!(harness_ids.contains(&"grok"));
        assert!(!harness_ids.contains(&"muse"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn connected_provider_without_local_quota_stays_empty() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("agentboard-snap-conn-{nanos}"));
        fs::create_dir_all(dir.join("grok")).unwrap();
        fs::write(
            dir.join("connections.json"),
            "{\"providers\":{\"codex\":true,\"grok\":true,\"antigravity\":false,\"glm\":false}}\n",
        )
        .unwrap();
        let roots = Roots::blank(&dir);
        let json = collect_at(&roots, 1_797_608_973);
        let grok = json["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|provider| provider["id"] == "grok")
            .unwrap();
        assert_eq!(grok["connected"], true);
        assert_eq!(grok["status"], "empty");
        assert_eq!(grok["message"], "No local quota data");
        assert!(grok["windows"].as_array().unwrap().is_empty());
        assert!(grok.get("remaining").is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_harness_is_omitted() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("agentboard-snap-miss-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let json = collect_at(&Roots::blank(&dir), 1_797_608_973);
        assert!(json["providers"].as_array().unwrap().is_empty());
        assert!(json["harnesses"].as_array().unwrap().is_empty());
        let _ = fs::remove_dir_all(dir);
    }
}
