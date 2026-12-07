//! User configuration loaded from `~/.config/astatine/config.toml` (pure Rust, zero extra crates).
//!
//! Supports built-in color presets (`theme = "..."`) and per-color overrides under `[colors]`
//! using `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` hex values. Automatically creates a
//! commented default file on first run and hot-reloads whenever the file is saved.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub type Rgb = (u8, u8, u8);
pub type Rgba = (u8, u8, u8, u8);

/// Full color palette used across the bar, pills, cat, icons, and multitasking island.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    /// Primary highlight: cat, `CPU`/`RAM` labels, active workspace badge,
    /// playing island border & progress bar, battery and network icons.
    pub accent: Rgba,
    /// Floating bar background.
    pub background: Rgba,
    /// Pill background.
    pub pill: Rgba,
    /// Primary text and inactive/occupied workspace numbers.
    pub text: Rgba,
    /// Secondary / muted text (timestamps, empty workspaces, idle island).
    pub muted: Rgba,
    /// Urgent alert color (low battery, offline slash, limited `!` badge).
    pub danger: Rgba,
    /// Warning color (connected link without a default route).
    pub warning: Rgba,
    /// Active VPN indicator corner badge.
    pub vpn: Rgba,
}

impl Default for Colors {
    fn default() -> Self {
        Self::preset("gold").expect("built-in gold preset")
    }
}

impl Colors {
    /// Returns a built-in theme preset by name (case-insensitive).
    pub fn preset(name: &str) -> Option<Self> {
        let base_text = (242, 242, 242, 255);
        let base_muted = (155, 155, 166, 255);
        let base_danger = (229, 75, 75, 255);
        let base_warning = (232, 173, 68, 255);
        let base_vpn = (120, 210, 225, 255);

        match name.trim().to_ascii_lowercase().as_str() {
            "gold" | "default" | "astatine" => Some(Self {
                accent: (212, 175, 55, 255), // #D4AF37
                background: (18, 18, 18, 170),
                pill: (32, 32, 36, 218),
                text: base_text,
                muted: base_muted,
                danger: base_danger,
                warning: base_warning,
                vpn: base_vpn,
            }),
            "tokyo-night" | "tokyonight" => Some(Self {
                accent: (122, 162, 247, 255), // #7AA2F7
                background: (26, 27, 38, 195),
                pill: (36, 40, 59, 224),
                text: (192, 202, 245, 255),
                muted: (130, 140, 184, 255),
                danger: (247, 118, 142, 255),
                warning: (224, 175, 104, 255),
                vpn: (125, 207, 255, 255),
            }),
            "catppuccin" | "mocha" => Some(Self {
                accent: (203, 166, 247, 255), // #CBA6F7
                background: (30, 30, 46, 195),
                pill: (49, 50, 68, 222),
                text: (205, 214, 244, 255),
                muted: (147, 153, 178, 255),
                danger: (243, 139, 168, 255),
                warning: (249, 226, 175, 255),
                vpn: (137, 220, 235, 255),
            }),
            "rose-pine" | "rosepine" => Some(Self {
                accent: (235, 188, 186, 255), // #EBBCBA
                background: (25, 23, 36, 195),
                pill: (38, 35, 58, 222),
                text: (224, 222, 244, 255),
                muted: (144, 140, 170, 255),
                danger: (235, 111, 146, 255),
                warning: (246, 193, 119, 255),
                vpn: (156, 207, 216, 255),
            }),
            "nord" => Some(Self {
                accent: (136, 192, 208, 255), // #88C0D0
                background: (46, 52, 64, 195),
                pill: (59, 66, 82, 222),
                text: (236, 239, 244, 255),
                muted: (165, 177, 196, 255),
                danger: (191, 97, 106, 255),
                warning: (235, 203, 139, 255),
                vpn: (143, 188, 187, 255),
            }),
            "emerald" | "green" => Some(Self {
                accent: (52, 211, 153, 255), // #34D399
                background: (15, 23, 21, 185),
                pill: (26, 38, 34, 222),
                text: base_text,
                muted: (148, 168, 160, 255),
                danger: base_danger,
                warning: base_warning,
                vpn: base_vpn,
            }),
            "crimson" | "red" => Some(Self {
                accent: (244, 63, 94, 255), // #F43F5E
                background: (24, 18, 20, 185),
                pill: (40, 30, 34, 222),
                text: base_text,
                muted: (168, 152, 158, 255),
                danger: (251, 113, 133, 255),
                warning: base_warning,
                vpn: base_vpn,
            }),
            _ => None,
        }
    }

