use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// Local filesystem roots used by collectors. Auth files are never opened.
#[derive(Clone, Debug)]
pub struct Roots {
    pub home: PathBuf,
    pub proc_root: PathBuf,
    pub codex_home: PathBuf,
    pub grok_home: PathBuf,
    pub zcode_home: PathBuf,
    pub antigravity_home: PathBuf,
    pub connections_path: PathBuf,
    pub grok_bin: PathBuf,
    pub agy_bin: PathBuf,
    pub muse_bin: PathBuf,
    pub pi_bin: PathBuf,
    /// When false, detection ignores PATH and only looks at this Roots tree.
    pub scan_path: bool,
}

impl Roots {
    pub fn from_env() -> Self {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        Self {
            proc_root: env::var_os("AGENTBOARD_PROC")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/proc")),
            codex_home: env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".codex")),
            grok_home: env::var_os("GROK_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".grok")),
            zcode_home: env::var_os("ZCODE_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".zcode")),
            antigravity_home: env::var_os("ANTIGRAVITY_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".gemini").join("antigravity")),
            connections_path: env::var_os("AGENTBOARD_STATE")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    home.join(".local")
                        .join("share")
                        .join("agentboard")
                        .join("connections.json")
                }),
            grok_bin: env::var_os("AGENTBOARD_GROK")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("grok")),
            agy_bin: env::var_os("AGENTBOARD_AGY")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("agy")),
            muse_bin: env::var_os("AGENTBOARD_MUSE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("muse")),
            pi_bin: env::var_os("AGENTBOARD_PI")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("pi")),
            scan_path: true,
            home,
        }
    }

    /// Test roots never point at host CLIs, so unit tests cannot call real usage commands.
    pub fn blank(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        Self {
            proc_root: dir.join("proc"),
            codex_home: dir.join("codex"),
            grok_home: dir.join("grok"),
            zcode_home: dir.join("zcode"),
            antigravity_home: dir.join("antigravity"),
            connections_path: dir.join("connections.json"),
            grok_bin: dir.join("missing-grok"),
            agy_bin: dir.join("missing-agy"),
            muse_bin: dir.join("missing-muse"),
            pi_bin: dir.join("missing-pi"),
            scan_path: false,
            home: dir,
        }
    }

    pub fn claude_home(&self) -> PathBuf {
        env::var_os("CLAUDE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join(".claude"))
    }

    pub fn cursor_home(&self) -> PathBuf {
        env::var_os("CURSOR_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join(".cursor"))
    }

    pub fn opencode_home(&self) -> PathBuf {
        env::var_os("OPENCODE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join(".local").join("share").join("opencode"))
    }

    pub fn codex_sessions(&self) -> PathBuf {
        self.codex_home.join("sessions")
    }

    pub fn path_bin(&self, name: &str) -> bool {
        self.scan_path && bin_available(Path::new(name))
    }
}

pub fn bin_available(bin: &Path) -> bool {
    if bin.as_os_str().is_empty() {
        return false;
    }
    if bin.components().count() > 1 || bin.is_absolute() {
        return bin.is_file();
    }
    which(bin.as_os_str()).is_some()
}

pub fn which(name: &OsStr) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn is_symlink(path: &Path) -> bool {
    path.symlink_metadata()
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
