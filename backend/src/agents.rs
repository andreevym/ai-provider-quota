use crate::{
    codex::{recent_rollouts, session_kind},
    jsonl::read_first_json,
    paths::{is_symlink, Roots},
};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

const LIVE_WINDOW_SECS: u64 = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgentCount {
    pub agents: u32,
    pub subagents: u32,
}

pub fn count_all(roots: &Roots, now: u64) -> [AgentCount; 4] {
    [
        count_codex(roots, now),
        count_grok(roots),
        count_antigravity(roots, now),
        count_glm(roots, now),
    ]
}

pub fn count_named(roots: &Roots, now: u64, id: &str) -> AgentCount {
    match id {
        "codex" => count_codex(roots, now),
        "grok" => count_grok(roots),
        "antigravity" => count_antigravity(roots, now),
        "zcode" => count_glm(roots, now),
        "claude" => count_processes_only(roots, ProcessKind::Claude),
        "cursor" => count_processes_only(roots, ProcessKind::Cursor),
        "opencode" => count_processes_only(roots, ProcessKind::OpenCode),
        "muse" => count_processes_only(roots, ProcessKind::Muse),
        "pi" => count_processes_only(roots, ProcessKind::Pi),
        "cline" => count_processes_only(roots, ProcessKind::Cline),
        "continue" => count_processes_only(roots, ProcessKind::Continue),
        "dsh" => count_processes_only(roots, ProcessKind::Dsh),
        _ => AgentCount::default(),
    }
}

fn count_processes_only(roots: &Roots, kind: ProcessKind) -> AgentCount {
    AgentCount {
        agents: count_processes(&roots.proc_root, kind),
        subagents: 0,
    }
}

fn count_codex(roots: &Roots, now: u64) -> AgentCount {
    let mut agents = 0u32;
    let mut subagents = 0u32;
    for path in recent_rollouts(&roots.codex_sessions()) {
        if !recently_modified(&path, now) {
            continue;
        }
        match session_kind(&path) {
            Some("subagent") => subagents += 1,
            Some(_) => agents += 1,
            None => {}
        }
    }
    let processes = count_processes(&roots.proc_root, ProcessKind::Codex);
    AgentCount {
        agents: agents.max(processes),
        subagents,
    }
}

fn count_grok(roots: &Roots) -> AgentCount {
    let leases = roots.grok_home.join("agent-host").join("session-leases");
    let sessions = roots.grok_home.join("agent-host").join("sessions");
    let mut agents = 0u32;
    let mut subagents = 0u32;
    let Ok(entries) = fs::read_dir(&leases) else {
        return AgentCount {
            agents: count_processes(&roots.proc_root, ProcessKind::Grok),
            subagents: 0,
        };
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("lock") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Some(pid) = text.lines().next().map(str::trim) else {
            continue;
        };
        if !pid_alive(&roots.proc_root, pid) {
            continue;
        }
        let session_id = path.file_stem().and_then(|name| name.to_str()).unwrap_or("");
        if grok_is_subagent(&sessions.join(session_id).join("meta.json")) {
            subagents += 1;
        } else {
            agents += 1;
        }
    }
    if agents == 0 && subagents == 0 {
        agents = count_processes(&roots.proc_root, ProcessKind::Grok);
    }
    AgentCount { agents, subagents }
}

fn grok_is_subagent(meta_path: &Path) -> bool {
    let Some(meta) = read_json_file(meta_path) else {
        return false;
    };
    meta.get("parentSessionId").is_some()
        || meta.get("parent_session_id").is_some()
        || meta.get("origin").and_then(Value::as_str) == Some("subagent")
}

fn count_antigravity(roots: &Roots, now: u64) -> AgentCount {
    let processes = count_processes(&roots.proc_root, ProcessKind::Antigravity);
    let mut sessions = 0u32;
    let conversations = roots.antigravity_home.join("conversations");
    if let Ok(entries) = fs::read_dir(conversations) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("pb") && recently_modified(&path, now)
            {
                sessions += 1;
            }
        }
    }
    AgentCount {
        agents: processes.max(sessions),
        subagents: 0,
    }
}

fn count_glm(roots: &Roots, now: u64) -> AgentCount {
    let processes = count_processes(&roots.proc_root, ProcessKind::Glm);
    let mut agents = 0u32;
    let mut subagents = 0u32;
    let sessions = roots.zcode_home.join("v2").join("sessions");
    visit_glm_sessions(&sessions, now, &mut agents, &mut subagents);
    AgentCount {
        agents: agents.max(processes),
        subagents,
    }
}

fn visit_glm_sessions(root: &Path, now: u64, agents: &mut u32, subagents: &mut u32) {
    if is_symlink(root) || !root.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit_glm_sessions(&path, now, agents, subagents);
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.starts_with("sess_") || path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(data) = read_json_file(&path) else {
            continue;
        };
        let meta = data.get("meta").unwrap_or(&data);
        let status = meta.get("status").and_then(Value::as_str).unwrap_or("");
        let running = matches!(status, "running" | "in_progress" | "active" | "pending");
        if !running && !recently_modified(&path, now) {
            continue;
        }
        if !running {
            continue;
        }
        if meta.get("parentTaskId").is_some() || meta.get("parent_id").is_some() {
            *subagents += 1;
        } else {
            *agents += 1;
        }
    }
}

