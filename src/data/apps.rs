//! Pure-Rust XDG `.desktop` application scanner, filter, evdev key mapper, and launcher
//! (zero external crates).

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const KEY_ESC: u32 = 1;
pub const KEY_BACKSPACE: u32 = 14;
pub const KEY_TAB: u32 = 15;
pub const KEY_ENTER: u32 = 28;
pub const KEY_LEFTSHIFT: u32 = 42;
pub const KEY_RIGHTSHIFT: u32 = 54;
pub const KEY_KPENTER: u32 = 96;
pub const KEY_UP: u32 = 103;
pub const KEY_DOWN: u32 = 108;

/// A single launchable desktop application parsed from a `.desktop` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    pub name: String,
    pub exec: String,
    pub comment: String,
    pub categories: String,
    pub terminal: bool,
}

/// Scans standard XDG application directories and returns sorted, deduplicated apps.
pub fn load_apps() -> Vec<AppEntry> {
    let mut dirs = application_dirs();
    let mut seen_ids = HashSet::new();
    let mut seen_names = HashSet::new();
    let mut apps = Vec::with_capacity(64);

    for dir in dirs.drain(..) {
        scan_dir(&dir, &mut seen_ids, &mut seen_names, &mut apps);
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(6);
    if let Ok(xdg_data) = env::var("XDG_DATA_HOME") {
        let t = xdg_data.trim();
        if !t.is_empty() {
            dirs.push(PathBuf::from(t).join("applications"));
        }
    } else if let Ok(home) = env::var("HOME") {
        let t = home.trim();
        if !t.is_empty() {
            dirs.push(PathBuf::from(t).join(".local/share/applications"));
        }
    }

    if let Ok(home) = env::var("HOME") {
        let t = home.trim();
        if !t.is_empty() {
            dirs.push(PathBuf::from(t).join(".local/share/flatpak/exports/share/applications"));
        }
    }

    let data_dirs = env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    for part in data_dirs.split(':') {
        let t = part.trim();
        if !t.is_empty() {
            dirs.push(PathBuf::from(t).join("applications"));
        }
    }

    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs
}

fn scan_dir(
    dir: &Path,
    seen_ids: &mut HashSet<String>,
    seen_names: &mut HashSet<String>,
    out: &mut Vec<AppEntry>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "desktop"))
        .collect();
    files.sort();

    for path in files {
        let Some(id) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if !seen_ids.insert(id) {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        if let Some(app) = parse_desktop_entry(&raw) {
            let key = app.name.to_lowercase();
            if seen_names.insert(key) {
                out.push(app);
            }
        }
    }
}

/// Parses the `[Desktop Entry]` section of a `.desktop` file.
pub fn parse_desktop_entry(raw: &str) -> Option<AppEntry> {
    let mut in_entry = false;
    let mut is_app = false;
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut comment = String::new();
    let mut categories = String::new();

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if in_entry {
                break;
            }
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Type" => is_app = val == "Application",
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
            "Name" if name.is_none() && !val.is_empty() => name = Some(val.to_string()),
            "Exec" if exec.is_none() && !val.is_empty() => exec = Some(clean_exec_command(val)),
            "Comment" if comment.is_empty() => comment = val.to_string(),
            "Categories" if categories.is_empty() => categories = val.to_string(),
            _ => {}
        }
    }

    if !is_app || no_display || hidden {
        return None;
    }
    let name = name?;
    let exec = exec.filter(|e| !e.is_empty())?;
    Some(AppEntry {
        name,
        exec,
        comment,
        categories,
        terminal,
    })
}

/// Strips freedesktop `Exec=` field codes (`%u`, `%U`, `%f`, `%F`, etc.) and decodes `%%`.
pub fn clean_exec_command(exec: &str) -> String {
    let mut out = String::with_capacity(exec.len());
    let mut chars = exec.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '%' {
            if let Some(&next) = chars.peek() {
                if next == '%' {
                    out.push('%');
                    chars.next();
                    continue;
                }
                if next.is_ascii_alphabetic() {
                    chars.next();
                    continue;
                }
            }
        }
        out.push(ch);
    }
    // Collapse redundant whitespace created by stripped field codes.
    let mut collapsed = String::with_capacity(out.len());
    for word in out.split_whitespace() {
        if !collapsed.is_empty() {
            collapsed.push(' ');
        }
        collapsed.push_str(word);
    }
    collapsed
}

/// Returns up to `max` indices into `apps`, ranked best match first.
pub fn filter_apps(apps: &[AppEntry], query: &str, max: usize) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..apps.len().min(max)).collect();
    }

    let mut scored: Vec<(u16, usize)> = Vec::new();
    for (i, app) in apps.iter().enumerate() {
        let name_l = app.name.to_lowercase();
        let score = if name_l == q {
            400
        } else if name_l.starts_with(&q) {
            300
        } else if name_l
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.starts_with(&q))
        {
            220
        } else if name_l.contains(&q) {
            150
        } else if app.exec.to_lowercase().contains(&q) {
            90
        } else if app.comment.to_lowercase().contains(&q)
            || app.categories.to_lowercase().contains(&q)
        {
            60
        } else {
            0
        };
        if score > 0 {
            scored.push((score, i));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(max).map(|(_, idx)| idx).collect()
}

