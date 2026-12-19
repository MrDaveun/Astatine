//! User configuration loaded from `~/.config/astatine/config.toml` (pure Rust, zero extra crates).
//!
//! Supports built-in color presets (`theme = "..."`), per-color hex overrides under `[colors]`,
//! layout tuning under `[bar]`, module toggles under `[modules]`, music island behavior under
//! `[island]`, and animation controls under `[animations]`. Automatically creates a commented
//! default file on first run and hot-reloads whenever the file is saved.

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

        let name = name.trim();
        if eq_any_ci(name, &["gold", "default", "astatine"]) {
            Some(Self {
                accent: (212, 175, 55, 255), // #D4AF37
                background: (18, 18, 18, 170),
                pill: (32, 32, 36, 218),
                text: base_text,
                muted: base_muted,
                danger: base_danger,
                warning: base_warning,
                vpn: base_vpn,
            })
        } else if eq_any_ci(name, &["tokyo-night", "tokyonight"]) {
            Some(Self {
                accent: (122, 162, 247, 255), // #7AA2F7
                background: (26, 27, 38, 195),
                pill: (36, 40, 59, 224),
                text: (192, 202, 245, 255),
                muted: (130, 140, 184, 255),
                danger: (247, 118, 142, 255),
                warning: (224, 175, 104, 255),
                vpn: (125, 207, 255, 255),
            })
        } else if eq_any_ci(name, &["catppuccin", "mocha"]) {
            Some(Self {
                accent: (203, 166, 247, 255), // #CBA6F7
                background: (30, 30, 46, 195),
                pill: (49, 50, 68, 222),
                text: (205, 214, 244, 255),
                muted: (147, 153, 178, 255),
                danger: (243, 139, 168, 255),
                warning: (249, 226, 175, 255),
                vpn: (137, 220, 235, 255),
            })
        } else if eq_any_ci(name, &["rose-pine", "rosepine"]) {
            Some(Self {
                accent: (235, 188, 186, 255), // #EBBCBA
                background: (25, 23, 36, 195),
                pill: (38, 35, 58, 222),
                text: (224, 222, 244, 255),
                muted: (144, 140, 170, 255),
                danger: (235, 111, 146, 255),
                warning: (246, 193, 119, 255),
                vpn: (156, 207, 216, 255),
            })
        } else if name.eq_ignore_ascii_case("nord") {
            Some(Self {
                accent: (136, 192, 208, 255), // #88C0D0
                background: (46, 52, 64, 195),
                pill: (59, 66, 82, 222),
                text: (236, 239, 244, 255),
                muted: (165, 177, 196, 255),
                danger: (191, 97, 106, 255),
                warning: (235, 203, 139, 255),
                vpn: (143, 188, 187, 255),
            })
        } else if eq_any_ci(name, &["emerald", "green"]) {
            Some(Self {
                accent: (52, 211, 153, 255), // #34D399
                background: (15, 23, 21, 185),
                pill: (26, 38, 34, 222),
                text: base_text,
                muted: (148, 168, 160, 255),
                danger: base_danger,
                warning: base_warning,
                vpn: base_vpn,
            })
        } else if eq_any_ci(name, &["crimson", "red"]) {
            Some(Self {
                accent: (244, 63, 94, 255), // #F43F5E
                background: (24, 18, 20, 185),
                pill: (40, 30, 34, 222),
                text: base_text,
                muted: (168, 152, 158, 255),
                danger: (251, 113, 133, 255),
                warning: base_warning,
                vpn: base_vpn,
            })
        } else {
            None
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

/// Floating bar geometry and spacing options (`[bar]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarConfig {
    /// Gap between the top screen edge and the floating bar, in pixels (`0..=48`).
    pub margin_top: i32,
    /// Horizontal margin on the left and right edges, in pixels (`0..=64`).
    pub margin_sides: i32,
    /// Corner radius of the outer floating bar, in pixels (`0..=17`).
    pub radius: u8,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            margin_top: 6,
            margin_sides: 10,
            radius: 12,
        }
    }
}

/// Visibility toggles for individual bar widgets (`[modules]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModulesConfig {
    pub cat: bool,
    pub metrics: bool,
    pub workspaces: bool,
    pub island: bool,
    pub network: bool,
    pub battery: bool,
    pub clock: bool,
}

impl Default for ModulesConfig {
    fn default() -> Self {
        Self {
            cat: true,
            metrics: true,
            workspaces: true,
            island: true,
            network: true,
            battery: true,
            clock: true,
        }
    }
}

