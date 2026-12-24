use crate::{
    agents::{count_named, AgentCount},
    detect::{installed_harnesses, HarnessSpec},
    paths::Roots,
};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub struct HarnessStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub provider_id: Option<&'static str>,
    pub agents: u32,
    pub subagents: u32,
}

pub fn snapshot_harnesses(roots: &Roots, now: u64) -> Vec<HarnessStatus> {
    installed_harnesses(roots)
        .into_iter()
        .map(|spec| {
            let count = count_named(roots, now, spec.id);
            HarnessStatus {
                id: spec.id,
                name: spec.name,
                provider_id: spec.provider_id,
                agents: count.agents,
                subagents: count.subagents,
            }
        })
        .collect()
}

pub fn harness_json(harness: &HarnessStatus) -> Value {
    json!({
        "id": harness.id,
        "name": harness.name,
        "providerId": harness.provider_id,
        "agents": harness.agents,
        "subagents": harness.subagents,
    })
}

pub fn provider_for_harness(spec: HarnessSpec) -> Option<(&'static str, &'static str)> {
    Some((spec.provider_id?, spec.provider_name?))
}

pub fn count_for_provider(harnesses: &[HarnessStatus], provider_id: &str) -> AgentCount {
    let mut agents = 0;
    let mut subagents = 0;
    for harness in harnesses {
        if harness.provider_id == Some(provider_id) {
            agents += harness.agents;
            subagents += harness.subagents;
        }
    }
    AgentCount { agents, subagents }
}
