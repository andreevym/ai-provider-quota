use crate::{
    connections::Connections,
    detect::installed_harnesses,
    model::PROVIDER_IDS,
    paths::Roots,
    snapshot::collect,
};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
};

const INDEX_HTML: &str = include_str!("../../web/index.html");
const ACTION_HEADER: &str = "x-agentboard";

pub fn bind_allowed(addr: &str) -> bool {
    if std::env::var("AGENTBOARD_BIND_PUBLIC").ok().as_deref() == Some("1") {
        return true;
    }
    let host = bind_host(addr);
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

fn bind_host(addr: &str) -> &str {
    if let Some(rest) = addr.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(addr);
    }
    addr.rsplit_once(':').map(|(host, _)| host).unwrap_or(addr)
}

pub fn serve(addr: &str, roots: Roots) -> std::io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    eprintln!("agentboard listening on http://{addr}");
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        let roots = roots.clone();
        thread::spawn(move || serve_client(stream, &roots));
    }
    Ok(())
}

pub fn serve_client(mut stream: TcpStream, roots: &Roots) {
    let Some(text) = read_http_request(&mut stream) else {
        return;
    };
    let mut parts = text.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_path = parts.next().unwrap_or("/");
    let path = raw_path.split('?').next().unwrap_or("/");
    if !host_allowed(header_value(&text, "host")) {
        write_json(&mut stream, "403 Forbidden", br#"{"error":"host not allowed"}"#);
        return;
    }
    match (method, path) {
        ("GET", "/" | "/index.html") => {
            write_response(&mut stream, "200 OK", "text/html; charset=utf-8", INDEX_HTML.as_bytes())
        }
        ("GET", "/health") => write_json(&mut stream, "200 OK", br#"{"ok":true}"#),
        ("GET", "/api/status" | "/status") => {
            let body = collect(roots).to_string();
            write_json(&mut stream, "200 OK", body.as_bytes());
        }
        ("GET", "/api/board") => {
            let sources = crate::sources::Sources::load(&roots.connections_path);
            let body = crate::sources::board(collect(roots), sources.list()).to_string();
            write_json(&mut stream, "200 OK", body.as_bytes());
        }
        ("GET", "/api/sources") => {
            let sources = crate::sources::Sources::load(&roots.connections_path);
            let body = serde_json::json!({
                "sources": sources.list().iter().map(|source| serde_json::json!({
                    "id": source.id,
                    "name": source.name,
                    "host": source.host,
                    "port": source.port,
                })).collect::<Vec<_>>(),
            })
            .to_string();
            write_json(&mut stream, "200 OK", body.as_bytes());
        }
        ("GET", "/api/allowlist") => {
            let body = serde_json::json!({
                "privacy": {
                    "readsTokens": false,
                    "usesUserToken": false,
                    "message": crate::model::PRIVACY_MESSAGE,
                },
                "allowlist": crate::allowlist::allowlist_json_for(Some(roots)),
                "restrict": "Set AGENTBOARD_ALLOW to a comma-separated list of harness or command ids.",
            })
            .to_string();
            write_json(&mut stream, "200 OK", body.as_bytes());
        }
        ("GET", "/api/providers") => {
            let connections = Connections::load(&roots.connections_path);
            let ids = installed_provider_ids(roots);
            let body = connections.to_json_for(&ids).to_string();
            write_json(&mut stream, "200 OK", body.as_bytes());
        }
        ("POST", path) => {
            if header_value(&text, ACTION_HEADER) != Some("1") {
                write_json(
                    &mut stream,
                    "403 Forbidden",
                    br#"{"error":"missing action header"}"#,
                );
                return;
            }
            if path == "/api/sources/check" || path == "/api/sources" || path.starts_with("/api/sources/") {
                apply_source_action(&mut stream, roots, path, request_body(&text), local_request_port(&text));
                return;
            }
            match parse_provider_action(path) {
                Some((id, connected)) => apply_connection(&mut stream, roots, id, connected),
                None => write_json(&mut stream, "404 Not Found", br#"{"error":"not found"}"#),
            }
        }
        ("GET", _) => write_json(&mut stream, "404 Not Found", br#"{"error":"not found"}"#),
        _ => write_json(
            &mut stream,
            "405 Method Not Allowed",
            br#"{"error":"method not allowed"}"#,
        ),
    }
}

fn installed_provider_ids(roots: &Roots) -> Vec<&'static str> {
    let mut ids = Vec::new();
    for spec in installed_harnesses(roots) {
        if let Some(id) = spec.provider_id
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    ids
}

fn parse_provider_action(path: &str) -> Option<(&str, bool)> {
    let rest = path.strip_prefix("/api/providers/")?;
    let (id, connected) = if let Some(id) = rest.strip_suffix("/connect") {
        (id, true)
    } else if let Some(id) = rest.strip_suffix("/disconnect") {
        (id, false)
    } else {
        return None;
    };
    if id.is_empty() || id.contains('/') {
        return None;
    }
    Some((id, connected))
}

fn apply_connection(stream: &mut TcpStream, roots: &Roots, id: &str, connected: bool) {
    if !PROVIDER_IDS.contains(&id) || !installed_provider_ids(roots).contains(&id) {
        write_json(stream, "404 Not Found", br#"{"error":"unknown provider"}"#);
        return;
    }
    let mut connections = Connections::load(&roots.connections_path);
    match connections.set_connected(id, connected) {
        Ok(()) => {
            let body = collect(roots).to_string();
            write_json(stream, "200 OK", body.as_bytes());
        }
        Err(error) => {
            let body = format!(
                r#"{{"error":{}}}"#,
                serde_json::to_string(&error).unwrap_or_else(|_| "\"write failed\"".into())
            );
            write_json(stream, "500 Internal Server Error", body.as_bytes());
        }
    }
}

fn read_http_request(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > 16_384 {
            break;
        }
        let text = String::from_utf8_lossy(&buf);
        let Some(header_end) = text.find("\r\n\r\n") else {
            continue;
        };
        let body_len = header_value(&text, "content-length")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0);
        if buf.len() >= header_end + 4 + body_len {
            break;
        }
    }
    if buf.is_empty() {
        None
    } else {
        Some(String::from_utf8_lossy(&buf).into_owned())
    }
}

fn request_body(request: &str) -> &str {
    request.split("\r\n\r\n").nth(1).unwrap_or("")
}

fn local_request_port(request: &str) -> Option<u16> {
    let host = header_value(request, "host")?;
    host.rsplit_once(':').and_then(|(_, port)| port.parse().ok())
}

fn same_local_source(host: &str, port: u16, local_port: Option<u16>) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1") && local_port == Some(port)
}

fn apply_source_action(stream: &mut TcpStream, roots: &Roots, path: &str, body: &str, local_port: Option<u16>) {
    if path == "/api/sources/check" {
        match crate::sources::parse_source_body(body) {
            Ok((_name, host, port)) if same_local_source(&host, port, local_port) => {
                write_source_error(stream, "this address is the first source");
            }
            Ok((_name, host, port)) => match crate::sources::fetch_status(&host, port) {
                Ok(status) if crate::sources::status_matches(&status) => {
                    write_json(stream, "200 OK", br#"{"ok":true}"#);
                }
                Ok(_) => write_json(
                    stream,
                    "422 Unprocessable Entity",
                    br#"{"ok":false,"error":"The address answered, but the reply is not Agentboard status."}"#,
                ),
                Err(error) => write_source_error(stream, &error),
            },
            Err(error) => write_source_error(stream, &error),
        }
        return;
    }

    let mut sources = crate::sources::Sources::load(&roots.connections_path);
    let result = if path == "/api/sources" {
        crate::sources::parse_source_body(body).and_then(|(name, host, port)| {
            if same_local_source(&host, port, local_port) {
                return Err("this address is the first source".into());
            }
            let status = crate::sources::fetch_status(&host, port)?;
            if !crate::sources::status_matches(&status) {
                return Err("The address answered, but the reply is not Agentboard status.".into());
            }
            sources.add(&name, &host, port).map(|_| ())
        })
    } else if let Some(id) = path
        .strip_prefix("/api/sources/")
        .and_then(|rest| rest.strip_suffix("/remove"))
    {
        sources.remove(id)
    } else if let Some(id) = path
        .strip_prefix("/api/sources/")
        .and_then(|rest| rest.strip_suffix("/update"))
    {
        crate::sources::parse_source_body(body).and_then(|(name, host, port)| {
            if same_local_source(&host, port, local_port) {
                return Err("this address is the first source".into());
            }
            let status = crate::sources::fetch_status(&host, port)?;
            if !crate::sources::status_matches(&status) {
                return Err("The address answered, but the reply is not Agentboard status.".into());
            }
            sources.update(id, &name, &host, port).map(|_| ())
        })
    } else {
        Err("not found".into())
    };

    match result {
        Ok(()) => {
            let sources = crate::sources::Sources::load(&roots.connections_path);
            let body = crate::sources::board(collect(roots), sources.list()).to_string();
            write_json(stream, "200 OK", body.as_bytes());
        }
        Err(error) if error == "not found" || error == "unknown source" => {
            write_json(stream, "404 Not Found", br#"{"error":"not found"}"#);
        }
        Err(error) => write_source_error(stream, &error),
    }
}

fn write_source_error(stream: &mut TcpStream, error: &str) {
    let body = serde_json::json!({"ok": false, "error": error}).to_string();
    write_json(stream, "422 Unprocessable Entity", body.as_bytes());
}

fn header_value<'a>(request: &'a str, name: &str) -> Option<&'a str> {
    for line in request.lines().skip(1) {
        if line.is_empty() {
            break;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.eq_ignore_ascii_case(name) {
            return Some(value.trim());
        }
    }
    None
}

fn host_allowed(host: Option<&str>) -> bool {
    let Some(host) = host else {
        return false;
    };
    let host = host.trim();
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or(host)
    } else {
        host.rsplit_once(':').map(|(name, _)| name).unwrap_or(host)
    };
    matches!(name, "127.0.0.1" | "localhost" | "::1")
}

fn write_json(stream: &mut TcpStream, code: &str, body: &[u8]) {
    write_response(stream, code, "application/json", body);
}

fn write_response(stream: &mut TcpStream, code: &str, content_type: &str, body: &[u8]) {
    let _ = write!(
        stream,
        "HTTP/1.1 {code}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; img-src 'self'\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(body);
}

#[cfg(test)]
mod tests {
    use super::serve;
    use crate::paths::Roots;
    use std::{
        fs,
        io::{Read, Write},
        net::TcpStream,
        path::PathBuf,
        thread,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn public_bind_is_rejected_unless_explicitly_allowed() {
        assert!(super::bind_allowed("127.0.0.1:38741"));
        assert!(super::bind_allowed("localhost:38741"));
        assert!(!super::bind_allowed("0.0.0.0:38741"));
        assert!(!super::bind_allowed("192.0.2.1:38741"));
    }

    fn temp_roots() -> (PathBuf, Roots) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("agentboard-http-{nanos}"));
        fs::create_dir_all(dir.join("codex/sessions")).unwrap();
        fs::create_dir_all(dir.join("grok")).unwrap();
        let roots = Roots::blank(&dir);
        (dir, roots)
    }

    fn start_server(roots: Roots) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let bind = addr.to_string();
        thread::spawn(move || {
            let _ = serve(&bind, roots);
        });
        thread::sleep(Duration::from_millis(50));
        addr.to_string()
    }

    #[test]
    fn health_status_and_web_endpoints_return_local_data() {
        let (dir, roots) = temp_roots();
        let addr = start_server(roots);

        let health = http_request(&addr, "GET", "/health");
        assert!(health.contains("200 OK"));
        assert!(health.contains("{\"ok\":true}"));

        let page = http_request(&addr, "GET", "/");
        assert!(page.contains("200 OK"));
        assert!(page.contains("does not read or use your provider tokens"));

        let status = http_request(&addr, "GET", "/api/status");
        assert!(status.contains("200 OK"));
        assert!(status.contains("\"id\":\"codex\""));
        assert!(status.contains("\"id\":\"grok\""));
        assert!(status.contains("Provider quota not connected"));
        assert!(status.contains("\"readsTokens\":false"));
        assert!(!status.contains("\"remaining\":0"));
        assert!(!status.contains("\"id\":\"muse\""));
        assert!(!status.contains("\"bin\":\"muse\""));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn connect_and_disconnect_are_local_and_do_not_invent_quota() {
        let (dir, roots) = temp_roots();
        let connections_path = roots.connections_path.clone();
        let addr = start_server(roots);

        let providers = http_request(&addr, "GET", "/api/providers");
        assert!(providers.contains("200 OK"));
        assert!(providers.contains("\"codex\":true"));
        assert!(providers.contains("\"grok\":false"));
        assert!(!providers.contains("\"muse\""));

        let blocked = http_request(&addr, "POST", "/api/providers/grok/connect");
        assert!(blocked.contains("403 Forbidden"));

        let connected = http_action(&addr, "POST", "/api/providers/grok/connect");
        assert!(connected.contains("200 OK"));
        assert!(connected.contains("\"id\":\"grok\""));
        assert!(connected.contains("\"connected\":true"));
        assert!(connected.contains("No local quota data"));
        assert!(!connected.contains("\"remaining\":"));
        assert!(connections_path.is_file());

        let after = http_request(&addr, "GET", "/api/providers");
        assert!(after.contains("\"grok\":true"));

        let disconnected = http_action(&addr, "POST", "/api/providers/grok/disconnect");
        assert!(disconnected.contains("200 OK"));
        assert!(disconnected.contains("Provider quota not connected"));
        assert!(disconnected.contains("\"connected\":false"));

        let unknown = http_action(&addr, "POST", "/api/providers/other/connect");
        assert!(unknown.contains("404 Not Found"));
        let missing = http_action(&addr, "POST", "/api/providers/muse/connect");
        assert!(missing.contains("404 Not Found"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn source_check_does_not_save_and_board_keeps_offline_sources_empty() {
        let (dir, roots) = temp_roots();
        let addr = start_server(roots);
        let (remote_dir, remote_roots) = temp_roots();
        let remote = start_server(remote_roots);
        let remote_port = remote.rsplit_once(':').unwrap().1;

        let blocked = http_request(&addr, "POST", "/api/sources/check");
        assert!(blocked.contains("403 Forbidden"));

        let checked = http_json(
            &addr,
            "/api/sources/check",
            &format!(r#"{{"name":"lab","host":"127.0.0.1","port":{remote_port}}}"#),
        );
        assert!(checked.contains("200 OK"), "{checked}");
        assert!(checked.contains("\"ok\":true"));
        let listed = http_request(&addr, "GET", "/api/sources");
        assert!(listed.contains("\"sources\":[]"));

        let saved = http_json(
            &addr,
            "/api/sources",
            &format!(r#"{{"name":"lab","host":"127.0.0.1","port":{remote_port}}}"#),
        );
        assert!(saved.contains("200 OK"), "{saved}");
        assert!(saved.contains("\"name\":\"lab\""));
        assert!(saved.contains("\"status\":\"online\""));

        let missing = http_json(
            &addr,
            "/api/sources",
            r#"{"name":"down","host":"127.0.0.1","port":1}"#,
        );
        assert!(missing.contains("422"), "{missing}");
        let board = http_request(&addr, "GET", "/api/board");
        assert!(board.contains("\"id\":\"local\""));
        assert!(board.contains("\"name\":\"lab\""));
        assert!(!board.contains("\"name\":\"down\""));
        assert!(!board.contains("\"remaining\":0"));
        let saved_json: serde_json::Value = serde_json::from_str(saved.split("\r\n\r\n").nth(1).unwrap_or("{}")).unwrap();
        let lab_id = saved_json["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|source| source["name"] == "lab")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let removed = http_json(&addr, &format!("/api/sources/{lab_id}/remove"), "{}");
        assert!(removed.contains("200 OK"), "{removed}");
        let listed_after = http_request(&addr, "GET", "/api/sources");
        assert!(listed_after.contains("\"sources\":[]"), "{listed_after}");
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(remote_dir);
    }

    fn http_request(addr: &str, method: &str, path: &str) -> String {
        http_send(addr, method, path, false)
    }

    fn http_json(addr: &str, path: &str, body: &str) -> String {
        let mut last = String::new();
        for _ in 0..20 {
            if let Ok(mut stream) = TcpStream::connect(addr) {
                let _ = write!(
                    stream,
                    "POST {path} HTTP/1.1\r\nHost: localhost\r\nX-Agentboard: 1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let mut buf = String::new();
                let _ = stream.read_to_string(&mut buf);
                if !buf.is_empty() {
                    return buf;
                }
                last = buf;
            }
            thread::sleep(Duration::from_millis(25));
        }
        last
    }

    fn http_action(addr: &str, method: &str, path: &str) -> String {
        http_send(addr, method, path, true)
    }

    fn http_send(addr: &str, method: &str, path: &str, action: bool) -> String {
        let mut last = String::new();
        let extra = if action { "X-Agentboard: 1\r\n" } else { "" };
        for _ in 0..20 {
            if let Ok(mut stream) = TcpStream::connect(addr) {
                let _ = write!(
                    stream,
                    "{method} {path} HTTP/1.1\r\nHost: localhost\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let mut buf = String::new();
                let _ = stream.read_to_string(&mut buf);
                if !buf.is_empty() {
                    return buf;
                }
                last = buf;
            }
            thread::sleep(Duration::from_millis(25));
        }
        last
    }
}