/// How the center music island expands into its rectangular card view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandMode {
    /// Expand smoothly on pointer hover (also supports click-to-pin).
    Hover,
    /// Expand only when clicking the music pill body.
    Click,
    /// Always show the expanded rectangular card whenever a track is active.
    Always,
    /// Stay compact inside the floating bar.
    Never,
}

impl ExpandMode {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        if raw.eq_ignore_ascii_case("hover") {
            Some(Self::Hover)
        } else if eq_any_ci(raw, &["click", "toggle"]) {
            Some(Self::Click)
        } else if eq_any_ci(raw, &["always", "expanded"]) {
            Some(Self::Always)
        } else if eq_any_ci(raw, &["never", "compact", "off"]) {
            Some(Self::Never)
        } else {
            None
        }
    }
}

/// Center multitasking island behavior (`[island]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IslandConfig {
    /// Expansion trigger into the rectangular card view.
    pub expand: ExpandMode,
    /// Fetch and draw blurred MPRIS album artwork inside the island.
    pub album_art: bool,
    /// Draw the bottom playback progress bar.
    pub show_progress: bool,
    /// Show the elapsed / total track timestamp.
    pub show_time: bool,
}

impl Default for IslandConfig {
    fn default() -> Self {
        Self {
            expand: ExpandMode::Hover,
            album_art: true,
            show_progress: true,
            show_time: true,
        }
    }
}

/// Motion and animation tuning (`[animations]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationsConfig {
    /// Enable smooth island morphing, workspace sliding, and cross-fade transitions.
    pub enabled: bool,
    /// Global animation speed multiplier (`0.25..=3.0`, default `1.0`).
    pub speed: f32,
}

impl Default for AnimationsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            speed: 1.0,
        }
    }
}

/// Top-level Astatine configuration.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Config {
    pub colors: Colors,
    pub bar: BarConfig,
    pub modules: ModulesConfig,
    pub island: IslandConfig,
    pub animations: AnimationsConfig,
}

pub const DEFAULT_CONFIG_TEMPLATE: &str = "\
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
# background = \"#121212AA\" # Floating bar background (alpha controls glass translucency)
# pill = \"#202024DA\"       # Pill background
# text = \"#F2F2F2\"         # Primary text
# muted = \"#9B9BA6\"        # Secondary / muted text
# danger = \"#E54B4B\"       # Low battery & offline alert
# warning = \"#E8AD44\"      # Limited connectivity warning
# vpn = \"#78D2E1\"          # Active VPN indicator badge

# Floating bar geometry (in pixels).
[bar]
margin_top = 6
margin_sides = 10
radius = 12

# Toggle individual bar widgets on or off.
[modules]
cat = true
metrics = true
workspaces = true
island = true
network = true
battery = true
clock = true

# Center music island behavior.
# expand modes: \"hover\" (default), \"click\", \"always\", \"never\"
[island]
expand = \"hover\"
album_art = true
show_progress = true
show_time = true

# Animation & transition controls.
[animations]
enabled = true
speed = 1.0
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

