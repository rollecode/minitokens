//! Brings a local tmux session's pane forward: focuses its attached terminal window,
//! or opens a new terminal attached to that session and window when none is attached.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;

use crate::proc::{self, ClaudeProc};

const FALLBACK_TERMINAL: &str = "foot";
/// A pane running one of these waits at a prompt; any other command is an agent.
const SHELLS: [&str; 5] = ["bash", "zsh", "fish", "sh", "dash"];
/// driftwm lists windows under these keys.
const WINDOW_LISTS: [&str; 3] = ["windows", "pinned", "fullscreen"];

#[derive(Debug, PartialEq)]
struct Pane {
    id: String,
    pid: u32,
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
            let mut parts = line.splitn(6, '\t');
            Some(Pane {
                id: parts.next()?.to_string(),
                pid: parts.next()?.parse().ok()?,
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

fn path_has_component(cwd: &str, name: &str) -> bool {
    !name.is_empty()
        && Path::new(cwd)
            .components()
            .any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(name))
}

/// Finds the tmux pane owning a `claude` process matching `cwd` (including other users under sudo/su).
fn match_claude_pane<'a>(
    panes: &'a [Pane],
    procs: &[ClaudeProc],
    attached: &HashSet<&str>,
    cwd: &str,
    my_uid: u32,
    cwd_uid: Option<u32>,
) -> Option<&'a Pane> {
    let norm = cwd.trim_end_matches('/');
    if norm.is_empty() {
        return None;
    }
    let by_pid: HashMap<u32, &Pane> = panes.iter().map(|p| (p.pid, p)).collect();
    let mut best: Option<((u8, bool), &Pane)> = None;

    for p in procs {
        let Some(pane) = p.ancestors.iter().find_map(|pid| by_pid.get(pid).copied()) else {
            continue;
        };
        let score = if p.cwd.as_deref().map(|c| c.trim_end_matches('/')) == Some(norm) {
            4
        } else if p.uid != my_uid && cwd_uid == Some(p.uid) {
            3
        } else if p.uid != my_uid && path_has_component(norm, &pane.session) {
            2
        } else if p.uid != my_uid && p.cwd.is_none() {
            1
        } else {
            continue;
        };
        let rank = (score, attached.contains(pane.session.as_str()));
        if best.is_none_or(|(b, _)| rank > b) {
            best = Some((rank, pane));
        }
    }
    best.map(|(_, pane)| pane)
}

fn pick_pane<'a>(
    panes: &'a [Pane],
    procs: &[ClaudeProc],
    attached: &HashSet<&str>,
    pane: &str,
    cwd: &str,
    my_uid: u32,
    cwd_uid: Option<u32>,
) -> Option<&'a Pane> {
    // The agent's own TMUX_PANE; its folder says nothing, since the agent changes folders as it works.
    if is_pane_id(pane)
        && let Some(found) = panes.iter().find(|p| p.id == pane)
    {
        return Some(found);
    }
    if let Some(found) = match_claude_pane(panes, procs, attached, cwd, my_uid, cwd_uid) {
        return Some(found);
    }
    let cwd = cwd.trim_end_matches('/');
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

fn focus_chain(chain: &[u32]) -> bool {
    (std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.eq_ignore_ascii_case("driftwm"))
        || std::env::var_os("DRIFTWM_SOCKET").is_some())
        && focus_driftwm(chain)
}

