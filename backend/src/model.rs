use serde_json::{json, Value};

pub const PROVIDER_IDS: [&str; 8] = [
    "codex",
    "grok",
    "antigravity",
    "glm",
    "claude",
    "cursor",
    "muse",
    "pi",
];

pub const PRIVACY_MESSAGE: &str = "The Docker backend does not read or use your provider tokens. The optional GNOME helper uses a separate key only for Z.ai quota. Agentboard never opens credential files and never sends your token. It only runs the allowlisted commands, and only for tools installed on that computer.";

/// Keep quota labels printable and short. CLI JSON is untrusted input for the web page.
pub fn safe_quota_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '-' | '_' | '.' | '·'))
        .take(48)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "Quota".into()
    } else {
        cleaned.into()
    }
}

#[derive(Clone, Debug, Default)]
pub struct QuotaWindow {
    pub label: String,
    pub remaining: f64,
    pub resets_at: u64,
}

#[derive(Clone, Debug)]
pub struct ProviderStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub windows: Vec<QuotaWindow>,
    pub fetched_at: u64,
    pub stale: bool,
    pub status: &'static str,
    pub message: String,
    pub agents: u32,
    pub subagents: u32,
    pub connected: bool,
}

impl ProviderStatus {
    pub fn disconnected(id: &'static str, name: &'static str) -> Self {
        Self {
            id,
            name,
            windows: Vec::new(),
            fetched_at: 0,
            stale: false,
            status: "offline",
            message: "Provider quota not connected".into(),
            agents: 0,
            subagents: 0,
            connected: false,
        }
    }

    pub fn connected_without_quota(id: &'static str, name: &'static str) -> Self {
        Self {
            id,
            name,
            windows: Vec::new(),
            fetched_at: 0,
            stale: false,
            status: "empty",
            message: "No local quota data".into(),
            agents: 0,
            subagents: 0,
            connected: true,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "windows": self.windows.iter().map(|window| json!({
                "label": window.label,
                "remaining": window.remaining,
                "resetsAt": window.resets_at,
            })).collect::<Vec<_>>(),
            "fetchedAt": self.fetched_at,
            "stale": self.stale,
            "status": self.status,
            "message": self.message,
            "agents": self.agents,
            "subagents": self.subagents,
            "connected": self.connected,
        })
    }
}

pub fn snapshot_json(
    updated_at: u64,
    providers: &[ProviderStatus],
    harnesses: &[Value],
    running: u32,
    subagents: u32,
    allowlist: Value,
) -> Value {
    json!({
        "updatedAt": updated_at,
        "privacy": {
            "readsTokens": false,
            "usesUserToken": false,
            "message": PRIVACY_MESSAGE,
        },
        "allowlist": allowlist,
        "harnesses": harnesses,
        "providers": providers.iter().map(ProviderStatus::to_json).collect::<Vec<_>>(),
        "agents": {
            "running": running,
            "subagents": subagents,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::safe_quota_label;

    #[test]
    fn quota_labels_drop_markup() {
        assert_eq!(safe_quota_label("Weekly"), "Weekly");
        assert_eq!(safe_quota_label("<script>alert(1)</script>"), "scriptalert1script");
        assert_eq!(safe_quota_label("@@@"), "Quota");
    }
}