/// Launches `entry` detached from Astatine so closing the bar never kills the app.
pub fn launch_app(entry: &AppEntry) {
    let cmd_str = if entry.terminal {
        if let Some(term) = find_terminal() {
            format!("{term} -e {}", entry.exec)
        } else {
            entry.exec.clone()
        }
    } else {
        entry.exec.clone()
    };

    let _ = Command::new("sh")
        .args(["-c", &cmd_str])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn find_terminal() -> Option<String> {
    if let Ok(term) = env::var("TERMINAL") {
        let t = term.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    for candidate in ["kitty", "foot", "alacritty", "wezterm", "gnome-terminal", "xterm"] {
        if Command::new("sh")
            .args(["-c", &format!("command -v {candidate} >/dev/null 2>&1")])
            .status()
            .is_ok_and(|s| s.success())
        {
            return Some(candidate.to_string());
        }
    }
    None
}

/// Translates common Linux evdev keycodes (received from `wl_keyboard::Event::Key`)
/// into printable ASCII characters without requiring `libxkbcommon`.
pub fn evdev_key_to_char(code: u32, shifted: bool) -> Option<char> {
    let ch = match code {
        2 => if shifted { '!' } else { '1' },
        3 => if shifted { '@' } else { '2' },
        4 => if shifted { '#' } else { '3' },
        5 => if shifted { '$' } else { '4' },
        6 => if shifted { '%' } else { '5' },
        7 => if shifted { '^' } else { '6' },
        8 => if shifted { '&' } else { '7' },
        9 => if shifted { '*' } else { '8' },
        10 => if shifted { '(' } else { '9' },
        11 => if shifted { ')' } else { '0' },
        12 => if shifted { '_' } else { '-' },
        13 => if shifted { '+' } else { '=' },
        16 => if shifted { 'Q' } else { 'q' },
        17 => if shifted { 'W' } else { 'w' },
        18 => if shifted { 'E' } else { 'e' },
        19 => if shifted { 'R' } else { 'r' },
        20 => if shifted { 'T' } else { 't' },
        21 => if shifted { 'Y' } else { 'y' },
        22 => if shifted { 'U' } else { 'u' },
        23 => if shifted { 'I' } else { 'i' },
        24 => if shifted { 'O' } else { 'o' },
        25 => if shifted { 'P' } else { 'p' },
        30 => if shifted { 'A' } else { 'a' },
        31 => if shifted { 'S' } else { 's' },
        32 => if shifted { 'D' } else { 'd' },
        33 => if shifted { 'F' } else { 'f' },
        34 => if shifted { 'G' } else { 'g' },
        35 => if shifted { 'H' } else { 'h' },
        36 => if shifted { 'J' } else { 'j' },
        37 => if shifted { 'K' } else { 'k' },
        38 => if shifted { 'L' } else { 'l' },
        44 => if shifted { 'Z' } else { 'z' },
        45 => if shifted { 'X' } else { 'x' },
        46 => if shifted { 'C' } else { 'c' },
        47 => if shifted { 'V' } else { 'v' },
        48 => if shifted { 'B' } else { 'b' },
        49 => if shifted { 'N' } else { 'n' },
        50 => if shifted { 'M' } else { 'm' },
        52 => if shifted { '>' } else { '.' },
        53 => if shifted { '?' } else { '/' },
        57 => ' ',
        _ => return None,
    };
    Some(ch)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_DESKTOP: &str = "\
[Desktop Entry]
Type=Application
Name=Kitty Terminal
Comment=Fast GPU terminal emulator
Exec=kitty --single-instance %U
Categories=System;TerminalEmulator;
Terminal=false

[Desktop Action NewWindow]
Name=New Window
Exec=kitty
";

    #[test]
    fn parses_valid_desktop_entry_and_stops_at_actions() {
        let app = parse_desktop_entry(SAMPLE_DESKTOP).expect("valid app");
        assert_eq!(app.name, "Kitty Terminal");
        assert_eq!(app.exec, "kitty --single-instance");
        assert_eq!(app.comment, "Fast GPU terminal emulator");
        assert!(!app.terminal);
    }

    #[test]
    fn skips_hidden_nodisplay_and_non_application() {
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Application\nName=X\nExec=x\nHidden=true\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Link\nName=Docs\nExec=xdg-open\n").is_none());
    }

    #[test]
    fn cleans_exec_field_codes() {
        assert_eq!(clean_exec_command("firefox %u"), "firefox");
        assert_eq!(clean_exec_command("env VAR=1 app %F %%foo"), "env VAR=1 app %foo");
    }

    #[test]
    fn ranks_prefix_matches_above_substring_and_comment() {
        let apps = vec![
            AppEntry {
                name: "Audio Player".into(),
                exec: "mpv".into(),
                comment: "Firefox companion".into(),
                categories: "".into(),
                terminal: false,
            },
            AppEntry {
                name: "Super Firefox".into(),
                exec: "sff".into(),
                comment: "".into(),
                categories: "".into(),
                terminal: false,
            },
            AppEntry {
                name: "Firefox".into(),
                exec: "firefox".into(),
                comment: "Web browser".into(),
                categories: "Network;".into(),
                terminal: false,
            },
        ];
        assert_eq!(filter_apps(&apps, "fire", 6), vec![2, 1, 0]);
        assert_eq!(filter_apps(&apps, "", 2), vec![0, 1]);
    }

    #[test]
    fn maps_evdev_keys_with_shift() {
        assert_eq!(evdev_key_to_char(30, false), Some('a'));
        assert_eq!(evdev_key_to_char(30, true), Some('A'));
        assert_eq!(evdev_key_to_char(57, false), Some(' '));
        assert_eq!(evdev_key_to_char(12, true), Some('_'));
        assert_eq!(evdev_key_to_char(KEY_ENTER, false), None);
    }
}
