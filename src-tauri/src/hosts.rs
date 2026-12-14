//! Hosts whose Claude Code hooks report to token-of-time. Each runs `token-of-time hooks <action>`, here or over ssh.

use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::config;

const SSH_OPTIONS: [&str; 4] = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=5"];

#[derive(Clone, Deserialize, Serialize)]
pub struct Host {
    pub name: String,
    /// The ssh host to reach it by; empty for this computer.
    #[serde(default)]
    pub ssh: String,
    #[serde(default = "default_config")]
    pub config: String,
    #[serde(default = "default_bin")]
    pub bin: String,
}

fn default_config() -> String {
    "~/.config/token-of-time/collector.toml".into()
}

fn default_bin() -> String {
    "~/.local/bin/token-of-time".into()
}

#[derive(Deserialize, Serialize)]
pub struct Profile {
    profile: String,
    installed: bool,
}

#[derive(Serialize)]
pub struct Status {
    name: String,
    ssh: String,
    profiles: Vec<Profile>,
    error: Option<String>,
}

/// An ssh host name that cannot pass for an option or a shell word.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-@".contains(c))
}

fn run(host: &Host, action: &str) -> Result<Vec<Profile>, String> {
    let line = format!("{} hooks {action} --config {}", host.bin, host.config);
    let out = if host.ssh.is_empty() {
        Command::new("sh").args(["-c", &line]).output()
    } else {
        Command::new("ssh")
            .args(SSH_OPTIONS)
            .arg(&host.ssh)
            .arg(&line)
            .output()
    }
    .map_err(|e| format!("Cannot run {line}: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().last().unwrap_or("Failed").trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect())
}

fn status_of(host: &Host) -> Status {
    let (profiles, error) = match run(host, "status") {
        Ok(p) => (p, None),
        Err(e) => (vec![], Some(e)),
    };
    Status {
        name: host.name.clone(),
        ssh: host.ssh.clone(),
        profiles,
        error,
    }
}

#[tauri::command]
pub async fn hosts_status() -> Vec<Status> {
    let hosts = config::load().map(|c| c.hosts).unwrap_or_default();
    std::thread::scope(|s| {
        let jobs: Vec<_> = hosts
            .iter()
            .map(|h| s.spawn(move || status_of(h)))
            .collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    })
}

#[tauri::command]
pub async fn hooks_set(name: String, install: bool) -> Result<Vec<Profile>, String> {
    let hosts = config::load()?.hosts;
    let host = hosts
        .iter()
        .find(|h| h.name == name)
        .ok_or(format!("No host {name}"))?;
    run(host, if install { "install" } else { "remove" })
}

#[tauri::command]
pub async fn host_add(name: String, ssh: String) -> Result<(), String> {
    if !plain(&name) || !plain(&ssh) {
        return Err("Use an ssh host name: letters, digits, dots and dashes".into());
    }
    let mut hosts = config::load()?.hosts;
    if hosts.iter().any(|h| h.name == name) {
        return Ok(());
    }
    hosts.push(Host {
        name,
        ssh,
        config: default_config(),
        bin: default_bin(),
    });
    config::save_hosts(&hosts)
}

#[tauri::command]
pub async fn host_remove(name: String) -> Result<(), String> {
    let mut hosts = config::load()?.hosts;
    hosts.retain(|h| h.name != name);
    config::save_hosts(&hosts)
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn host_names_cannot_smuggle_options_or_commands() {
        assert!(plain("homeserver") && plain("alex@build-1.lan"));
        for bad in ["", "-oProxyCommand=x", "a;rm", "a b", "$(x)", "a/b"] {
            assert!(!plain(bad), "{bad}");
        }
    }
}
