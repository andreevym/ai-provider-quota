use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MAX_BODY: usize = 1_048_576;
const FETCH_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug)]
pub struct Sources {
    path: PathBuf,
    items: Vec<Source>,
}

impl Sources {
    pub fn load(connections_path: &Path) -> Self {
        let path = sources_path(connections_path);
        let items = read_sources(&path);
        Self { path, items }
    }

    pub fn list(&self) -> &[Source] {
        &self.items
    }

    pub fn add(&mut self, name: &str, host: &str, port: u16) -> Result<Source, String> {
        let mut source = checked_source(name, host, port, None)?;
        if self.items.iter().any(|item| item.host == source.host && item.port == source.port) {
            return Err("source already added".into());
        }
        source.id = new_id();
        self.items.push(source.clone());
        self.save()?;
        Ok(source)
    }

    pub fn update(&mut self, id: &str, name: &str, host: &str, port: u16) -> Result<Source, String> {
        if id == "local" {
            return Err("the first source is edited on this computer".into());
        }
        let source = checked_source(name, host, port, Some(id))?;
        if self
            .items
            .iter()
            .any(|item| item.id != id && item.host == source.host && item.port == source.port)
        {
            return Err("source already added".into());
        }
        let Some(existing) = self.items.iter_mut().find(|item| item.id == id) else {
            return Err("unknown source".into());
        };
        *existing = source.clone();
        self.save()?;
        Ok(source)
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        if id == "local" {
            return Err("the first source cannot be removed".into());
        }
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        if self.items.len() == before {
            return Err("unknown source".into());
        }
        self.save()
    }

    fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let body = json!({
            "sources": self.items.iter().map(source_json).collect::<Vec<_>>(),
        });
        fs::write(&self.path, body.to_string()).map_err(|error| error.to_string())
    }
}

pub fn sources_path(connections_path: &Path) -> PathBuf {
    connections_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("sources.json")
}

pub fn checked_source(name: &str, host: &str, port: u16, id: Option<&str>) -> Result<Source, String> {
    let name = name.trim();
    let host = host.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(|ch| ch.is_control()) {
        return Err("name is required".into());
    }
    if !valid_host(host) {
        return Err("host is not valid".into());
    }
    if port == 0 {
        return Err("port is not valid".into());
    }
    Ok(Source {
        id: id.unwrap_or("").to_string(),
        name: name.to_string(),
        host: host.to_string(),
        port,
    })
}

pub fn valid_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 || host.contains('/') || host.contains(' ') {
        return false;
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    host.chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
        && !host.starts_with('-')
        && !host.ends_with('-')
}

pub fn parse_source_body(body: &str) -> Result<(String, String, u16), String> {
    let value: Value = serde_json::from_str(body).map_err(|_| "source body is not JSON".to_string())?;
    let name = value.get("name").and_then(Value::as_str).unwrap_or("");
    let host = value.get("host").and_then(Value::as_str).unwrap_or("");
    let port = value
        .get("port")
        .and_then(Value::as_u64)
        .filter(|port| *port > 0 && *port <= u16::MAX as u64)
        .ok_or_else(|| "port is not valid".to_string())? as u16;
    let source = checked_source(name, host, port, None)?;
    Ok((source.name, source.host, source.port))
}

pub fn fetch_status(host: &str, port: u16) -> Result<Value, String> {
    match fetch_once(host, port) {
        Ok(value) => Ok(value),
        Err(error) if loopback(host) && Path::new("/.dockerenv").exists() => {
            fetch_once("host.docker.internal", port).map_err(|_| error)
        }
        Err(error) => Err(error),
    }
}

pub fn status_matches(value: &Value) -> bool {
    value.get("privacy").and_then(|privacy| privacy.get("readsTokens")) == Some(&Value::Bool(false))
        && value.get("privacy").and_then(|privacy| privacy.get("usesUserToken"))
            == Some(&Value::Bool(false))
        && value.get("providers").and_then(Value::as_array).is_some()
        && value.get("harnesses").and_then(Value::as_array).is_some()
}

pub fn remote_snapshot(source: &Source) -> Value {
    match fetch_status(&source.host, source.port) {
        Ok(status) if status_matches(&status) => json!({
            "id": source.id,
            "name": source.name,
            "host": source.host,
            "port": source.port,
            "local": false,
            "status": "online",
            "message": "",
            "agents": status.get("agents").cloned().unwrap_or_else(|| json!({"running": 0, "subagents": 0})),
            "providers": status.get("providers").cloned().unwrap_or_else(|| json!([])),
            "harnesses": status.get("harnesses").cloned().unwrap_or_else(|| json!([])),
            "updatedAt": status.get("updatedAt").cloned().unwrap_or(json!(0)),
        }),
        Ok(_) => offline_snapshot(source, "invalid", "The address answered, but the reply is not Agentboard status."),
        Err(_) => offline_snapshot(source, "offline", "This source did not answer."),
    }
}