    pub fn accent_rgb(self) -> Rgb {
        (self.accent.0, self.accent.1, self.accent.2)
    }

    pub fn danger_rgb(self) -> Rgb {
        (self.danger.0, self.danger.1, self.danger.2)
    }

    pub fn accent_border(self) -> Rgba {
        (self.accent.0, self.accent.1, self.accent.2, 95)
    }

    pub fn danger_border(self) -> Rgba {
        (self.danger.0, self.danger.1, self.danger.2, 120)
    }

    pub fn pill_idle(self) -> Rgba {
        let a = (self.pill.3 as f32 * 0.88).round().clamp(0.0, 255.0) as u8;
        (self.pill.0, self.pill.1, self.pill.2, a)
    }

    /// Picks high-contrast dark or light text for labels drawn over `self.accent`.
    pub fn contrast_on_accent(self) -> Rgba {
        let lum = 0.299 * self.accent.0 as f32
            + 0.587 * self.accent.1 as f32
            + 0.114 * self.accent.2 as f32;
        if lum >= 140.0 {
            (18, 18, 20, 255)
        } else {
            (245, 245, 248, 255)
        }
    }
}

/// Top-level Astatine configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Config {
    pub colors: Colors,
}

const DEFAULT_CONFIG_TEMPLATE: &str = "\
# Astatine configuration (~/.config/astatine/config.toml)
# Changes saved here are hot-reloaded automatically while Astatine is running.
#
# Built-in presets:
#   \"gold\" (default), \"tokyo-night\", \"catppuccin\", \"rose-pine\",
#   \"nord\", \"emerald\", \"crimson\"
theme = \"gold\"

# Optional per-color overrides (#RGB, #RGBA, #RRGGBB, or #RRGGBBAA).
# Uncomment any line below to override the active preset.
[colors]
# accent = \"#D4AF37\"       # Cat, labels, active workspace, progress bar & icons
# background = \"#121212AA\" # Floating bar background
# pill = \"#202024DA\"       # Pill background
# text = \"#F2F2F2\"         # Primary text
# muted = \"#9B9BA6\"        # Secondary / muted text
# danger = \"#E54B4B\"       # Low battery & offline alert
# warning = \"#E8AD44\"      # Limited connectivity warning
# vpn = \"#78D2E1\"          # Active VPN indicator badge
";

/// Resolves `$XDG_CONFIG_HOME/astatine/config.toml` or `$HOME/.config/astatine/config.toml`.
pub fn config_path() -> Option<PathBuf> {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("astatine").join("config.toml"));
        }
    }
    let home = env::var("HOME").ok()?;
    let trimmed = home.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(
        PathBuf::from(trimmed)
            .join(".config")
            .join("astatine")
            .join("config.toml"),
    )
}

/// Parses a configuration file string. Unknown keys or invalid hex values are ignored safely.
pub fn parse_config(raw: &str) -> Config {
    let mut cfg = Config::default();
    let mut section = String::new();
    let mut pending_overrides: Vec<(String, String)> = Vec::new();

    for raw_line in raw.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = unquote(v.trim());

        if key == "theme" && (section.is_empty() || section == "colors") {
            if let Some(preset) = Colors::preset(val) {
                cfg.colors = preset;
            }
        } else if section.is_empty() || section == "colors" {
            pending_overrides.push((key, val.to_string()));
        }
    }

    // Apply explicit color overrides after `theme` so key ordering never matters.
    for (key, val) in pending_overrides {
        let Some(rgba) = parse_hex_color(&val) else {
            continue;
        };
        match key.as_str() {
            "accent" | "primary" | "color" => cfg.colors.accent = rgba,
            "background" | "bg" => cfg.colors.background = rgba,
            "pill" | "pill_bg" | "surface" => cfg.colors.pill = rgba,
            "text" | "fg" | "foreground" => cfg.colors.text = rgba,
            "muted" | "subtext" => cfg.colors.muted = rgba,
            "danger" | "error" | "alert" => cfg.colors.danger = rgba,
            "warning" | "warn" => cfg.colors.warning = rgba,
            "vpn" => cfg.colors.vpn = rgba,
            _ => {}
        }
    }

    cfg
}

