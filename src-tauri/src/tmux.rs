//! Brings a local tmux session's pane forward: focuses its attached terminal window,
//! or opens a new terminal attached to that session and window when none is attached.

use std::collections::{HashMap, HashSet};
use std::process::Command;

const FALLBACK_TERMINAL: &str = "foot";

#[derive(Debug, PartialEq)]
struct Pane {
    id: String,
    session: String,
    window: String,
    cmd: String,
    path: String,
}

fn tmux_out(args: &[&str]) -> Option<String> {
    let out = Command::new("tmux").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn is_pane_id(pane: &str) -> bool {
    pane.strip_prefix('%')
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

fn parse_panes(text: &str) -> Vec<Pane> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(5, '\t');
            Some(Pane {
                id: parts.next()?.to_string(),
                session: parts.next()?.to_string(),
                window: parts.next()?.to_string(),
                cmd: parts.next()?.to_string(),
                path: parts.next()?.to_string(),
            })
        })
        .collect()
}

fn parse_clients(text: &str) -> Vec<(u32, String)> {
    text.lines()
        .filter_map(|line| {
            let (pid, session) = line.split_once('\t')?;
            Some((pid.parse().ok()?, session.to_string()))
        })
        .collect()
}

fn pick_pane<'a>(
    panes: &'a [Pane],
    attached: &HashSet<&str>,
    pane: &str,
    cwd: &str,
) -> Option<&'a Pane> {
    if is_pane_id(pane)
        && let Some(found) = panes.iter().find(|p| p.id == pane)
    {
        return Some(found);
    }
    if cwd.is_empty() {
        return None;
    }
    let cwd = cwd.trim_end_matches('/');
    panes
        .iter()
        .filter(|p| p.path.trim_end_matches('/') == cwd)
        .max_by_key(|p| {
            let is_claude = p.cmd.contains("claude");
            let is_attached = attached.contains(p.session.as_str());
            (is_claude, is_attached)
        })
}

fn parse_ppid(status: &str) -> Option<u32> {
    status
        .lines()
        .find_map(|line| line.strip_prefix("PPid:"))
        .and_then(|v| v.trim().parse().ok())
}

fn ancestors(mut pid: u32) -> Vec<u32> {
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

fn match_window_id(chain: &[u32], windows_by_pid: &HashMap<u32, u64>) -> Option<u64> {
    chain
        .iter()
        .find_map(|pid| windows_by_pid.get(pid).copied())
}

fn focus_driftwm(chain: &[u32]) -> bool {
    let Ok(out) = Command::new("driftwm")
        .args(["msg", "--json", "state"])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return false;
    };
    let Some(list) = json["Ok"]["State"]["windows"].as_array() else {
        return false;
    };
    let mut by_pid = HashMap::new();
    for w in list {
        if let (Some(pid), Some(id)) = (w["pid"].as_u64(), w["id"].as_u64()) {
            by_pid.insert(pid as u32, id);
        }
    }
    let Some(id) = match_window_id(chain, &by_pid) else {
        return false;
    };
    Command::new("driftwm")
        .args(["msg", "focus", "--id", &id.to_string()])
        .output()
        .is_ok_and(|o| o.status.success())
}

fn focus_client(client_pid: u32) -> bool {
    let chain = ancestors(client_pid);
    (std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.eq_ignore_ascii_case("driftwm"))
        || std::env::var_os("DRIFTWM_SOCKET").is_some())
        && focus_driftwm(&chain)
}

/// Focuses the tmux pane's attached terminal, or opens a new terminal attached to its session/window.
pub fn open(pane: &str, cwd: &str) -> bool {
    let Some(raw_panes) = tmux_out(&[
        "list-panes",
        "-a",
        "-F",
        "#{pane_id}\t#{session_name}\t#{window_index}\t#{pane_current_command}\t#{pane_current_path}",
    ]) else {
        return false;
    };
    let panes = parse_panes(&raw_panes);
    let raw_clients =
        tmux_out(&["list-clients", "-F", "#{client_pid}\t#{session_name}"]).unwrap_or_default();
    let clients = parse_clients(&raw_clients);
    let attached: HashSet<&str> = clients.iter().map(|(_, s)| s.as_str()).collect();

    let Some(target) = pick_pane(&panes, &attached, pane, cwd) else {
        return false;
    };
    let win_target = format!("{}:{}", target.session, target.window);
    let _ = Command::new("tmux")
        .args(["select-window", "-t", &win_target])
        .output();
    let _ = Command::new("tmux")
        .args(["select-pane", "-t", &target.id])
        .output();

    if let Some((client_pid, _)) = clients.iter().find(|(_, s)| s == &target.session)
        && focus_client(*client_pid)
    {
        return true;
    }

    let terminal = std::env::var("TERMINAL").unwrap_or_else(|_| FALLBACK_TERMINAL.into());
    Command::new(terminal)
        .args(["tmux", "attach-session", "-t", &win_target])
        .spawn()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_exact_pane_id_first() {
        let panes =
            parse_panes("%1\twork\t1\tclaude\t/home/alex\n%2\tplay\t2\tclaude\t/home/alex\n");
        let attached = HashSet::from(["work"]);
        let picked = pick_pane(&panes, &attached, "%2", "/home/alex").unwrap();
        assert_eq!(picked.id, "%2");
        assert_eq!(picked.session, "play");
    }

    #[test]
    fn cwd_match_prefers_claude_and_attached() {
        let panes = parse_panes(
            "%1\tbg\t1\tbash\t/proj\n%2\tdetached\t1\tclaude\t/proj\n%3\tlive\t2\tclaude\t/proj\n",
        );
        let attached = HashSet::from(["live"]);
        let picked = pick_pane(&panes, &attached, "", "/proj/").unwrap();
        assert_eq!(picked.id, "%3");
    }

    #[test]
    fn matches_closest_ancestor_window() {
        let chain = [2363350, 2362784, 2362782, 2070290, 4680];
        let windows = HashMap::from([(2070290, 116), (2362782, 129)]);
        assert_eq!(match_window_id(&chain, &windows), Some(129));
    }

    #[test]
    fn parses_ppid_from_proc_status() {
        assert_eq!(parse_ppid("Name:\tbash\nPid:\t100\nPPid:\t42\n"), Some(42));
    }
}
