//! Linux `/proc` helpers for tracing processes back to their tmux pane or terminal window.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

pub struct ClaudeProc {
    pub uid: u32,
    pub cwd: Option<String>,
    pub ancestors: Vec<u32>,
}

pub fn parse_field(status: &str, key: &str) -> Option<String> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .map(|v| v.trim().to_string())
}

pub fn parse_ppid(status: &str) -> Option<u32> {
    parse_field(status, "PPid:")?.parse().ok()
}

pub fn parse_uid(status: &str) -> Option<u32> {
    parse_field(status, "Uid:")?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

pub fn ancestors(mut pid: u32) -> Vec<u32> {
    let mut chain = Vec::new();
    for _ in 0..32 {
        chain.push(pid);
        let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else {
            break;
        };
        let Some(ppid) = parse_ppid(&status) else {
            break;
        };
        if ppid <= 1 || ppid == pid {
            break;
        }
        pid = ppid;
    }
    chain
}

pub fn current_uid() -> u32 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| parse_uid(&s))
        .unwrap_or(0)
}

pub fn path_owner_uid(path: &str) -> Option<u32> {
    if path.is_empty() {
        return None;
    }
    std::fs::metadata(Path::new(path)).ok().map(|m| m.uid())
}

/// All running `claude` processes across all Linux users, with their UID, readable cwd and ancestor PIDs.
pub fn claude_procs() -> Vec<ClaudeProc> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else {
            continue;
        };
        let Some(name) = parse_field(&status, "Name:") else {
            continue;
        };
        if !name.contains("claude") {
            continue;
        }
        let Some(uid) = parse_uid(&status) else {
            continue;
        };
        let cwd = std::fs::read_link(format!("/proc/{pid}/cwd"))
            .ok()
            .map(|p| p.to_string_lossy().into_owned());
        out.push(ClaudeProc {
            uid,
            cwd,
            ancestors: ancestors(pid),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ppid_and_uid_from_proc_status() {
        let status = "Name:\tclaude\nPid:\t100\nPPid:\t42\nUid:\t1001\t1001\t1001\t1001\n";
        assert_eq!(parse_ppid(status), Some(42));
        assert_eq!(parse_uid(status), Some(1001));
    }
}
