//! Audio output (sink) and microphone (source) volume & mute controls.
//!
//! Uses PipeWire's `wpctl` first (standard on Hyprland / CachyOS / Arch / Fedora)
//! and falls back cleanly to `pactl` when WirePlumber is not installed.

use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChannelState {
    /// Volume percentage (`0..=150`, typically `0..=100`).
    pub volume: u8,
    pub muted: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AudioState {
    pub sink: ChannelState,
    pub source: ChannelState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioBackend {
    Wpctl,
    Pactl,
    None,
}

pub struct AudioController {
    backend: AudioBackend,
}

impl AudioController {
    pub fn new() -> Self {
        let backend = detect_backend();
        Self { backend }
    }

    pub fn is_available(&self) -> bool {
        self.backend != AudioBackend::None
    }

    pub fn poll(&self) -> AudioState {
        match self.backend {
            AudioBackend::Wpctl => AudioState {
                sink: wpctl_get("@DEFAULT_AUDIO_SINK@"),
                source: wpctl_get("@DEFAULT_AUDIO_SOURCE@"),
            },
            AudioBackend::Pactl => AudioState {
                sink: pactl_get_sink(),
                source: pactl_get_source(),
            },
            AudioBackend::None => AudioState::default(),
        }
    }

    pub fn toggle_sink_mute(&self) {
        self.toggle_mute(true);
    }

    pub fn toggle_source_mute(&self) {
        self.toggle_mute(false);
    }

    pub fn adjust_sink_volume(&self, delta_pct: i8) {
        self.adjust_volume(true, delta_pct);
    }

    pub fn adjust_source_volume(&self, delta_pct: i8) {
        self.adjust_volume(false, delta_pct);
    }

    pub fn set_sink_volume(&self, pct: u8) {
        self.set_volume(true, pct);
    }

    pub fn set_source_volume(&self, pct: u8) {
        self.set_volume(false, pct);
    }

    fn toggle_mute(&self, is_sink: bool) {
        match self.backend {
            AudioBackend::Wpctl => {
                let target = if is_sink {
                    "@DEFAULT_AUDIO_SINK@"
                } else {
                    "@DEFAULT_AUDIO_SOURCE@"
                };
                let _ = Command::new("wpctl")
                    .args(["set-mute", target, "toggle"])
                    .status();
            }
            AudioBackend::Pactl => {
                let (cmd, target) = if is_sink {
                    ("set-sink-mute", "@DEFAULT_SINK@")
                } else {
                    ("set-source-mute", "@DEFAULT_SOURCE@")
                };
                let _ = Command::new("pactl").args([cmd, target, "toggle"]).status();
            }
            AudioBackend::None => {}
        }
    }

    fn adjust_volume(&self, is_sink: bool, delta_pct: i8) {
        if delta_pct == 0 {
            return;
        }
        let abs = delta_pct.unsigned_abs();
        match self.backend {
            AudioBackend::Wpctl => {
                let target = if is_sink {
                    "@DEFAULT_AUDIO_SINK@"
                } else {
                    "@DEFAULT_AUDIO_SOURCE@"
                };
                let op = if delta_pct > 0 { "+" } else { "-" };
                let arg = format!("{abs}%{op}");
                let _ = Command::new("wpctl")
                    .args(["set-volume", "-l", "1.0", target, &arg])
                    .status();
            }
            AudioBackend::Pactl => {
                let (cmd, target) = if is_sink {
                    ("set-sink-volume", "@DEFAULT_SINK@")
                } else {
                    ("set-source-volume", "@DEFAULT_SOURCE@")
                };
                let op = if delta_pct > 0 { "+" } else { "-" };
                let arg = format!("{op}{abs}%");
                let _ = Command::new("pactl").args([cmd, target, &arg]).status();
            }
            AudioBackend::None => {}
        }
    }

    fn set_volume(&self, is_sink: bool, pct: u8) {
        let clamped = pct.min(100);
        match self.backend {
            AudioBackend::Wpctl => {
                let target = if is_sink {
                    "@DEFAULT_AUDIO_SINK@"
                } else {
                    "@DEFAULT_AUDIO_SOURCE@"
                };
                let arg = format!("{:.2}", clamped as f32 / 100.0);
                let _ = Command::new("wpctl")
                    .args(["set-volume", "-l", "1.0", target, &arg])
                    .status();
            }
            AudioBackend::Pactl => {
                let (cmd, target) = if is_sink {
                    ("set-sink-volume", "@DEFAULT_SINK@")
                } else {
                    ("set-source-volume", "@DEFAULT_SOURCE@")
                };
                let arg = format!("{clamped}%");
                let _ = Command::new("pactl").args([cmd, target, &arg]).status();
            }
            AudioBackend::None => {}
        }
    }
}

impl Default for AudioController {
    fn default() -> Self {
        Self::new()
    }
}

fn detect_backend() -> AudioBackend {
    if command_ok("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        AudioBackend::Wpctl
    } else if command_ok("pactl", &["info"]) {
        AudioBackend::Pactl
    } else {
        AudioBackend::None
    }
}

fn command_ok(bin: &str, args: &[&str]) -> bool {
    Command::new(bin)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn wpctl_get(target: &str) -> ChannelState {
    let Ok(out) = Command::new("wpctl").args(["get-volume", target]).output() else {
        return ChannelState::default();
    };
    if !out.status.success() {
        return ChannelState::default();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    parse_wpctl_volume(&text).unwrap_or_default()
}

fn pactl_get_sink() -> ChannelState {
    let vol = Command::new("pactl")
        .args(["get-sink-volume", "@DEFAULT_SINK@"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| parse_pactl_percent(&String::from_utf8_lossy(&o.stdout)));
    let muted = Command::new("pactl")
        .args(["get-sink-mute", "@DEFAULT_SINK@"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("yes"));
    match vol {
        Some(volume) => ChannelState {
            volume,
            muted,
            available: true,
        },
        None => ChannelState::default(),
    }
}

fn pactl_get_source() -> ChannelState {
    let vol = Command::new("pactl")
        .args(["get-source-volume", "@DEFAULT_SOURCE@"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| parse_pactl_percent(&String::from_utf8_lossy(&o.stdout)));
    let muted = Command::new("pactl")
        .args(["get-source-mute", "@DEFAULT_SOURCE@"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("yes"));
    match vol {
        Some(volume) => ChannelState {
            volume,
            muted,
            available: true,
        },
        None => ChannelState::default(),
    }
}

/// Parses `wpctl get-volume` output like `"Volume: 0.85"` or `"Volume: 0.20 [MUTED]"`.
pub fn parse_wpctl_volume(raw: &str) -> Option<ChannelState> {
    let rest = raw.trim().strip_prefix("Volume:")?;
    let mut parts = rest.split_whitespace();
    let num = parts.next()?.parse::<f32>().ok()?;
    let pct = (num * 100.0).round().clamp(0.0, 150.0) as u8;
    let muted = rest.contains("[MUTED]");
    Some(ChannelState {
        volume: pct,
        muted,
        available: true,
    })
}

/// Parses `pactl get-sink-volume` output like `"Volume: front-left: 55706 /  85% / -4.24 dB"`.
pub fn parse_pactl_percent(raw: &str) -> Option<u8> {
    for tok in raw.split_whitespace() {
        if let Some(num) = tok.strip_suffix('%') {
            if let Ok(v) = num.trim().parse::<u16>() {
                return Some(v.min(150) as u8);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_output() {
        assert_eq!(
            parse_wpctl_volume("Volume: 0.85\n"),
            Some(ChannelState {
                volume: 85,
                muted: false,
                available: true,
            })
        );
        assert_eq!(
            parse_wpctl_volume("Volume: 0.20 [MUTED]\n"),
            Some(ChannelState {
                volume: 20,
                muted: true,
                available: true,
            })
        );
        assert_eq!(parse_wpctl_volume("invalid"), None);
    }

    #[test]
    fn parses_pactl_output() {
        assert_eq!(
            parse_pactl_percent("Volume: front-left: 55706 /  85% / -4.24 dB,   front-right: 55706 /  85% / -4.24 dB"),
            Some(85)
        );
        assert_eq!(parse_pactl_percent("Volume: mono: 0 /   0% / -inf dB"), Some(0));
        assert_eq!(parse_pactl_percent("no percent here"), None);
    }
}
