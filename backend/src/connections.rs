use crate::model::PROVIDER_IDS;
use serde_json::{json, Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Local on/off state for provider adapters. No tokens or remote APIs.
#[derive(Clone, Debug)]
pub struct Connections {
    path: PathBuf,
    flags: Map<String, Value>,
}

impl Connections {
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let flags = read_flags(&path);
        Self { path, flags }
    }

    pub fn is_connected(&self, id: &str) -> bool {
        self.flags
            .get(id)
            .and_then(Value::as_bool)
            .unwrap_or(id == "codex")
    }

    pub fn set_connected(&mut self, id: &str, connected: bool) -> Result<(), String> {
        if !PROVIDER_IDS.contains(&id) {
            return Err(format!("unknown provider: {id}"));
        }
        self.flags.insert(id.to_string(), json!(connected));
        write_flags(&self.path, &self.flags)
    }

    pub fn to_json(&self) -> Value {
        self.to_json_for(&PROVIDER_IDS)
    }

    pub fn to_json_for(&self, ids: &[&str]) -> Value {
        let mut providers = Map::new();
        for id in ids {
            providers.insert((*id).to_string(), json!(self.is_connected(id)));
        }
        json!({ "providers": providers })
    }
}

fn default_flags() -> Map<String, Value> {
    let mut flags = Map::new();
    for id in PROVIDER_IDS {
        flags.insert(id.to_string(), json!(id == "codex"));
    }
    flags
}

fn read_flags(path: &Path) -> Map<String, Value> {
    let mut flags = default_flags();
    let Ok(text) = fs::read_to_string(path) else {
        return flags;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return flags;
    };
    let Some(providers) = value.get("providers").and_then(Value::as_object) else {
        return flags;
    };
    for id in PROVIDER_IDS {
        if let Some(connected) = providers.get(id).and_then(Value::as_bool) {
            flags.insert(id.to_string(), json!(connected));
        }
    }
    flags
}

fn write_flags(path: &Path, flags: &Map<String, Value>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let body = serde_json::to_string_pretty(&json!({ "providers": flags }))
        .map_err(|error| error.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, body).map_err(|error| error.to_string())?;
    fs::rename(&tmp, path).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Connections;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn temp_path() -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("agentboard-conn-{nanos}/connections.json"))
    }

    #[test]
    fn defaults_connect_only_codex() {
        let path = temp_path();
        let connections = Connections::load(&path);
        assert!(connections.is_connected("codex"));
        assert!(!connections.is_connected("grok"));
        assert!(!connections.is_connected("antigravity"));
        assert!(!connections.is_connected("glm"));
    }

    #[test]
    fn connect_and_disconnect_persist_locally() {
        let path = temp_path();
        let mut connections = Connections::load(&path);
        connections.set_connected("grok", true).unwrap();
        let reloaded = Connections::load(&path);
        assert!(reloaded.is_connected("grok"));
        let mut reloaded = reloaded;
        reloaded.set_connected("grok", false).unwrap();
        assert!(!Connections::load(&path).is_connected("grok"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn rejects_unknown_provider() {
        let path = temp_path();
        let mut connections = Connections::load(&path);
        assert!(connections.set_connected("other", true).is_err());
    }
}
