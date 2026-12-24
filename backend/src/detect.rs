use crate::{
    allowlist::id_enabled,
    paths::{bin_available, Roots},
};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug)]
pub struct HarnessSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub provider_id: Option<&'static str>,
    pub provider_name: Option<&'static str>,
}

pub const HARNESSES: &[HarnessSpec] = &[
    HarnessSpec {
        id: "codex",
        name: "Codex",
        provider_id: Some("codex"),
        provider_name: Some("Codex"),
    },
    HarnessSpec {
        id: "grok",
        name: "Grok",
        provider_id: Some("grok"),
        provider_name: Some("Grok"),
    },
    HarnessSpec {
        id: "antigravity",
        name: "Antigravity",
        provider_id: Some("antigravity"),
        provider_name: Some("Antigravity"),
    },
    HarnessSpec {
        id: "zcode",
        name: "ZCode",
        provider_id: Some("glm"),
        provider_name: Some("GLM"),
    },
    HarnessSpec {
        id: "claude",
        name: "Claude Code",
        provider_id: Some("claude"),
        provider_name: Some("Claude"),
    },
    HarnessSpec {
        id: "cursor",
        name: "Cursor Agent",
        provider_id: Some("cursor"),
        provider_name: Some("Cursor"),
    },
    HarnessSpec {
        id: "opencode",
        name: "OpenCode",
        provider_id: None,
        provider_name: None,
    },
    HarnessSpec {
        id: "muse",
        name: "Muse",
        provider_id: Some("muse"),
        provider_name: Some("Muse"),
    },
    HarnessSpec {
        id: "pi",
        name: "Pi",
        provider_id: Some("pi"),
        provider_name: Some("Pi"),
    },
    HarnessSpec {
        id: "cline",
        name: "Cline",
        provider_id: None,
        provider_name: None,
    },
    HarnessSpec {
        id: "continue",
        name: "Continue",
        provider_id: None,
        provider_name: None,
    },
    HarnessSpec {
        id: "dsh",
        name: "DeepSeek",
        provider_id: None,
        provider_name: None,
    },
];

pub fn installed_harnesses(roots: &Roots) -> Vec<HarnessSpec> {
    HARNESSES
        .iter()
        .copied()
        .filter(|spec| id_enabled(spec.id) && harness_present(roots, spec.id))
        .collect()
}

pub fn harness_present(roots: &Roots, id: &str) -> bool {
    match id {
        "codex" => roots.path_bin("codex") || roots.codex_sessions().is_dir(),
        "grok" => bin_available(&roots.grok_bin) || roots.path_bin("grok") || roots.grok_home.is_dir(),
        "antigravity" => {
            bin_available(&roots.agy_bin) || roots.path_bin("agy") || roots.antigravity_home.is_dir()
        }
        "zcode" => roots.path_bin("zcode") || roots.zcode_home.is_dir(),
        "claude" => roots.path_bin("claude") || roots.claude_home().is_dir(),
        "cursor" => cursor_bin(roots).is_some() || roots.cursor_home().is_dir(),
        "opencode" => roots.path_bin("opencode") || roots.opencode_home().is_dir(),
        "muse" => bin_available(&roots.muse_bin) || roots.path_bin("muse"),
        "pi" => bin_available(&roots.pi_bin) || roots.path_bin("pi"),
        "cline" => roots.path_bin("cline"),
        "continue" => roots.path_bin("cn"),
        "dsh" => roots.path_bin("dsh"),
        _ => false,
    }
}

/// PATH `cursor-agent` on some machines is Grok. Prefer the real Cursor install tree.
pub fn cursor_bin(roots: &Roots) -> Option<PathBuf> {
    let versions = roots
        .home
        .join(".local")
        .join("share")
        .join("cursor-agent")
        .join("versions");
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(versions) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("cursor-agent");
            if candidate.is_file() {
                found.push(candidate);
            }
        }
    }
    found.sort();
    if let Some(path) = found.pop() {
        return Some(path);
    }
    if !roots.scan_path {
        return None;
    }
    let path_bin = crate::paths::which(std::ffi::OsStr::new("cursor-agent"))?;
    let resolved = std::fs::canonicalize(&path_bin).unwrap_or(path_bin);
    let text = resolved.to_string_lossy();
    if text.contains("agent-host") || text.contains("/.grok/") {
        None
    } else {
        Some(resolved)
    }
}