/// Parses a configuration file string. Unknown keys or invalid values are ignored safely.
pub fn parse_config(raw: &str) -> Config {
    let mut cfg = Config::default();
    let mut section = "";
    let mut pending_color_overrides: Vec<(&str, &str)> = Vec::new();

    for raw_line in raw.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = unquote(v.trim());

        if section.is_empty() || section.eq_ignore_ascii_case("colors") {
            if key.eq_ignore_ascii_case("theme") {
                if let Some(preset) = Colors::preset(val) {
                    cfg.colors = preset;
                }
            } else {
                pending_color_overrides.push((key, val));
            }
        } else if section.eq_ignore_ascii_case("bar") {
            if key.eq_ignore_ascii_case("margin_top") {
                if let Ok(v) = val.parse::<i32>() {
                    cfg.bar.margin_top = v.clamp(0, 48);
                }
            } else if eq_any_ci(key, &["margin_sides", "margin_x"]) {
                if let Ok(v) = val.parse::<i32>() {
                    cfg.bar.margin_sides = v.clamp(0, 64);
                }
            } else if eq_any_ci(key, &["radius", "corner_radius"]) {
                if let Ok(v) = val.parse::<i32>() {
                    cfg.bar.radius = v.clamp(0, 17) as u8;
                }
            }
        } else if section.eq_ignore_ascii_case("modules") {
            if let Some(flag) = parse_bool(val) {
                if key.eq_ignore_ascii_case("cat") {
                    cfg.modules.cat = flag;
                } else if eq_any_ci(key, &["metrics", "cpu_ram"]) {
                    cfg.modules.metrics = flag;
                } else if eq_any_ci(key, &["workspaces", "ws"]) {
                    cfg.modules.workspaces = flag;
                } else if eq_any_ci(key, &["island", "music"]) {
                    cfg.modules.island = flag;
                } else if eq_any_ci(key, &["network", "net"]) {
                    cfg.modules.network = flag;
                } else if eq_any_ci(key, &["battery", "bat"]) {
                    cfg.modules.battery = flag;
                } else if eq_any_ci(key, &["clock", "time"]) {
                    cfg.modules.clock = flag;
                }
            }
        } else if eq_any_ci(section, &["island", "music"]) {
            if eq_any_ci(key, &["expand", "expand_mode"]) {
                if let Some(mode) = ExpandMode::parse(val) {
                    cfg.island.expand = mode;
                }
            } else if eq_any_ci(key, &["album_art", "cover", "art"]) {
                if let Some(flag) = parse_bool(val) {
                    cfg.island.album_art = flag;
                }
            } else if eq_any_ci(key, &["show_progress", "progress"]) {
                if let Some(flag) = parse_bool(val) {
                    cfg.island.show_progress = flag;
                }
            } else if eq_any_ci(key, &["show_time", "timestamp"]) {
                if let Some(flag) = parse_bool(val) {
                    cfg.island.show_time = flag;
                }
            }
        } else if eq_any_ci(section, &["animations", "animation"]) {
            if eq_any_ci(key, &["enabled", "enable"]) {
                if let Some(flag) = parse_bool(val) {
                    cfg.animations.enabled = flag;
                }
            } else if eq_any_ci(key, &["speed", "scale"]) {
                if let Ok(v) = val.parse::<f32>() {
                    if v.is_finite() {
                        cfg.animations.speed = v.clamp(0.25, 3.0);
                    }
                }
            }
        }
    }

    // Apply explicit color overrides after `theme` so key ordering never matters.
    for (key, val) in pending_color_overrides {
        let Some(rgba) = parse_hex_color(val) else {
            continue;
        };
        if eq_any_ci(key, &["accent", "primary", "color"]) {
            cfg.colors.accent = rgba;
        } else if eq_any_ci(key, &["background", "bg"]) {
            cfg.colors.background = rgba;
        } else if eq_any_ci(key, &["pill", "pill_bg", "surface"]) {
            cfg.colors.pill = rgba;
        } else if eq_any_ci(key, &["text", "fg", "foreground"]) {
            cfg.colors.text = rgba;
        } else if eq_any_ci(key, &["muted", "subtext"]) {
            cfg.colors.muted = rgba;
        } else if eq_any_ci(key, &["danger", "error", "alert"]) {
            cfg.colors.danger = rgba;
        } else if eq_any_ci(key, &["warning", "warn"]) {
            cfg.colors.warning = rgba;
        } else if key.eq_ignore_ascii_case("vpn") {
            cfg.colors.vpn = rgba;
        }
    }

    cfg
}

fn eq_any_ci(s: &str, candidates: &[&str]) -> bool {
    candidates.iter().any(|c| s.eq_ignore_ascii_case(c))
}

fn parse_bool(raw: &str) -> Option<bool> {
    let raw = raw.trim();
    if eq_any_ci(raw, &["true", "yes", "on", "1"]) {
        Some(true)
    } else if eq_any_ci(raw, &["false", "no", "off", "0"]) {
        Some(false)
    } else {
        None
    }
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
    fn parses_bar_modules_island_and_animations_sections() {
        let raw = r#"
            theme = "catppuccin"

            [bar]
            margin_top = 12
            margin_sides = 999
            radius = 16

            [modules]
            cat = false
            metrics = true
            workspaces = false
            island = true
            network = true
            battery = false
            clock = true

            [island]
            expand = "click"
            album_art = false
            show_progress = false
            show_time = false

            [animations]
            enabled = false
            speed = 2.5
        "#;
        let cfg = parse_config(raw);
        assert_eq!(cfg.bar.margin_top, 12);
        assert_eq!(cfg.bar.margin_sides, 64); // clamped
        assert_eq!(cfg.bar.radius, 16);
        assert!(!cfg.modules.cat);
        assert!(!cfg.modules.workspaces);
        assert!(!cfg.modules.battery);
        assert!(cfg.modules.network);
        assert_eq!(cfg.island.expand, ExpandMode::Click);
        assert!(!cfg.island.album_art);
        assert!(!cfg.island.show_progress);
        assert!(!cfg.island.show_time);
        assert!(!cfg.animations.enabled);
        assert!((cfg.animations.speed - 2.5).abs() < f32::EPSILON);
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
