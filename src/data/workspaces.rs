//! Hyprland workspace queries and switching via native Unix socket IPC
//! (no external crates required).

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

const IO_TIMEOUT: Duration = Duration::from_millis(120);

/// A single regular Hyprland workspace (`id > 0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub id: i32,
    pub active: bool,
    pub windows: u32,
}

/// Returns the sorted list of active/occupied Hyprland workspaces.
/// Returns an empty vector if not running under Hyprland or if IPC fails.
pub fn workspaces() -> Vec<Workspace> {
    let Some(sock) = socket_path() else {
        return Vec::new();
    };
    let mut buf = String::with_capacity(256);
    let active_id = if send_command(&sock, "activeworkspace", &mut buf) {
        parse_active_workspace(&buf)
    } else {
        None
    };
    if !send_command(&sock, "workspaces", &mut buf) {
        return Vec::new();
    }
    parse_workspaces(&buf, active_id)
}

/// Asks Hyprland to switch focus to workspace `id`.
pub fn switch_to(id: i32) {
    if let Some(sock) = socket_path() {
        let cmd = format!("dispatch workspace {id}");
        let mut out = String::new();
        let _ = send_command(&sock, &cmd, &mut out);
    }
}

fn socket_path() -> Option<PathBuf> {
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    if sig.is_empty() {
        return None;
    }
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(runtime)
            .join("hypr")
            .join(&sig)
            .join(".socket.sock");
        if p.exists() {
            return Some(p);
        }
    }
    let legacy = PathBuf::from("/tmp/hypr").join(&sig).join(".socket.sock");
    legacy.exists().then_some(legacy)
}

fn send_command(path: &Path, cmd: &str, out: &mut String) -> bool {
    let Ok(mut stream) = UnixStream::connect(path) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    if stream.write_all(cmd.as_bytes()).is_err() {
        return false;
    }

    out.clear();
    stream.read_to_string(out).is_ok()
}

fn parse_workspace_header_id(line: &str) -> Option<i32> {
    let rest = line.strip_prefix("workspace ID ")?;
    let token = rest.split_whitespace().next()?;
    token.parse::<i32>().ok()
}

fn parse_active_workspace(raw: &str) -> Option<i32> {
    raw.lines().find_map(parse_workspace_header_id)
}

fn parse_workspaces(raw: &str, active_id: Option<i32>) -> Vec<Workspace> {
    let mut list: Vec<Workspace> = Vec::with_capacity(6);
    let mut current: Option<Workspace> = None;

    for line in raw.lines() {
        if let Some(id) = parse_workspace_header_id(line) {
            if let Some(ws) = current.take() {
                if ws.id > 0 {
                    list.push(ws);
                }
            }
            current = Some(Workspace {
                id,
                active: active_id == Some(id),
                windows: 0,
            });
        } else if let Some(ref mut ws) = current {
            let trimmed = line.trim();
            if let Some(count) = trimmed.strip_prefix("windows:") {
                if let Ok(n) = count.trim().parse::<u32>() {
                    ws.windows = n;
                }
            }
        }
    }
    if let Some(ws) = current {
        if ws.id > 0 {
            list.push(ws);
        }
    }

    if let Some(aid) = active_id {
        if aid > 0 && !list.iter().any(|w| w.id == aid) {
            list.push(Workspace {
                id: aid,
                active: true,
                windows: 0,
            });
        }
    }

    list.sort_by_key(|w| w.id);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_WORKSPACES: &str = "\
workspace ID 3 (3) on monitor DP-1:
\twindows: 2
\thasfullscreen: 0

workspace ID -99 (special:scratch) on monitor DP-1:
\twindows: 1

workspace ID 1 (1) on monitor DP-1:
\twindows: 4
";

    #[test]
    fn parses_active_workspace_id() {
        let raw = "workspace ID 2 (2) on monitor DP-1:\n\twindows: 1\n";
        assert_eq!(parse_active_workspace(raw), Some(2));
        assert_eq!(parse_active_workspace(""), None);
    }

    #[test]
    fn parses_sorts_filters_special_and_includes_empty_active() {
        let parsed = parse_workspaces(SAMPLE_WORKSPACES, Some(2));
        assert_eq!(
            parsed,
            vec![
                Workspace { id: 1, active: false, windows: 4 },
                Workspace { id: 2, active: true, windows: 0 },
                Workspace { id: 3, active: false, windows: 2 },
            ]
        );
    }

    #[test]
    fn workspaces_returns_safely_outside_hyprland() {
        let _ = workspaces();
    }
}