/// Focuses the tmux pane's attached terminal, or opens a new terminal attached to its session/window.
pub fn open(pane: &str, cwd: &str) -> bool {
    let procs = proc::claude_procs();
    let my_uid = proc::current_uid();
    let cwd_uid = proc::path_owner_uid(cwd);

    if let Some(raw_panes) = tmux_out(&[
        "list-panes",
        "-a",
        "-F",
        "#{pane_id}\t#{pane_pid}\t#{session_name}\t#{window_index}\t#{pane_current_command}\t#{pane_current_path}",
    ]) {
        let panes = parse_panes(&raw_panes);
        let raw_clients = tmux_out(&[
            "list-clients",
            "-F",
            "#{client_pid}\t#{session_name}\t#{client_activity}",
        ])
        .unwrap_or_default();
        let clients = parse_clients(&raw_clients);
        let attached: HashSet<&str> = clients.iter().map(|c| c.session.as_str()).collect();

        if let Some(target) = pick_pane(&panes, &procs, &attached, pane, cwd, my_uid, cwd_uid) {
            let win_target = format!("{}:{}", target.session, target.window);
            let _ = Command::new("tmux")
                .args(["select-window", "-t", &win_target])
                .output();
            let _ = Command::new("tmux")
                .args(["select-pane", "-t", &target.id])
                .output();

            if let Some(client_pid) = client_for(&clients, &target.session)
                && focus_chain(&proc::ancestors(client_pid))
            {
                return true;
            }

            let terminal = std::env::var("TERMINAL").unwrap_or_else(|_| FALLBACK_TERMINAL.into());
            // Started from inside tmux, the app's TMUX would make the new attach refuse to nest.
            return Command::new(terminal)
                .env_remove("TMUX")
                .env_remove("TMUX_PANE")
                .args(["tmux", "attach-session", "-t", &win_target])
                .spawn()
                .is_ok();
        }
    }

    // Fallback: a claude process running directly inside a terminal without tmux.
    let norm = cwd.trim_end_matches('/');
    procs
        .iter()
        .find(|p| {
            p.cwd.as_deref().map(|c| c.trim_end_matches('/')) == Some(norm)
                || (p.uid != my_uid && cwd_uid == Some(p.uid))
        })
        .is_some_and(|p| focus_chain(&p.ancestors))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_exact_pane_id_first() {
        let panes = parse_panes(
            "%1\t10\twork\t1\tclaude\t/home/alex\n%2\t20\tplay\t2\tclaude\t/home/alex\n",
        );
        let attached = HashSet::from(["work"]);
        let picked = pick_pane(&panes, &[], &attached, "%2", "/home/alex", 1000, None).unwrap();
        assert_eq!(picked.id, "%2");
        assert_eq!(picked.session, "play");
    }

    #[test]
    fn matches_other_user_claude_under_sudo_by_cwd_owner_uid() {
        let panes = parse_panes(
            "%0\t100\tmain\t1\tclaude\t/home/alex\n%41\t956530\tservice\t1\tsudo\t/home/alex\n",
        );
        let procs = vec![ClaudeProc {
            uid: 1001,
            cwd: None,
            ancestors: vec![957392, 956929, 956927, 956925, 956530, 23323],
        }];
        let attached = HashSet::from(["service"]);
        let picked = pick_pane(
            &panes,
            &procs,
            &attached,
            "",
            "/opt/service",
            1000,
            Some(1001),
        )
        .unwrap();
        assert_eq!(picked.id, "%41");
        assert_eq!(picked.session, "service");
    }

    #[test]
    fn cwd_match_prefers_claude_and_attached() {
        let panes = parse_panes(
            "%1\t10\tbg\t1\tbash\t/proj\n%2\t20\tdetached\t1\tclaude\t/proj\n%3\t30\tlive\t2\tclaude\t/proj\n",
        );
        let attached = HashSet::from(["live"]);
        let picked = pick_pane(&panes, &[], &attached, "", "/proj/", 1000, None).unwrap();
        assert_eq!(picked.id, "%3");
    }

    #[test]
    fn trusts_pane_id_after_the_agent_changed_folder() {
        let panes = parse_panes(
            "%47\t10\twork\t1\tclaude\t/home/alex\n%7\t20\tother\t1\tbash\t/home/alex/notes\n",
        );
        let picked = pick_pane(
            &panes,
            &[],
            &HashSet::new(),
            "%47",
            "/home/alex/notes",
            1000,
            None,
        )
        .unwrap();
        assert_eq!(picked.id, "%47");
    }

    #[test]
    fn cwd_match_prefers_any_agent_over_a_shell() {
        let panes = parse_panes("%1\t10\tlive\t1\tbash\t/proj\n%2\t20\tlive\t2\tagy\t/proj\n");
        let attached = HashSet::from(["live"]);
        let picked = pick_pane(&panes, &[], &attached, "", "/proj", 1000, None).unwrap();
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
}