pub fn board(local: Value, sources: &[Source]) -> Value {
    let mut snapshots = vec![local_snapshot(&local)];
    let handles = sources
        .iter()
        .cloned()
        .map(|source| thread::spawn(move || remote_snapshot(&source)))
        .collect::<Vec<_>>();
    for handle in handles {
        if let Ok(snapshot) = handle.join() {
            snapshots.push(snapshot);
        }
    }
    let mut running = 0u64;
    let mut subagents = 0u64;
    for snapshot in &snapshots {
        if snapshot.get("status").and_then(Value::as_str) != Some("online") {
            continue;
        }
        running += snapshot
            .pointer("/agents/running")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        subagents += snapshot
            .pointer("/agents/subagents")
            .and_then(Value::as_u64)
            .unwrap_or(0);
    }
    let mut board = local;
    if let Some(object) = board.as_object_mut() {
        object.insert("agents".into(), json!({"running": running, "subagents": subagents}));
        object.insert("sources".into(), Value::Array(snapshots));
    }
    board
}

fn local_snapshot(local: &Value) -> Value {
    json!({
        "id": "local",
        "name": "This computer",
        "local": true,
        "status": "online",
        "message": "",
        "agents": local.get("agents").cloned().unwrap_or_else(|| json!({"running": 0, "subagents": 0})),
        "providers": local.get("providers").cloned().unwrap_or_else(|| json!([])),
        "harnesses": local.get("harnesses").cloned().unwrap_or_else(|| json!([])),
        "updatedAt": local.get("updatedAt").cloned().unwrap_or(json!(0)),
    })
}

fn offline_snapshot(source: &Source, status: &str, message: &str) -> Value {
    json!({
        "id": source.id,
        "name": source.name,
        "host": source.host,
        "port": source.port,
        "local": false,
        "status": status,
        "message": message,
        "agents": {"running": 0, "subagents": 0},
        "providers": [],
        "harnesses": [],
        "updatedAt": 0,
    })
}

fn source_json(source: &Source) -> Value {
    json!({
        "id": source.id,
        "name": source.name,
        "host": source.host,
        "port": source.port,
    })
}

fn read_sources(path: &Path) -> Vec<Source> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    value
        .get("sources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_string();
            let name = item.get("name")?.as_str()?;
            let host = item.get("host")?.as_str()?;
            let port = item.get("port")?.as_u64()? as u16;
            let mut source = checked_source(name, host, port, Some(&id)).ok()?;
            source.id = id;
            Some(source)
        })
        .collect()
}

fn fetch_once(host: &str, port: u16) -> Result<Value, String> {
    let address = (host, port)
        .to_socket_addrs()
        .map_err(|_| "This source did not answer.".to_string())?
        .next()
        .ok_or_else(|| "This source did not answer.".to_string())?;
    let mut stream = TcpStream::connect_timeout(&address, FETCH_TIMEOUT)
        .map_err(|_| "This source did not answer.".to_string())?;
    stream
        .set_read_timeout(Some(FETCH_TIMEOUT))
        .map_err(|_| "This source did not answer.".to_string())?;
    stream
        .set_write_timeout(Some(FETCH_TIMEOUT))
        .map_err(|_| "This source did not answer.".to_string())?;
    let request = format!(
        "GET /api/status HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|_| "This source did not answer.".to_string())?;
    let mut body = Vec::new();
    stream
        .take((MAX_BODY + 1) as u64)
        .read_to_end(&mut body)
        .map_err(|_| "This source did not answer.".to_string())?;
    if body.len() > MAX_BODY {
        return Err("The address answered, but the reply is not Agentboard status.".into());
    }
    let text = String::from_utf8_lossy(&body);
    let (head, payload) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "The address answered, but the reply is not Agentboard status.".to_string())?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return Err("This source did not answer.".into());
    }
    serde_json::from_str(payload.trim())
        .map_err(|_| "The address answered, but the reply is not Agentboard status.".to_string())
}

fn loopback(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

pub fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("src-{nanos}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_hosts_that_are_not_addresses() {
        assert!(valid_host("127.0.0.1"));
        assert!(valid_host("dog-vm"));
        assert!(!valid_host("http://127.0.0.1"));
        assert!(!valid_host("127.0.0.1/api"));
        assert!(!valid_host(""));
    }

    #[test]
    fn check_body_requires_name_host_and_port() {
        let parsed = parse_source_body(r#"{"name":"dog-vm","host":"127.0.0.1","port":38742}"#).unwrap();
        assert_eq!(parsed, ("dog-vm".into(), "127.0.0.1".into(), 38742));
        assert!(parse_source_body(r#"{"name":"dog-vm","host":"127.0.0.1"}"#).is_err());
    }

    #[test]
    fn offline_source_stays_empty() {
        let source = Source {
            id: "src-1".into(),
            name: "dog-vm".into(),
            host: "127.0.0.1".into(),
            port: 1,
        };
        let snapshot = remote_snapshot(&source);
        assert_eq!(snapshot["status"], "offline");
        assert_eq!(snapshot["providers"], json!([]));
        assert_eq!(snapshot["agents"]["running"], 0);
    }
}
