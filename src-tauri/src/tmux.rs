//! Brings a local tmux session's pane forward: focuses its attached terminal window,
//! or opens a new terminal attached to that session and window when none is attached.

use std::collections::{HashMap, HashSet};
use std::process::Command;

const FALLBACK_TERMINAL: &str = "foot";
/// A pane running one of these waits at a prompt; any other command is an agent.
const SHELLS: [&str; 5] = ["bash", "zsh", "fish", "sh", "dash"];
/// driftwm lists windows under these keys.
const WINDOW_LISTS: [&str; 3] = ["windows", "pinned", "fullscreen"];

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

#[derive(Debug, PartialEq)]
struct Client {
    pid: u32,
    session: String,
    activity: u64,
}

fn parse_clients(text: &str) -> Vec<Client> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            Some(Client {
                pid: parts.next()?.parse().ok()?,
                session: parts.next()?.to_string(),
                activity: parts.next().and_then(|a| a.parse().ok()).unwrap_or(0),
            })
        })
        .collect()
}

/// The session's most recently used client.
fn client_for(clients: &[Client], session: &str) -> Option<u32> {
    clients
        .iter()
        .filter(|c| c.session == session)
        .max_by_key(|c| c.activity)
        .map(|c| c.pid)
}

/// The pane works in the card's folder, or below it.
fn in_folder(path: &str, cwd: &str) -> bool {
    let path = path.trim_end_matches('/');
    path == cwd
        || path
            .strip_prefix(cwd)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn pick_pane<'a>(
    panes: &'a [Pane],
    attached: &HashSet<&str>,
    pane: &str,
    cwd: &str,
) -> Option<&'a Pane> {
    let cwd = cwd.trim_end_matches('/');
    // Pane ids restart with the tmux server, so an old card's id can name another folder's pane.
    if is_pane_id(pane)
        && let Some(found) = panes.iter().find(|p| p.id == pane)
        && (cwd.is_empty() || in_folder(&found.path, cwd))
    {
        return Some(found);
    }
    if cwd.is_empty() {
        return None;
    }
    panes
        .iter()
        .filter(|p| p.path.trim_end_matches('/') == cwd)
        .max_by_key(|p| {
            let is_agent = !SHELLS.contains(&p.cmd.as_str());
            let is_attached = attached.contains(p.session.as_str());
            (is_agent, is_attached)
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

fn windows_by_pid(state: &serde_json::Value) -> HashMap<u32, u64> {
    WINDOW_LISTS
        .iter()
        .filter_map(|key| state["Ok"]["State"][key].as_array())
        .flatten()
        .filter_map(|w| Some((w["pid"].as_u64()? as u32, w["id"].as_u64()?)))
        .collect()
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
    let Some(id) = match_window_id(chain, &windows_by_pid(&json)) else {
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
    let raw_clients = tmux_out(&[
        "list-clients",
        "-F",
        "#{client_pid}\t#{session_name}\t#{client_activity}",
    ])
    .unwrap_or_default();
    let clients = parse_clients(&raw_clients);
    let attached: HashSet<&str> = clients.iter().map(|c| c.session.as_str()).collect();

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

    if let Some(client_pid) = client_for(&clients, &target.session)
        && focus_client(client_pid)
    {
        return true;
    }

    let terminal = std::env::var("TERMINAL").unwrap_or_else(|_| FALLBACK_TERMINAL.into());
    // Started from inside tmux, the app's TMUX would make the new attach refuse to nest.
    Command::new(terminal)
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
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
    fn stale_pane_id_in_another_folder_falls_back_to_cwd() {
        let panes = parse_panes("%2\tother\t1\tclaude\t/elsewhere\n%7\twork\t1\tclaude\t/proj\n");
        let picked = pick_pane(&panes, &HashSet::new(), "%2", "/proj").unwrap();
        assert_eq!(picked.id, "%7");
    }

    #[test]
    fn cwd_match_prefers_any_agent_over_a_shell() {
        let panes = parse_panes("%1\tlive\t1\tbash\t/proj\n%2\tlive\t2\tagy\t/proj\n");
        let attached = HashSet::from(["live"]);
        let picked = pick_pane(&panes, &attached, "", "/proj").unwrap();
        assert_eq!(picked.id, "%2");
    }

    #[test]
    fn finds_pinned_and_fullscreen_windows() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{"Ok":{"State":{"windows":[{"id":1,"pid":10}],"pinned":[{"id":2,"pid":20}],"fullscreen":[{"id":3,"pid":30}]}}}"#,
        )
        .unwrap();
        let by_pid = windows_by_pid(&json);
        assert_eq!(by_pid.get(&20), Some(&2));
        assert_eq!(by_pid.get(&30), Some(&3));
    }

    #[test]
    fn picks_the_most_recently_used_client() {
        let clients = parse_clients("100\twork\t50\n200\twork\t90\n300\tplay\t99\n");
        assert_eq!(client_for(&clients, "work"), Some(200));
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