/// Strips `#` comments without mangling `#HEX` values inside quotes or directly after `=`.
fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'"' if !in_single => in_double = !in_double,
            b'\'' if !in_double => in_single = !in_single,
            b'#' if !in_single && !in_double => {
                // Allow unquoted `accent = #D4AF37` when `#` is followed by hex digits after `=`.
                let before = line[..i].trim_end();
                if before.ends_with('=') {
                    continue;
                }
                return &line[..i];
            }
            _ => {}
        }
    }
    line
}

fn unquote(s: &str) -> &str {
    let bytes = s.as_bytes();
    if bytes.len() >= 2
        && ((bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\''))
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

/// Parses `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` (leading `#` optional).
pub fn parse_hex_color(input: &str) -> Option<Rgba> {
    let hex = input.trim().strip_prefix('#').unwrap_or(input.trim());
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some((r, g, b, 255))
        }
        4 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            let a = u8::from_str_radix(&hex[3..4], 16).ok()? * 17;
            Some((r, g, b, a))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some((r, g, b, 255))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some((r, g, b, a))
        }
        _ => None,
    }
}

fn ensure_default_file(path: &Path) {
    if path.exists() {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, DEFAULT_CONFIG_TEMPLATE);
}

fn read_config_from(path: &Path) -> (Config, Option<SystemTime>) {
    let mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
    let cfg = fs::read_to_string(path)
        .map(|s| parse_config(&s))
        .unwrap_or_default();
    (cfg, mtime)
}

/// Lightweight mtime-based hot-reloader for `~/.config/astatine/config.toml`.
pub struct ConfigWatcher {
    path: Option<PathBuf>,
    last_modified: Option<SystemTime>,
    current: Config,
}

impl ConfigWatcher {
    /// Creates the default config file if missing and loads the initial configuration.
    pub fn load_and_init() -> Self {
        let path = config_path();
        if let Some(ref p) = path {
            ensure_default_file(p);
            let (current, last_modified) = read_config_from(p);
            Self {
                path,
                last_modified,
                current,
            }
        } else {
            Self {
                path: None,
                last_modified: None,
                current: Config::default(),
            }
        }
    }

    pub fn config(&self) -> Config {
        self.current
    }

    /// Re-reads the config file if its modification time changed.
    /// Returns `Some(config)` only when the parsed values actually changed.
    pub fn reload_if_changed(&mut self) -> Option<Config> {
        let path = self.path.as_ref()?;
        let mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
        if mtime == self.last_modified {
            return None;
        }
        self.last_modified = mtime;
        let next = fs::read_to_string(path)
            .map(|s| parse_config(&s))
            .unwrap_or_default();
        if next != self.current {
            self.current = next;
            Some(next)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_formats_and_rejects_invalid() {
        assert_eq!(parse_hex_color("#fff"), Some((255, 255, 255, 255)));
        assert_eq!(parse_hex_color("#0f8a"), Some((0, 255, 136, 170)));
        assert_eq!(parse_hex_color("#D4AF37"), Some((212, 175, 55, 255)));
        assert_eq!(parse_hex_color("121212aa"), Some((18, 18, 18, 170)));
        assert_eq!(parse_hex_color("#12345"), None);
        assert_eq!(parse_hex_color("#zzzzzz"), None);
    }

    #[test]
    fn parses_preset_with_overrides_and_comments() {
        let raw = r##"
            # Full theme with custom accent
            [colors]
            accent = "#00FFCC" # bright mint
            background = #101018CC # unquoted hex with trailing comment
            danger = "not-a-color"

            theme = "nord"
        "##;
        let cfg = parse_config(raw);
        let nord = Colors::preset("nord").unwrap();
        assert_eq!(cfg.colors.accent, (0, 255, 204, 255));
        assert_eq!(cfg.colors.background, (16, 16, 24, 204));
        assert_eq!(cfg.colors.pill, nord.pill);
        assert_eq!(cfg.colors.danger, nord.danger);
    }

    #[test]
    fn contrast_text_adapts_to_accent_luminance() {
        let mut colors = Colors::default();
        colors.accent = (212, 175, 55, 255); // bright gold -> dark text
        assert_eq!(colors.contrast_on_accent(), (18, 18, 20, 255));

        colors.accent = (40, 20, 120, 255); // dark indigo -> light text
        assert_eq!(colors.contrast_on_accent(), (245, 245, 248, 255));
    }

    #[test]
    fn default_template_parses_to_default_config() {
        assert_eq!(parse_config(DEFAULT_CONFIG_TEMPLATE), Config::default());
    }
}
