use crate::{
    antigravity, codex, grok, muse, pi,
    detect::installed_harnesses,
    model::ProviderStatus,
    paths::Roots,
};

/// Quota adapters never open credential files. Official provider CLIs may be used.
pub trait QuotaAdapter {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn snapshot(&self, roots: &Roots, now: u64) -> ProviderStatus;
}

pub struct CodexAdapter;

impl QuotaAdapter for CodexAdapter {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn name(&self) -> &'static str {
        "Codex"
    }

    fn snapshot(&self, roots: &Roots, now: u64) -> ProviderStatus {
        codex::snapshot(roots, now)
    }
}

pub struct DisconnectedAdapter {
    id: &'static str,
    name: &'static str,
}

impl DisconnectedAdapter {
    pub const fn new(id: &'static str, name: &'static str) -> Self {
        Self { id, name }
    }
}

impl QuotaAdapter for DisconnectedAdapter {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn snapshot(&self, _roots: &Roots, _now: u64) -> ProviderStatus {
        ProviderStatus::disconnected(self.id, self.name)
    }
}

/// Connected local adapter: reads only local files and never invents quota.
pub struct LocalQuotaAdapter {
    id: &'static str,
    name: &'static str,
}

impl LocalQuotaAdapter {
    pub const fn new(id: &'static str, name: &'static str) -> Self {
        Self { id, name }
    }
}

impl QuotaAdapter for LocalQuotaAdapter {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn snapshot(&self, roots: &Roots, now: u64) -> ProviderStatus {
        if self.id == "glm" {
            return crate::glm::snapshot(roots, now);
        }
        ProviderStatus::connected_without_quota(self.id, self.name)
    }
}

pub struct GrokAdapter;

impl QuotaAdapter for GrokAdapter {
    fn id(&self) -> &'static str {
        "grok"
    }

    fn name(&self) -> &'static str {
        "Grok"
    }

    fn snapshot(&self, roots: &Roots, now: u64) -> ProviderStatus {
        grok::snapshot(roots, now)
    }
}

pub struct AntigravityAdapter;

impl QuotaAdapter for AntigravityAdapter {
    fn id(&self) -> &'static str {
        "antigravity"
    }

    fn name(&self) -> &'static str {
        "Antigravity"
    }

    fn snapshot(&self, roots: &Roots, now: u64) -> ProviderStatus {
        antigravity::snapshot(roots, now)
    }
}

pub struct MuseAdapter;

impl QuotaAdapter for MuseAdapter {
    fn id(&self) -> &'static str {
        "muse"
    }

    fn name(&self) -> &'static str {
        "Muse"
    }

    fn snapshot(&self, roots: &Roots, now: u64) -> ProviderStatus {
        muse::snapshot(roots, now)
    }
}

pub struct PiAdapter;

impl QuotaAdapter for PiAdapter {
    fn id(&self) -> &'static str {
        "pi"
    }

    fn name(&self) -> &'static str {
        "Pi"
    }

    fn snapshot(&self, roots: &Roots, now: u64) -> ProviderStatus {
        pi::snapshot(roots, now)
    }
}

pub fn adapters() -> Vec<Box<dyn QuotaAdapter>> {
    adapters_for(
        &crate::connections::Connections::load(std::path::PathBuf::from(
            "/nonexistent-connections.json",
        )),
        &Roots::blank("/nonexistent-agentboard"),
    )
}

pub fn adapters_for(
    connections: &crate::connections::Connections,
    roots: &Roots,
) -> Vec<Box<dyn QuotaAdapter>> {
    let mut seen = Vec::new();
    let mut adapters: Vec<Box<dyn QuotaAdapter>> = Vec::new();
    for spec in installed_harnesses(roots) {
        let Some(id) = spec.provider_id else {
            continue;
        };
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        adapters.push(adapter_for(id, spec.provider_name.unwrap_or(id), connections));
    }
    adapters
}

fn adapter_for(
    id: &'static str,
    name: &'static str,
    connections: &crate::connections::Connections,
) -> Box<dyn QuotaAdapter> {
    if id == "codex" {
        if connections.is_connected("codex") {
            return Box::new(CodexAdapter);
        }
        return Box::new(DisconnectedAdapter::new("codex", "Codex"));
    }
    if !connections.is_connected(id) {
        return Box::new(DisconnectedAdapter::new(id, name));
    }
    match id {
        "grok" => Box::new(GrokAdapter),
        "antigravity" => Box::new(AntigravityAdapter),
        "muse" => Box::new(MuseAdapter),
        "pi" => Box::new(PiAdapter),
        _ => Box::new(LocalQuotaAdapter::new(id, name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Roots;

    #[test]
    fn disconnected_adapters_do_not_invent_quota() {
        let dir = std::env::temp_dir().join("agentboard-adapters-disconnected");
        let _ = std::fs::create_dir_all(dir.join("grok"));
        let roots = Roots::blank(&dir);
        let connections = crate::connections::Connections::load(dir.join("connections.json"));
        for adapter in adapters_for(&connections, &roots) {
            if adapter.id() == "codex" {
                continue;
            }
            let status = adapter.snapshot(&roots, 1_800_000_000);
            assert!(status.windows.is_empty());
            assert_eq!(status.fetched_at, 0);
        }
    }
}
