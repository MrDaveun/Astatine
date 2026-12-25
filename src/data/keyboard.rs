//! Hyprland keyboard layout reader and switcher via native Unix socket IPC
//! (zero external crates, zero subprocesses).

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

const IO_TIMEOUT: Duration = Duration::from_millis(120);

/// Active keyboard device and short uppercase layout code (e.g. `"US"`, `"BR"`, `"PT"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardLayout {
    pub device: String,
    pub keymap: String,
    pub code: String,
}

/// Queries the active keyboard layout from Hyprland's IPC socket.
pub fn active_layout() -> Option<KeyboardLayout> {
    let sock = socket_path()?;
    let mut buf = String::with_capacity(1024);
    if !send_command(&sock, "devices", &mut buf) {
        return None;
    }
    parse_devices(&buf)
}

/// Switches the active keyboard to the next XKB layout.
pub fn switch_next(device: Option<&str>) {
    let Some(sock) = socket_path() else {
        return;
    };
    let target = device.filter(|d| !d.is_empty()).unwrap_or("current");
    let cmd = format!("switchxkblayout {target} next");
    let mut out = String::new();
    let _ = send_command(&sock, &cmd, &mut out);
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

/// Parses `hyprctl devices` output and prefers the keyboard marked `main: yes`.
pub fn parse_devices(raw: &str) -> Option<KeyboardLayout> {
    let mut in_keyboards = false;
    let mut cur_name: Option<String> = None;
    let mut cur_keymap: Option<String> = None;
    let mut cur_main = false;
    let mut fallback: Option<KeyboardLayout> = None;

    let flush = |name: &mut Option<String>,
                 keymap: &mut Option<String>,
                 main: &mut bool,
                 fallback: &mut Option<KeyboardLayout>|
     -> Option<KeyboardLayout> {
        let result = match (name.take(), keymap.take()) {
            (Some(dev), Some(km)) if !km.trim().is_empty() => {
                let is_virtual_noise = dev.contains("power-button")
                    || dev.contains("sleep-button")
                    || dev.contains("video-bus")
                    || dev.contains("lid-switch");
                if is_virtual_noise && !*main {
                    None
                } else {
                    Some(KeyboardLayout {
                        code: keymap_short_code(&km),
                        device: dev,
                        keymap: km,
                    })
                }
            }
            _ => None,
        };
        let was_main = *main;
        *main = false;
        if was_main {
            return result;
        }
        if fallback.is_none() {
            *fallback = result;
        }
        None
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == "Keyboards:" {
            in_keyboards = true;
            continue;
        }
        if !in_keyboards {
            continue;
        }
        if !line.starts_with('\t') && !line.starts_with(' ') && trimmed.ends_with(':') {
            if let Some(found) = flush(&mut cur_name, &mut cur_keymap, &mut cur_main, &mut fallback)
            {
                return Some(found);
            }
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("Keyboard at ") {
            if let Some(found) = flush(&mut cur_name, &mut cur_keymap, &mut cur_main, &mut fallback)
            {
                return Some(found);
            }
            let _ = rest;
        } else if cur_name.is_none() && line.starts_with('\t') && !trimmed.contains(':') {
            cur_name = Some(trimmed.to_string());
        } else if let Some(val) = trimmed.strip_prefix("active keymap:") {
            cur_keymap = Some(val.trim().to_string());
        } else if let Some(val) = trimmed.strip_prefix("main:") {
            cur_main = val.trim().eq_ignore_ascii_case("yes");
        }
    }

    if let Some(found) = flush(&mut cur_name, &mut cur_keymap, &mut cur_main, &mut fallback) {
        return Some(found);
    }
    fallback
}

/// Converts a verbose XKB keymap name into a clean 2-letter uppercase code.
pub fn keymap_short_code(keymap: &str) -> String {
    let lower = keymap.trim().to_ascii_lowercase();
    if lower.contains("brazil") || lower.contains("abnt") || lower.contains("br-nat") {
        return "BR".to_string();
    }
    if lower.contains("portuguese") {
        return "PT".to_string();
    }
    if lower.contains("spanish") {
        return "ES".to_string();
    }
    if lower.contains("english (us)") || lower == "us" || lower.contains("american") {
        return "US".to_string();
    }
    if lower.contains("english (uk)") || lower.contains("british") {
        return "UK".to_string();
    }
    if lower.contains("french") {
        return "FR".to_string();
    }
    if lower.contains("german") {
        return "DE".to_string();
    }
    if lower.contains("italian") {
        return "IT".to_string();
    }
    if lower.contains("russian") {
        return "RU".to_string();
    }
    if lower.contains("japanese") {
        return "JP".to_string();
    }
    if lower.contains("korean") {
        return "KR".to_string();
    }
    if lower.contains("chinese") {
        return "CN".to_string();
    }
    let mut code = String::with_capacity(2);
    for ch in keymap.chars() {
        if ch.is_ascii_alphabetic() {
            code.push(ch.to_ascii_uppercase());
            if code.len() == 2 {
                break;
            }
        }
    }
    if code.is_empty() {
        "KB".to_string()
    } else {
        code
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_DEVICES: &str = "\
Mice:
\tMouse at 55b1234:
\t\tusb-mouse

Keyboards:
\tKeyboard at 55b5678:
\t\tpower-button
\t\tactive keymap: English (US)
\t\tmain: no
\tKeyboard at 55b9012:
\t\tat-translated-set-2-keyboard
\t\tactive keymap: Portuguese (Brazil)
\t\tmain: yes

Tablets:
";

    #[test]
    fn parses_main_keyboard_and_maps_code() {
        let kb = parse_devices(SAMPLE_DEVICES).expect("main keyboard parsed");
        assert_eq!(kb.device, "at-translated-set-2-keyboard");
        assert_eq!(kb.keymap, "Portuguese (Brazil)");
        assert_eq!(kb.code, "BR");
    }

    #[test]
    fn maps_common_keymap_names() {
        assert_eq!(keymap_short_code("Portuguese (Brazil)"), "BR");
        assert_eq!(keymap_short_code("Portuguese"), "PT");
        assert_eq!(keymap_short_code("English (US)"), "US");
        assert_eq!(keymap_short_code("Spanish (Latin American)"), "ES");
        assert_eq!(keymap_short_code("Polish"), "PO");
    }
}
