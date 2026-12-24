use serde_json::Value;
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const CLI_TIMEOUT: Duration = Duration::from_secs(30);
const CLI_STDOUT_LIMIT: u64 = 1_048_576;

/// Run a provider CLI and parse JSON stdout. Does not open credential files.
pub fn run_json(bin: &Path, args: &[&str]) -> Result<Value, String> {
    if !crate::allowlist::command_allowed(bin, args) {
        let bin_name = bin
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        return Err(format!("command not allowlisted: {bin_name}"));
    }
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_thread = thread::spawn(move || read_limited(stdout));
    let stderr_thread = thread::spawn(move || read_limited(stderr));
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout = stdout_thread.join().unwrap_or_default();
                let _ = stderr_thread.join();
                if !status.success() {
                    return Err(format!("cli exited with {status}"));
                }
                return serde_json::from_str(stdout.trim()).map_err(|error| error.to_string());
            }
            Ok(None) if started.elapsed() >= CLI_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_thread.join();
                let _ = stderr_thread.join();
                return Err("cli timed out".into());
            }
            Ok(None) => thread::sleep(Duration::from_millis(40)),
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn read_limited(stream: Option<impl Read>) -> String {
    let mut text = String::new();
    if let Some(stream) = stream {
        let _ = stream.take(CLI_STDOUT_LIMIT).read_to_string(&mut text);
    }
    text
}