#[derive(Clone, Copy)]
enum ProcessKind {
    Codex,
    Grok,
    Antigravity,
    Glm,
    Claude,
    Cursor,
    OpenCode,
    Muse,
    Pi,
    Cline,
    Continue,
    Dsh,
}

fn count_processes(proc_root: &Path, kind: ProcessKind) -> u32 {
    let Ok(entries) = fs::read_dir(proc_root) else {
        return 0;
    };
    let mut seen = HashSet::new();
    for entry in entries.flatten() {
        let pid = entry.file_name();
        let Some(pid) = pid.to_str() else {
            continue;
        };
        if !pid.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let comm = fs::read_to_string(entry.path().join("comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        let cmdline = fs::read(entry.path().join("cmdline"))
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).replace('\0', " "))
            .unwrap_or_default();
        let exe = fs::read_link(entry.path().join("exe"))
            .ok()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        if process_matches(kind, &comm, &cmdline, &exe) {
            seen.insert(pid.to_string());
        }
    }
    seen.len() as u32
}

fn process_matches(kind: ProcessKind, comm: &str, cmdline: &str, exe: &str) -> bool {
    let comm_l = comm.to_ascii_lowercase();
    let cmd_l = cmdline.to_ascii_lowercase();
    let exe_l = exe.to_ascii_lowercase();
    match kind {
        ProcessKind::Codex => {
            (comm_l == "codex" || cmd_l.contains("/codex "))
                && !cmd_l.contains("app-server")
                && !comm_l.contains("code-mode")
                && !cmd_l.contains("code-mode")
        }
        ProcessKind::Grok => {
            comm_l == "grok"
                || exe_l.contains("/.grok/")
                || exe_l.contains("agent-host")
                || (cmd_l.contains("/.grok/") && cmd_l.contains("agent-host"))
        }
        ProcessKind::Antigravity => {
            (comm_l.contains("antigravity") || comm_l == "agy" || cmd_l.contains("/antigravity") || exe_l.ends_with("/agy"))
                && !cmd_l.contains("crashpad")
                && !comm_l.contains("crashpad")
        }
        ProcessKind::Glm => comm_l == "zcode" || cmd_l.contains("/zcode") || comm_l == "glm",
        ProcessKind::Claude => comm_l == "claude" || exe_l.contains("/claude"),
        ProcessKind::Cursor => {
            (exe_l.contains("/cursor-agent") || cmd_l.contains("/cursor-agent"))
                && !exe_l.contains("agent-host")
                && !exe_l.contains("/.grok/")
        }
        ProcessKind::OpenCode => comm_l == "opencode" || exe_l.contains("/opencode"),
        ProcessKind::Muse => comm_l == "muse" || exe_l.contains("/muse"),
        ProcessKind::Pi => comm_l == "pi" || exe_l.ends_with("/pi"),
        ProcessKind::Cline => comm_l == "cline" || exe_l.contains("/cline"),
        ProcessKind::Continue => comm_l == "cn" || exe_l.ends_with("/cn"),
        ProcessKind::Dsh => comm_l == "dsh" || exe_l.contains("/dsh"),
    }
}

fn pid_alive(proc_root: &Path, pid: &str) -> bool {
    pid.bytes().all(|b| b.is_ascii_digit()) && proc_root.join(pid).exists()
}

fn recently_modified(path: &Path, now: u64) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    let Ok(duration) = modified.duration_since(SystemTime::UNIX_EPOCH) else {
        return false;
    };
    now.saturating_sub(duration.as_secs()) <= LIVE_WINDOW_SECS
}

fn read_json_file(path: &Path) -> Option<Value> {
    if is_symlink(path) {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text)
        .ok()
        .or_else(|| read_first_json(path))
}

pub fn fixture_proc(root: &Path, pid: u32, comm: &str, cmdline: &str) -> PathBuf {
    let dir = root.join(pid.to_string());
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
    fs::write(dir.join("cmdline"), cmdline.replace(' ', "\0")).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Roots;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("agentboard-agents-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn counts_live_grok_lease_and_codex_subagent_rollout() {
        let dir = unique_temp_dir();
        let proc_root = dir.join("proc");
        fixture_proc(&proc_root, 42, "codex", "/usr/bin/codex");
        fixture_proc(&proc_root, 7, "codex", "/usr/bin/codex app-server --listen unix://");

        let grok_home = dir.join("grok");
        let leases = grok_home.join("agent-host/session-leases");
        fs::create_dir_all(&leases).unwrap();
        fs::create_dir_all(proc_root.join("99")).unwrap();
        fs::write(leases.join("session-a.lock"), "99\n/tmp/sock\n").unwrap();

        let now = crate::paths::now_unix();
        let day = dir.join("codex/sessions/2026/12/19");
        fs::create_dir_all(&day).unwrap();
        fs::write(
            day.join("rollout-user.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"thread_source\":\"user\",\"id\":\"u1\"}}\n",
        )
        .unwrap();
        fs::write(
            day.join("rollout-sub.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"thread_source\":\"subagent\",\"parent_thread_id\":\"u1\",\"id\":\"s1\"}}\n",
        )
        .unwrap();

        let mut roots = Roots::blank(&dir);
        roots.proc_root = proc_root;
        roots.grok_home = grok_home;
        let counts = count_all(&roots, now);
        assert_eq!(counts[0].agents, 1);
        assert_eq!(counts[0].subagents, 1);
        assert_eq!(counts[1].agents, 1);
        let _ = fs::remove_dir_all(dir);
    }
}
