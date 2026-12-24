/// The only subprocesses agentboard may start. Tokens stay inside those CLIs.
pub const COMMANDS: &[AllowCommand] = &[
    AllowCommand {
        id: "grok",
        bin_name: "grok",
        args: &["usage", "--json"],
    },
    AllowCommand {
        id: "agy",
        bin_name: "agy",
        args: &["usage", "--json"],
    },
    AllowCommand {
        id: "muse",
        bin_name: "muse",
        args: &["usage", "--json"],
    },
    AllowCommand {
        id: "pi",
        bin_name: "pi",
        args: &["usage", "--format", "json"],
    },
];

#[derive(Clone, Copy, Debug)]
pub struct AllowCommand {
    pub id: &'static str,
    pub bin_name: &'static str,
    pub args: &'static [&'static str],
}

pub fn command_allowed(bin: &std::path::Path, args: &[&str]) -> bool {
    let name = bin
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    COMMANDS.iter().any(|command| {
        command_enabled(command) && command.args == args && bin_matches(bin, name, command)
    })
}

pub fn id_enabled(id: &str) -> bool {
    match std::env::var("AGENTBOARD_ALLOW") {
        Ok(value) if !value.trim().is_empty() => value.split(',').map(str::trim).any(|item| {
            item == id || alias_of(item) == Some(id) || alias_of(id) == Some(item)
        }),
        _ => true,
    }
}

pub fn allowlist_json() -> serde_json::Value {
    allowlist_json_for(None)
}

pub fn allowlist_json_for(roots: Option<&crate::paths::Roots>) -> serde_json::Value {
    serde_json::json!(COMMANDS
        .iter()
        .filter(|command| command_enabled(command) && command_installed(command, roots))
        .map(|command| serde_json::json!({
            "id": command.id,
            "bin": command.bin_name,
            "args": command.args,
        }))
        .collect::<Vec<_>>())
}

fn command_installed(command: &AllowCommand, roots: Option<&crate::paths::Roots>) -> bool {
    let Some(roots) = roots else {
        return true;
    };
    let configured = match command.id {
        "grok" => &roots.grok_bin,
        "agy" => &roots.agy_bin,
        "muse" => &roots.muse_bin,
        "pi" => &roots.pi_bin,
        _ => return false,
    };
    crate::paths::bin_available(configured) || roots.path_bin(command.bin_name)
}

fn command_enabled(command: &AllowCommand) -> bool {
    id_enabled(command.id) || alias_of(command.id).is_some_and(id_enabled)
}

fn bin_matches(bin: &std::path::Path, name: &str, command: &AllowCommand) -> bool {
    if name == command.bin_name {
        return true;
    }
    let env_key = match command.id {
        "grok" => "AGENTBOARD_GROK",
        "agy" => "AGENTBOARD_AGY",
        "muse" => "AGENTBOARD_MUSE",
        "pi" => "AGENTBOARD_PI",
        _ => return false,
    };
    std::env::var_os(env_key).is_some_and(|value| std::path::Path::new(&value) == bin)
}

fn alias_of(id: &str) -> Option<&'static str> {
    match id {
        "agy" => Some("antigravity"),
        "antigravity" => Some("agy"),
        "glm" => Some("zcode"),
        "zcode" => Some("glm"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{command_allowed, COMMANDS};
    use std::path::Path;

    #[test]
    fn only_exact_usage_commands_are_allowed() {
        assert!(command_allowed(Path::new("grok"), &["usage", "--json"]));
        assert!(command_allowed(Path::new("/usr/bin/agy"), &["usage", "--json"]));
        assert!(command_allowed(Path::new("pi"), &["usage", "--format", "json"]));
        assert!(!command_allowed(Path::new("grok"), &["usage"]));
        assert!(!command_allowed(Path::new("codex"), &["usage", "--json"]));
        assert!(!command_allowed(Path::new("grok"), &["login"]));
        assert_eq!(COMMANDS.len(), 4);
    }

    #[test]
    fn only_cli_module_starts_subprocesses() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for entry in std::fs::read_dir(src).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let production = text.split("#[cfg(test)]").next().unwrap_or(&text);
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
            if name == "cli.rs" {
                assert!(production.contains("Command::new"));
            } else {
                assert!(
                    !production.contains("Command::new") && !production.contains("process::Command"),
                    "{name} must not start subprocesses"
                );
            }
        }
    }
}
