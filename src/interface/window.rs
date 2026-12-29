use std::fmt::Write as _;
use std::time::{Duration, Instant};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::EventLoop,
        calloop_wayland_source::WaylandSource,
        client::{
            globals::registry_queue_init,
            protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
            Connection, Dispatch, QueueHandle, WEnum,
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        pointer::{PointerEvent, PointerEventKind, PointerHandler, BTN_LEFT},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

use super::audio::{
    draw_mic_icon, draw_speaker_icon, AudioPanel, AudioPanelAction, MIC_ICON_W, SPEAKER_ICON_W,
};
use super::battery::draw_battery_colored;
use super::card::{scale_alpha, CardSpring, HitRect};
use super::cat::{draw_cat_animated, CatAnimator};
use super::clock::ClockPanel;
use super::island::Island;
use super::keyboard::{draw_keyboard_icon, ICON_WIDTH as KEYBOARD_ICON_WIDTH};
use super::launcher::{draw_search_icon, LauncherKeyOutcome, LauncherPanel};
use super::metrics::MetricsPanel;
use super::network::{draw_network_colored, ICON_WIDTH as NETWORK_ICON_WIDTH};
use super::network_panel::NetworkPanel;
use super::pixels::rgba_to_argb;
use super::power::{draw_power_icon, PowerPanel};
use super::text::TextRenderer;
use super::weather::{draw_weather_icon, ICON_WIDTH as WEATHER_ICON_WIDTH};
use crate::data::apps::{self, KEY_LEFTSHIFT, KEY_RIGHTSHIFT};
use crate::data::audio::{AudioController, AudioState};
use crate::data::battery::{battery_info, Battery};
use crate::data::cat::{state_cat, State};
use crate::data::clock::{use_pt_br, write_clock_time_fmt, write_date_short};
use crate::data::config::{BarPosition, Colors, Config, ConfigWatcher, ModulesConfig, Rgba};
use crate::data::cpu::CpuSampler;
use crate::data::keyboard::{self, KeyboardLayout};
use crate::data::network::{network_details, network_info, NetworkKind, NetworkStatus};
use crate::data::ram::{ram_details, ram_percent};
use crate::data::weather::{WeatherData, WeatherLoader};
use crate::data::workspaces::{self, Workspace};

// ---- Compact bar measurements (in pixels) ----
const HEIGHT: u32 = 34;
const PADDING_X: f32 = 8.0;
const PILL_HEIGHT: f32 = 24.0;
const PILL_PAD_X: f32 = 9.0;
const PILL_GAP: f32 = 6.0;
const METRICS_PILL_X: f32 = 50.0;
const DIVIDER_GAP: f32 = 7.0;
const LABEL_VALUE_GAP: f32 = 4.0;
const BATTERY_ICON_SCALE: f32 = 0.76;
const BATTERY_TEXT_GAP: f32 = 5.0;
const NETWORK_ICON_SCALE: f32 = 0.84;
const WEATHER_ICON_SCALE: f32 = 0.88;
const WEATHER_TEXT_GAP: f32 = 4.0;
const AUDIO_ICON_SCALE: f32 = 0.84;
const AUDIO_TEXT_GAP: f32 = 4.0;
const KBD_ICON_SCALE: f32 = 0.82;
const KBD_TEXT_GAP: f32 = 4.5;
const POWER_ICON_SCALE: f32 = 0.86;
const WS_ITEM_W: f32 = 20.0;
const WS_ITEM_H: f32 = 18.0;
const WS_ITEM_GAP: f32 = 2.0;
const WS_PILL_PAD_X: f32 = 4.0;
const WS_LERP_SPEED: f32 = 18.0;
const ISLAND_MARGIN_X: f32 = 10.0;
const BTN_RIGHT: u32 = 0x111;
#[cfg(test)]
const RADIUS: f32 = 12.0;

// ---- Refresh intervals ----
const ANIM_FRAME_INTERVAL: Duration = Duration::from_millis(16);
const WORKSPACE_POLL_INTERVAL: Duration = Duration::from_millis(250);
const METRICS_POLL_INTERVAL: Duration = Duration::from_secs(1);

// ---- Cat placement: (CAT_X, CAT_BASE_Y) is where the cat's feet land ----
const CAT_X: f32 = 26.0;
const CAT_BASE_Y: f32 = 26.5;
const CAT_SCALE: f32 = 0.13;

// ---- Typography ----
const CLOCK_FONT_SIZE: f32 = 12.5;
const METRIC_FONT_SIZE: f32 = 11.2;
const WS_FONT_SIZE: f32 = 10.8;

// ---- Neutral structural colors (RGBA) ----
const PILL_BORDER: (u8, u8, u8, u8) = (255, 255, 255, 30);
const DIVIDER_COLOR: (u8, u8, u8, u8) = (255, 255, 255, 36);
const HOVER_BG: (u8, u8, u8, u8) = (255, 255, 255, 28);

#[derive(Debug, Clone, Copy)]
struct WsHit {
    id: i32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl WsHit {
    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct PillHits {
    launcher: Option<HitRect>,
    metrics: Option<(f32, f32, f32, f32)>,
    weather: Option<HitRect>,
    mic: Option<HitRect>,
    speaker: Option<HitRect>,
    audio_pill: Option<HitRect>,
    keyboard: Option<HitRect>,
    network: Option<HitRect>,
    clock: Option<HitRect>,
    power: Option<HitRect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoveredPill {
    Launcher,
    Metrics,
    Weather,
    Audio,
    Keyboard,
    Network,
    Clock,
    Power,
}

/// Bar state. Holds everything the window needs.
struct Bar {
    registry_state: RegistryState,
    compositor: CompositorState,
    output_state: OutputState,
    seat_state: SeatState,
    pointer: Option<wl_pointer::WlPointer>,
    wl_keyboard: Option<wl_keyboard::WlKeyboard>,
    kbd_shift: bool,
    kbd_caps: bool,
    kbd_interactivity: KeyboardInteractivity,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    width: u32,
    height: u32,
    pixmap: Option<Pixmap>,
    text: TextRenderer,
    island: Island,
    launcher_panel: LauncherPanel,
    launcher_expand: CardSpring,
    metrics_panel: MetricsPanel,
    clock_panel: ClockPanel,
    audio_panel: AudioPanel,
    network_panel: NetworkPanel,
    power_panel: PowerPanel,
    hits: PillHits,
    hovered_pill: Option<HoveredPill>,
    metrics_hit: Option<(f32, f32, f32, f32)>,
    metrics_hovered: bool,
    exit: bool,
    configured: bool,
    start: Instant,
    last_draw: Instant,
    last_sample: Instant,
    last_ws_poll: Instant,
    cpu: CpuSampler,
    cat_state: State,
    cat_anim: CatAnimator,
    workspaces: Vec<Workspace>,
    ws_hits: Vec<WsHit>,
    hovered_ws: Option<i32>,
    ws_indicator_x: Option<f32>,
    ws_indicator_target: Option<f32>,
    weather_loader: WeatherLoader,
    weather_text: String,
    audio_ctrl: AudioController,
    audio_state: AudioState,
    speaker_text: String,
    mic_text: String,
    keyboard: Option<KeyboardLayout>,
    battery: Option<Battery>,
    battery_text: String,
    network: NetworkStatus,
    config_watcher: ConfigWatcher,
    config: Config,
    colors: Colors,
    requested_height: u32,
    clock_text: String,
    cpu_text: String,
    ram_text: String,
    temp_text: String,
}

/// Builds the outline of a rectangle with rounded corners.
pub(super) fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let k = 0.552_284_8 * r; // constant that approximates a quarter circle
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Paints a filled rounded pill with a crisp 1 px border.
#[allow(clippy::too_many_arguments)]
fn draw_pill(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill: (u8, u8, u8, u8),
    border: (u8, u8, u8, u8),
) {
    let Some(path) = rounded_rect(x, y, w, h, h * 0.5) else {
        return;
    };
    let mut fill_paint = Paint::default();
    fill_paint.set_color_rgba8(fill.0, fill.1, fill.2, fill.3);
    fill_paint.anti_alias = true;
    pixmap.fill_path(&path, &fill_paint, FillRule::Winding, Transform::identity(), None);

    let mut stroke_paint = Paint::default();
    stroke_paint.set_color_rgba8(border.0, border.1, border.2, border.3);
    stroke_paint.anti_alias = true;
    let stroke = Stroke {
        width: 1.0,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &stroke_paint, &stroke, Transform::identity(), None);
}

fn fill_rect_rounded(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: (u8, u8, u8, u8),
) {
    let Some(path) = rounded_rect(x, y, w, h, r) else {
        return;
    };
    let mut p = Paint::default();
    p.set_color_rgba8(color.0, color.1, color.2, color.3);
    p.anti_alias = true;
    pixmap.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
}

/// Paints the rounded, translucent bar background inside the `[bar_y, bar_y + HEIGHT)` strip.
fn paint_background_at(pixmap: &mut Pixmap, bar_y: f32, bg: Rgba, radius: f32) {
    let w = pixmap.width() as f32;
    let h = (HEIGHT as f32).min(pixmap.height() as f32);
    let r = radius.clamp(0.0, h * 0.5);
    let Some(path) = rounded_rect(0.0, bar_y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(bg.0, bg.1, bg.2, bg.3);
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

/// Paints the rounded, translucent bar background inside the top `HEIGHT` strip.
#[cfg(test)]
fn paint_background_with_radius(pixmap: &mut Pixmap, bg: Rgba, radius: f32) {
    paint_background_at(pixmap, 0.0, bg, radius);
}

#[cfg(test)]
fn paint_background(pixmap: &mut Pixmap, bg: Rgba) {
    paint_background_with_radius(pixmap, bg, RADIUS);
}

/// Formats a percentage clamped to `0..=100` into `buf` without allocating.
fn format_percent(buf: &mut String, value: f32) {
    buf.clear();
    let pct = value.clamp(0.0, 100.0).round() as u32;
    let _ = write!(buf, "{pct}%");
}

/// Formats an `i32` into a stack buffer without allocating.
fn fmt_i32(n: i32, buf: &mut [u8; 12]) -> &str {
    let neg = n < 0;
    let mut v = n.unsigned_abs();
    let mut i = buf.len();
    if v == 0 {
        i -= 1;
        buf[i] = b'0';
    } else {
        while v > 0 {
            i -= 1;
            buf[i] = b'0' + (v % 10) as u8;
            v /= 10;
        }
    }
    if neg {
        i -= 1;
        buf[i] = b'-';
    }
    std::str::from_utf8(&buf[i..]).unwrap_or("")
}

/// Formats a battery percentage string into `buf` without allocating.
fn format_battery_text(buf: &mut String, battery: Option<&Battery>) {
    buf.clear();
    if let Some(bat) = battery {
        let pct = bat
            .percent
            .trim()
            .parse::<f32>()
            .unwrap_or(0.0)
            .clamp(0.0, 100.0)
            .round() as u32;
        let _ = write!(buf, "{pct}%");
    }
}

/// Draws the left `[CPU | RAM]` and `[Workspaces]` pills plus the right `[Network | Battery]`
/// (or standalone `[Network]` on desktops without a battery) and `[Clock]` pills.
/// Only the animated cat sits outside a pill.
/// Returns the safe horizontal bounds `(min_x, max_x)` available for the center island.
struct ExtraSideData<'a> {
    bar_y: f32,
    weather: Option<(&'a WeatherData, &'a str)>,
    audio: AudioState,
    speaker_text: &'a str,
    mic_text: &'a str,
    keyboard: Option<&'a KeyboardLayout>,
    show_temp: bool,
    temp_text: &'a str,
    hovered_pill: Option<HoveredPill>,
    launcher_open: bool,
    launcher_expand: f32,
    launcher_query: &'a str,
    pt_br: bool,
    defer_launcher: bool,
    clock_open: bool,
    audio_open: bool,
    network_open: bool,
    power_open: bool,
    hits: Option<&'a mut PillHits>,
}

impl Default for ExtraSideData<'_> {
    fn default() -> Self {
        Self {
            bar_y: 0.0,
            weather: None,
            audio: AudioState::default(),
            speaker_text: "",
            mic_text: "",
            keyboard: None,
            show_temp: false,
            temp_text: "",
            hovered_pill: None,
            launcher_open: false,
            launcher_expand: 0.0,
            launcher_query: "",
            pt_br: false,
            defer_launcher: false,
            clock_open: false,
            audio_open: false,
            network_open: false,
            power_open: false,
            hits: None,
        }
    }
}

/// Draws the search magnifying-glass pill that smoothly expands sideways into a search bar on hover.
#[allow(clippy::too_many_arguments)]
fn draw_search_pill(
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    x: f32,
    pill_y: f32,
    bar_y: f32,
    bar_h: f32,
    max_right: f32,
    expand: f32,
    hovered: bool,
    open: bool,
    query: &str,
    pt_br: bool,
    colors: &Colors,
) -> HitRect {
    let e = expand.clamp(0.0, 1.0);
    let max_w = (max_right - x).max(PILL_HEIGHT).min(310.0);
    let pill_w = PILL_HEIGHT + (max_w - PILL_HEIGHT) * e;
    let center_y = bar_y + bar_h * 0.5;

    let (base_fill, base_border) = pill_style(colors, hovered, open, PILL_BORDER);
    let fill = if e > 0.01 && !open {
        let boost = (e * 12.0).round() as u8;
        (
            base_fill.0.saturating_add(boost),
            base_fill.1.saturating_add(boost),
            base_fill.2.saturating_add(boost + 2),
            base_fill.3.max(228),
        )
    } else {
        base_fill
    };
    let border = if open {
        colors.accent_border()
    } else {
        let ab = colors.accent_border();
        (
            (base_border.0 as f32 + (ab.0 as f32 - base_border.0 as f32) * e).round() as u8,
            (base_border.1 as f32 + (ab.1 as f32 - base_border.1 as f32) * e).round() as u8,
            (base_border.2 as f32 + (ab.2 as f32 - base_border.2 as f32) * e).round() as u8,
            (base_border.3 as f32 + (ab.3 as f32 - base_border.3 as f32) * e).round() as u8,
        )
    };

    draw_pill(pixmap, x, pill_y, pill_w, PILL_HEIGHT, fill, border);

    let icon_cx = x + PILL_HEIGHT * 0.5;
    let icon_col = if hovered || open || e > 0.15 {
        colors.accent
    } else {
        colors.muted
    };
    draw_search_icon(pixmap, icon_cx, center_y, 0.84, icon_col);

    // Fade/slide placeholder or live query text inside the expanding bar.
    let text_alpha = ((e - 0.14) / 0.86).clamp(0.0, 1.0);
    if text_alpha > 0.01 && pill_w > PILL_HEIGHT + 28.0 {
        let text_x = x + 26.0 + (1.0 - text_alpha) * 4.0;
        let clip_l = (x + 22.0).floor() as i32;
        let clip_r = (x + pill_w - 10.0).ceil() as i32;
        if clip_r > clip_l + 6 {
            let base = bar_y + text.centered_baseline(bar_h, METRIC_FONT_SIZE);
            let (label, color) = if !query.is_empty() {
                (query, scale_alpha(colors.text, text_alpha))
            } else {
                let ph = if pt_br {
                    "Buscar programas..."
                } else {
                    "Search apps..."
                };
                (ph, scale_alpha(colors.muted, text_alpha * 0.88))
            };
            text.draw_baseline_clipped(
                pixmap,
                label,
                text_x,
                base,
                METRIC_FONT_SIZE,
                color,
                clip_l,
                clip_r,
            );
        }
    }

    HitRect::new(x, pill_y, pill_w, PILL_HEIGHT)
}

fn pill_style(colors: &Colors, hovered: bool, open: bool, default_border: Rgba) -> (Rgba, Rgba) {
    let border = if open {
        colors.accent_border()
    } else if hovered {
        (255, 255, 255, 62)
    } else {
        default_border
    };
    let fill = if hovered && !open {
        (
            colors.pill.0.saturating_add(10),
            colors.pill.1.saturating_add(10),
            colors.pill.2.saturating_add(12),
            colors.pill.3,
        )
    } else {
        colors.pill
    };
    (fill, border)
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn paint_side_pills(
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    clock: &str,
    cpu_val: &str,
    ram_val: &str,
    workspaces_list: &[Workspace],
    ws_hits: &mut Vec<WsHit>,
    hovered_ws: Option<i32>,
    ws_indicator_x: &mut Option<f32>,
    ws_indicator_target: &mut Option<f32>,
    network: NetworkStatus,
    elapsed: f32,
    battery: Option<&Battery>,
    battery_text: &str,
    colors: &Colors,
    modules: &ModulesConfig,
) -> (f32, f32) {
    let mut extra = ExtraSideData::default();
    paint_side_pills_ext(
        pixmap,
        text,
        clock,
        cpu_val,
        ram_val,
        workspaces_list,
        ws_hits,
        hovered_ws,
        ws_indicator_x,
        ws_indicator_target,
        network,
        elapsed,
        battery,
        battery_text,
        colors,
        modules,
        None,
        false,
        false,
        &mut extra,
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn paint_side_pills_inner(
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    clock: &str,
    cpu_val: &str,
    ram_val: &str,
    workspaces_list: &[Workspace],
    ws_hits: &mut Vec<WsHit>,
    hovered_ws: Option<i32>,
    ws_indicator_x: &mut Option<f32>,
    ws_indicator_target: &mut Option<f32>,
    network: NetworkStatus,
    elapsed: f32,
    battery: Option<&Battery>,
    battery_text: &str,
    colors: &Colors,
    modules: &ModulesConfig,
    metrics_hit: Option<&mut Option<(f32, f32, f32, f32)>>,
    metrics_hovered: bool,
    metrics_expanded: bool,
) -> (f32, f32) {
    let mut extra = ExtraSideData::default();
    paint_side_pills_ext(
        pixmap,
        text,
        clock,
        cpu_val,
        ram_val,
        workspaces_list,
        ws_hits,
        hovered_ws,
        ws_indicator_x,
        ws_indicator_target,
        network,
        elapsed,
        battery,
        battery_text,
        colors,
        modules,
        metrics_hit,
        metrics_hovered,
        metrics_expanded,
        &mut extra,
    )
}

#[allow(clippy::too_many_arguments)]
fn paint_side_pills_ext(
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    clock: &str,
    cpu_val: &str,
    ram_val: &str,
    workspaces_list: &[Workspace],
    ws_hits: &mut Vec<WsHit>,
    hovered_ws: Option<i32>,
    ws_indicator_x: &mut Option<f32>,
    ws_indicator_target: &mut Option<f32>,
    network: NetworkStatus,
    elapsed: f32,
    battery: Option<&Battery>,
    battery_text: &str,
    colors: &Colors,
    modules: &ModulesConfig,
    mut metrics_hit: Option<&mut Option<(f32, f32, f32, f32)>>,
    metrics_hovered: bool,
    metrics_expanded: bool,
    extra: &mut ExtraSideData<'_>,
) -> (f32, f32) {
    let w = pixmap.width() as f32;
    let h = (HEIGHT as f32).min(pixmap.height() as f32);
    let bar_y = extra.bar_y;
    let pill_y = bar_y + (h - PILL_HEIGHT) * 0.5;
    let center_y = bar_y + h * 0.5;
    ws_hits.clear();
    if let Some(slot) = metrics_hit.as_deref_mut() {
        *slot = None;
    }
    if let Some(hits) = extra.hits.as_deref_mut() {
        *hits = PillHits::default();
    }

    let baseline = bar_y + text.centered_baseline(h, METRIC_FONT_SIZE);
    let divider_w = 1.0;
    let mut left_end = if modules.cat {
        METRICS_PILL_X - PILL_GAP
    } else {
        PADDING_X - PILL_GAP
    };

    // ---- Left pill: CPU & RAM (plus optional temp) together ----
    if modules.metrics {
        let metrics_x = left_end + PILL_GAP;
        let cpu_label_w = text.measure("CPU", METRIC_FONT_SIZE);
        let cpu_val_w = text.measure(cpu_val, METRIC_FONT_SIZE);
        let ram_label_w = text.measure("RAM", METRIC_FONT_SIZE);
        let ram_val_w = text.measure(ram_val, METRIC_FONT_SIZE);
        let show_temp = extra.show_temp && !extra.temp_text.is_empty();
        let temp_w = if show_temp {
            text.measure(extra.temp_text, METRIC_FONT_SIZE)
        } else {
            0.0
        };

        let metrics_pill_w = PILL_PAD_X * 2.0
            + cpu_label_w
            + LABEL_VALUE_GAP
            + cpu_val_w
            + DIVIDER_GAP * 2.0
            + divider_w
            + ram_label_w
            + LABEL_VALUE_GAP
            + ram_val_w
            + if show_temp {
                DIVIDER_GAP * 2.0 + divider_w + temp_w
            } else {
                0.0
            };

        let (metrics_fill, metrics_border) = pill_style(
            colors,
            metrics_hovered || extra.hovered_pill == Some(HoveredPill::Metrics),
            metrics_expanded,
            PILL_BORDER,
        );
        draw_pill(
            pixmap,
            metrics_x,
            pill_y,
            metrics_pill_w,
            PILL_HEIGHT,
            metrics_fill,
            metrics_border,
        );
        if let Some(slot) = metrics_hit.as_deref_mut() {
            *slot = Some((metrics_x, pill_y, metrics_pill_w, PILL_HEIGHT));
        }
        if let Some(hits) = extra.hits.as_deref_mut() {
            hits.metrics = Some((metrics_x, pill_y, metrics_pill_w, PILL_HEIGHT));
        }

        let cpu_label_x = metrics_x + PILL_PAD_X;
        let cpu_val_x = cpu_label_x + cpu_label_w + LABEL_VALUE_GAP;
        let divider_x = cpu_val_x + cpu_val_w + DIVIDER_GAP;
        let ram_label_x = divider_x + divider_w + DIVIDER_GAP;
        let ram_val_x = ram_label_x + ram_label_w + LABEL_VALUE_GAP;

        text.draw_baseline(pixmap, "CPU", cpu_label_x, baseline, METRIC_FONT_SIZE, colors.accent);
        text.draw_baseline(pixmap, cpu_val, cpu_val_x, baseline, METRIC_FONT_SIZE, colors.text);
        fill_rect_rounded(
            pixmap,
            divider_x,
            pill_y + 6.5,
            divider_w,
            PILL_HEIGHT - 13.0,
            0.5,
            DIVIDER_COLOR,
        );
        text.draw_baseline(pixmap, "RAM", ram_label_x, baseline, METRIC_FONT_SIZE, colors.accent);
        text.draw_baseline(pixmap, ram_val, ram_val_x, baseline, METRIC_FONT_SIZE, colors.text);

        if show_temp {
            let div2_x = ram_val_x + ram_val_w + DIVIDER_GAP;
            fill_rect_rounded(
                pixmap,
                div2_x,
                pill_y + 6.5,
                divider_w,
                PILL_HEIGHT - 13.0,
                0.5,
                DIVIDER_COLOR,
            );
            text.draw_baseline(
                pixmap,
                extra.temp_text,
                div2_x + divider_w + DIVIDER_GAP,
                baseline,
                METRIC_FONT_SIZE,
                colors.muted,
            );
        }

        left_end = metrics_x + metrics_pill_w;
    }

    // ---- Optional Hyprland workspaces pill ----
    *ws_indicator_target = None;
    if modules.workspaces && !workspaces_list.is_empty() {
        let count = workspaces_list.len() as f32;
        let ws_pill_w =
            WS_PILL_PAD_X * 2.0 + count * WS_ITEM_W + (count - 1.0).max(0.0) * WS_ITEM_GAP;
        let ws_pill_x = left_end + PILL_GAP;
        let item_y = pill_y + (PILL_HEIGHT - WS_ITEM_H) * 0.5;

        draw_pill(pixmap, ws_pill_x, pill_y, ws_pill_w, PILL_HEIGHT, colors.pill, PILL_BORDER);

        for (i, ws) in workspaces_list.iter().enumerate() {
            let ix = ws_pill_x + WS_PILL_PAD_X + i as f32 * (WS_ITEM_W + WS_ITEM_GAP);
            ws_hits.push(WsHit {
                id: ws.id,
                x: ix,
                y: item_y,
                w: WS_ITEM_W,
                h: WS_ITEM_H,
            });
            if ws.active {
                *ws_indicator_target = Some(ix);
            } else if hovered_ws == Some(ws.id) {
                fill_rect_rounded(pixmap, ix, item_y, WS_ITEM_W, WS_ITEM_H, WS_ITEM_H * 0.5, HOVER_BG);
            }
        }

        // Sliding accent active workspace pill.
        if let Some(target_x) = *ws_indicator_target {
            let draw_x = *ws_indicator_x.get_or_insert(target_x);
            let clamped_x = draw_x.clamp(
                ws_pill_x + WS_PILL_PAD_X,
                ws_pill_x + ws_pill_w - WS_PILL_PAD_X - WS_ITEM_W,
            );
            fill_rect_rounded(
                pixmap,
                clamped_x,
                item_y,
                WS_ITEM_W,
                WS_ITEM_H,
                WS_ITEM_H * 0.5,
                colors.accent,
            );
        } else {
            *ws_indicator_x = None;
        }

        let ws_base = bar_y + text.centered_baseline(h, WS_FONT_SIZE);
        let active_text_color = colors.contrast_on_accent();
        let mut id_buf = [0u8; 12];
        for (i, ws) in workspaces_list.iter().enumerate() {
            let label = fmt_i32(ws.id, &mut id_buf);
            let ix = ws_pill_x + WS_PILL_PAD_X + i as f32 * (WS_ITEM_W + WS_ITEM_GAP);
            let tw = text.measure(label, WS_FONT_SIZE);
            let tx = ix + (WS_ITEM_W - tw) * 0.5;
            let color = if ws.active {
                active_text_color
            } else if ws.windows > 0 {
                colors.text
            } else {
                colors.muted
            };
            text.draw_baseline(pixmap, label, tx, ws_base, WS_FONT_SIZE, color);
        }

        left_end = ws_pill_x + ws_pill_w;
    } else {
        *ws_indicator_x = None;
    }

    // ---- Optional Weather pill (auto-hides while offline) ----
    if modules.weather {
        if let Some((wdata, wtext)) = extra.weather {
            let icon_w = WEATHER_ICON_WIDTH * WEATHER_ICON_SCALE;
            let tw = text.measure(wtext, METRIC_FONT_SIZE);
            let wp_w = PILL_PAD_X * 2.0 + icon_w + WEATHER_TEXT_GAP + tw;
            let wp_x = left_end + PILL_GAP;
            let (fill, border) = pill_style(
                colors,
                extra.hovered_pill == Some(HoveredPill::Weather),
                false,
                PILL_BORDER,
            );
            draw_pill(pixmap, wp_x, pill_y, wp_w, PILL_HEIGHT, fill, border);
            let drawn = draw_weather_icon(
                pixmap,
                wdata.condition,
                wp_x + PILL_PAD_X,
                center_y,
                WEATHER_ICON_SCALE,
                colors,
            );
            text.draw_baseline(
                pixmap,
                wtext,
                wp_x + PILL_PAD_X + drawn + WEATHER_TEXT_GAP,
                baseline,
                METRIC_FONT_SIZE,
                colors.text,
            );
            if let Some(hits) = extra.hits.as_deref_mut() {
                hits.weather = Some(HitRect::new(wp_x, pill_y, wp_w, PILL_HEIGHT));
            }
            left_end = wp_x + wp_w;
        }
    }

    // ---- Far-right: optional Power circular pill ----
    let mut right_cursor = w - PADDING_X;
    if modules.power {
        let p_w = PILL_HEIGHT;
        let p_x = right_cursor - p_w;
        let hovered = extra.hovered_pill == Some(HoveredPill::Power);
        let default_border = if extra.power_open {
            colors.danger_border()
        } else {
            PILL_BORDER
        };
        let (fill, border) = pill_style(colors, hovered, extra.power_open, default_border);
        draw_pill(pixmap, p_x, pill_y, p_w, PILL_HEIGHT, fill, border);
        let icon_col = if hovered || extra.power_open {
            colors.danger
        } else {
            colors.muted
        };
        draw_power_icon(pixmap, p_x + p_w * 0.5, center_y, POWER_ICON_SCALE, icon_col);
        if let Some(hits) = extra.hits.as_deref_mut() {
            hits.power = Some(HitRect::new(p_x, pill_y, p_w, PILL_HEIGHT));
        }
        right_cursor = p_x - PILL_GAP;
    }

    // ---- Right pill: Clock (click for calendar card) ----
    if modules.clock {
        let clock_w = text.measure(clock, CLOCK_FONT_SIZE);
        let clock_pill_w = clock_w + PILL_PAD_X * 2.0;
        let clock_pill_x = right_cursor - clock_pill_w;
        let (fill, border) = pill_style(
            colors,
            extra.hovered_pill == Some(HoveredPill::Clock),
            extra.clock_open,
            PILL_BORDER,
        );
        draw_pill(pixmap, clock_pill_x, pill_y, clock_pill_w, PILL_HEIGHT, fill, border);
        let clock_base = bar_y + text.centered_baseline(h, CLOCK_FONT_SIZE);
        text.draw_baseline(
            pixmap,
            clock,
            clock_pill_x + PILL_PAD_X,
            clock_base,
            CLOCK_FONT_SIZE,
            colors.text,
        );
        if let Some(hits) = extra.hits.as_deref_mut() {
            hits.clock = Some(HitRect::new(clock_pill_x, pill_y, clock_pill_w, PILL_HEIGHT));
        }
        right_cursor = clock_pill_x - PILL_GAP;
    }

    // ---- Right status pill: [Network | Battery], standalone [Network], or standalone [Battery] ----
    let net_icon_w = NETWORK_ICON_WIDTH * NETWORK_ICON_SCALE;
    let net_alert = matches!(network.kind, NetworkKind::Offline) || network.limited;
    let shown_battery = if modules.battery { battery } else { None };

    let status_left = match (modules.network, shown_battery) {
        (true, Some(bat)) => {
            let pct_num = bat.percent.trim().parse::<f32>().unwrap_or(0.0).clamp(0.0, 100.0);
            let charging = bat.state == "Charging";
            let low = pct_num <= 15.0 && !charging;
            let base_border = if low || net_alert {
                colors.danger_border()
            } else if charging {
                colors.accent_border()
            } else {
                PILL_BORDER
            };
            let (fill, border) = pill_style(
                colors,
                extra.hovered_pill == Some(HoveredPill::Network),
                extra.network_open,
                base_border,
            );
            let label_color = if low { colors.danger } else { colors.text };

            let bat_icon_w = 26.0 * BATTERY_ICON_SCALE;
            let bat_text_w = text.measure(battery_text, METRIC_FONT_SIZE);
            let status_pill_w = PILL_PAD_X * 2.0
                + net_icon_w
                + DIVIDER_GAP * 2.0
                + divider_w
                + bat_icon_w
                + BATTERY_TEXT_GAP
                + bat_text_w;
            let status_pill_x = right_cursor - status_pill_w;

            draw_pill(pixmap, status_pill_x, pill_y, status_pill_w, PILL_HEIGHT, fill, border);

            let net_x = status_pill_x + PILL_PAD_X;
            let drawn_net_w = draw_network_colored(
                pixmap,
                network,
                elapsed,
                net_x,
                center_y,
                NETWORK_ICON_SCALE,
                colors,
            );
            let sep_x = net_x + drawn_net_w + DIVIDER_GAP;
            fill_rect_rounded(
                pixmap,
                sep_x,
                pill_y + 6.5,
                divider_w,
                PILL_HEIGHT - 13.0,
                0.5,
                DIVIDER_COLOR,
            );
            if let Some(hits) = extra.hits.as_deref_mut() {
                hits.network = Some(HitRect::new(
                    status_pill_x,
                    pill_y,
                    sep_x - status_pill_x + DIVIDER_GAP * 0.5,
                    PILL_HEIGHT,
                ));
            }

            let bat_x = sep_x + divider_w + DIVIDER_GAP;
            let drawn_bat_w = draw_battery_colored(
                pixmap,
                &bat.percent,
                &bat.state,
                bat_x,
                center_y,
                BATTERY_ICON_SCALE,
                colors.accent_rgb(),
                colors.danger_rgb(),
            );
            text.draw_baseline(
                pixmap,
                battery_text,
                bat_x + drawn_bat_w + BATTERY_TEXT_GAP,
                baseline,
                METRIC_FONT_SIZE,
                label_color,
            );

            status_pill_x
        }
        (true, None) => {
            let base_border = if net_alert {
                colors.danger_border()
            } else {
                PILL_BORDER
            };
            let (fill, border) = pill_style(
                colors,
                extra.hovered_pill == Some(HoveredPill::Network),
                extra.network_open,
                base_border,
            );
            let net_pill_w = PILL_PAD_X * 2.0 + net_icon_w;
            let net_pill_x = right_cursor - net_pill_w;

            draw_pill(pixmap, net_pill_x, pill_y, net_pill_w, PILL_HEIGHT, fill, border);
            draw_network_colored(
                pixmap,
                network,
                elapsed,
                net_pill_x + PILL_PAD_X,
                center_y,
                NETWORK_ICON_SCALE,
                colors,
            );
            if let Some(hits) = extra.hits.as_deref_mut() {
                hits.network = Some(HitRect::new(net_pill_x, pill_y, net_pill_w, PILL_HEIGHT));
            }

            net_pill_x
        }
        (false, Some(bat)) => {
            let pct_num = bat.percent.trim().parse::<f32>().unwrap_or(0.0).clamp(0.0, 100.0);
            let charging = bat.state == "Charging";
            let low = pct_num <= 15.0 && !charging;
            let border = if low {
                colors.danger_border()
            } else if charging {
                colors.accent_border()
            } else {
                PILL_BORDER
            };
            let label_color = if low { colors.danger } else { colors.text };
            let bat_icon_w = 26.0 * BATTERY_ICON_SCALE;
            let bat_text_w = text.measure(battery_text, METRIC_FONT_SIZE);
            let bat_pill_w = PILL_PAD_X * 2.0 + bat_icon_w + BATTERY_TEXT_GAP + bat_text_w;
            let bat_pill_x = right_cursor - bat_pill_w;

            draw_pill(pixmap, bat_pill_x, pill_y, bat_pill_w, PILL_HEIGHT, colors.pill, border);
            let drawn_bat_w = draw_battery_colored(
                pixmap,
                &bat.percent,
                &bat.state,
                bat_pill_x + PILL_PAD_X,
                center_y,
                BATTERY_ICON_SCALE,
                colors.accent_rgb(),
                colors.danger_rgb(),
            );
            text.draw_baseline(
                pixmap,
                battery_text,
                bat_pill_x + PILL_PAD_X + drawn_bat_w + BATTERY_TEXT_GAP,
                baseline,
                METRIC_FONT_SIZE,
                label_color,
            );
            bat_pill_x
        }
        (false, None) => right_cursor + PILL_GAP,
    };

    right_cursor = status_left - PILL_GAP;

    // ---- Optional Keyboard layout pill (Hyprland IPC) ----
    if modules.keyboard {
        if let Some(kb) = extra.keyboard {
            let icon_w = KEYBOARD_ICON_WIDTH * KBD_ICON_SCALE;
            let code_w = text.measure(&kb.code, METRIC_FONT_SIZE);
            let kb_w = PILL_PAD_X * 2.0 + icon_w + KBD_TEXT_GAP + code_w;
            let kb_x = right_cursor - kb_w;
            let (fill, border) = pill_style(
                colors,
                extra.hovered_pill == Some(HoveredPill::Keyboard),
                false,
                PILL_BORDER,
            );
            draw_pill(pixmap, kb_x, pill_y, kb_w, PILL_HEIGHT, fill, border);
            let drawn = draw_keyboard_icon(
                pixmap,
                kb_x + PILL_PAD_X,
                center_y,
                KBD_ICON_SCALE,
                colors.accent,
            );
            text.draw_baseline(
                pixmap,
                &kb.code,
                kb_x + PILL_PAD_X + drawn + KBD_TEXT_GAP,
                baseline,
                METRIC_FONT_SIZE,
                colors.text,
            );
            if let Some(hits) = extra.hits.as_deref_mut() {
                hits.keyboard = Some(HitRect::new(kb_x, pill_y, kb_w, PILL_HEIGHT));
            }
            right_cursor = kb_x - PILL_GAP;
        }
    }

    // ---- Optional Audio / Microphone pill ----
    let show_mic = modules.mic && extra.audio.source.available;
    let show_sink = modules.audio && extra.audio.sink.available;
    let right_start = match (show_mic, show_sink) {
        (true, true) => {
            let mic_iw = MIC_ICON_W * AUDIO_ICON_SCALE;
            let mic_tw = text.measure(extra.mic_text, METRIC_FONT_SIZE);
            let spk_iw = SPEAKER_ICON_W * AUDIO_ICON_SCALE;
            let spk_tw = text.measure(extra.speaker_text, METRIC_FONT_SIZE);
            let pill_w = PILL_PAD_X * 2.0
                + mic_iw
                + AUDIO_TEXT_GAP
                + mic_tw
                + DIVIDER_GAP * 2.0
                + divider_w
                + spk_iw
                + AUDIO_TEXT_GAP
                + spk_tw;
            let pill_x = right_cursor - pill_w;
            let (fill, border) = pill_style(
                colors,
                extra.hovered_pill == Some(HoveredPill::Audio),
                extra.audio_open,
                PILL_BORDER,
            );
            draw_pill(pixmap, pill_x, pill_y, pill_w, PILL_HEIGHT, fill, border);

            let mx = pill_x + PILL_PAD_X;
            let dm = draw_mic_icon(pixmap, extra.audio.source, mx, center_y, AUDIO_ICON_SCALE, colors);
            let mic_color = if extra.audio.source.muted {
                colors.muted
            } else {
                colors.text
            };
            text.draw_baseline(
                pixmap,
                extra.mic_text,
                mx + dm + AUDIO_TEXT_GAP,
                baseline,
                METRIC_FONT_SIZE,
                mic_color,
            );

            let sep_x = mx + dm + AUDIO_TEXT_GAP + mic_tw + DIVIDER_GAP;
            fill_rect_rounded(
                pixmap,
                sep_x,
                pill_y + 6.5,
                divider_w,
                PILL_HEIGHT - 13.0,
                0.5,
                DIVIDER_COLOR,
            );

            let sx = sep_x + divider_w + DIVIDER_GAP;
            let ds = draw_speaker_icon(pixmap, extra.audio.sink, sx, center_y, AUDIO_ICON_SCALE, colors);
            let spk_color = if extra.audio.sink.muted {
                colors.muted
            } else {
                colors.text
            };
            text.draw_baseline(
                pixmap,
                extra.speaker_text,
                sx + ds + AUDIO_TEXT_GAP,
                baseline,
                METRIC_FONT_SIZE,
                spk_color,
            );

            if let Some(hits) = extra.hits.as_deref_mut() {
                hits.audio_pill = Some(HitRect::new(pill_x, pill_y, pill_w, PILL_HEIGHT));
                hits.mic = Some(HitRect::new(pill_x, pill_y, sep_x - pill_x, PILL_HEIGHT));
                hits.speaker = Some(HitRect::new(sep_x, pill_y, pill_x + pill_w - sep_x, PILL_HEIGHT));
            }
            pill_x
        }
        (true, false) => {
            let mic_iw = MIC_ICON_W * AUDIO_ICON_SCALE;
            let mic_tw = text.measure(extra.mic_text, METRIC_FONT_SIZE);
            let pill_w = PILL_PAD_X * 2.0 + mic_iw + AUDIO_TEXT_GAP + mic_tw;
            let pill_x = right_cursor - pill_w;
            let (fill, border) = pill_style(
                colors,
                extra.hovered_pill == Some(HoveredPill::Audio),
                extra.audio_open,
                PILL_BORDER,
            );
            draw_pill(pixmap, pill_x, pill_y, pill_w, PILL_HEIGHT, fill, border);
            let dm = draw_mic_icon(
                pixmap,
                extra.audio.source,
                pill_x + PILL_PAD_X,
                center_y,
                AUDIO_ICON_SCALE,
                colors,
            );
            text.draw_baseline(
                pixmap,
                extra.mic_text,
                pill_x + PILL_PAD_X + dm + AUDIO_TEXT_GAP,
                baseline,
                METRIC_FONT_SIZE,
                if extra.audio.source.muted {
                    colors.muted
                } else {
                    colors.text
                },
            );
            if let Some(hits) = extra.hits.as_deref_mut() {
                let r = HitRect::new(pill_x, pill_y, pill_w, PILL_HEIGHT);
                hits.audio_pill = Some(r);
                hits.mic = Some(r);
            }
            pill_x
        }
        (false, true) => {
            let spk_iw = SPEAKER_ICON_W * AUDIO_ICON_SCALE;
            let spk_tw = text.measure(extra.speaker_text, METRIC_FONT_SIZE);
            let pill_w = PILL_PAD_X * 2.0 + spk_iw + AUDIO_TEXT_GAP + spk_tw;
            let pill_x = right_cursor - pill_w;
            let (fill, border) = pill_style(
                colors,
                extra.hovered_pill == Some(HoveredPill::Audio),
                extra.audio_open,
                PILL_BORDER,
            );
            draw_pill(pixmap, pill_x, pill_y, pill_w, PILL_HEIGHT, fill, border);
            let ds = draw_speaker_icon(
                pixmap,
                extra.audio.sink,
                pill_x + PILL_PAD_X,
                center_y,
                AUDIO_ICON_SCALE,
                colors,
            );
            text.draw_baseline(
                pixmap,
                extra.speaker_text,
                pill_x + PILL_PAD_X + ds + AUDIO_TEXT_GAP,
                baseline,
                METRIC_FONT_SIZE,
                if extra.audio.sink.muted {
                    colors.muted
                } else {
                    colors.text
                },
            );
            if let Some(hits) = extra.hits.as_deref_mut() {
                let r = HitRect::new(pill_x, pill_y, pill_w, PILL_HEIGHT);
                hits.audio_pill = Some(r);
                hits.speaker = Some(r);
            }
            pill_x
        }
        (false, false) => right_cursor + PILL_GAP,
    };

    // ---- Search magnifying-glass button (expands smoothly rightwards over the music slot) ----
    let launcher_anchor_x = if modules.launcher {
        let l_x = left_end + PILL_GAP;
        // Reserve only the collapsed button width so the music island stays centered while zooming.
        left_end = l_x + PILL_HEIGHT;
        Some(l_x)
    } else {
        None
    };

    if let Some(l_x) = launcher_anchor_x {
        let max_right = (right_start - ISLAND_MARGIN_X).max(l_x + PILL_HEIGHT);
        let e = extra.launcher_expand.clamp(0.0, 1.0);
        let max_w = (max_right - l_x).max(PILL_HEIGHT).min(310.0);
        let hit_w = PILL_HEIGHT + (max_w - PILL_HEIGHT) * e;
        let hit = if extra.defer_launcher {
            HitRect::new(l_x, pill_y, hit_w, PILL_HEIGHT)
        } else {
            draw_search_pill(
                pixmap,
                text,
                l_x,
                pill_y,
                bar_y,
                h,
                max_right,
                e,
                extra.hovered_pill == Some(HoveredPill::Launcher),
                extra.launcher_open,
                extra.launcher_query,
                extra.pt_br,
                colors,
            )
        };
        if let Some(hits) = extra.hits.as_deref_mut() {
            hits.launcher = Some(hit);
        }
    }

    (left_end + ISLAND_MARGIN_X, right_start - ISLAND_MARGIN_X)
}

/// How often the cat needs a new frame. Calm cats redraw less (saves CPU).
fn frame_interval(state: &State) -> Duration {
    match state {
        State::Sleeping | State::Awake => Duration::from_millis(50),
        State::Walking | State::Agitated => Duration::from_millis(33),
    }
}

impl Bar {
    fn is_bottom(&self) -> bool {
        self.config.bar.position == BarPosition::Bottom
    }

    fn pt_br(&self) -> bool {
        use_pt_br(self.config.clock.locale)
    }

    fn ws_is_animating(&self) -> bool {
        matches!(
            (self.ws_indicator_x, self.ws_indicator_target),
            (Some(curr), Some(target)) if (target - curr).abs() >= 0.35
        )
    }

    fn current_frame_interval(&self) -> Duration {
        if self.island.is_animating()
            || self.ws_is_animating()
            || (self.config.modules.launcher
                && (self.launcher_panel.is_animating()
                    || self.launcher_expand.is_animating(self.config.animations)))
            || (self.config.modules.metrics && self.metrics_panel.is_animating())
            || (self.config.modules.clock && self.clock_panel.is_animating())
            || ((self.config.modules.audio || self.config.modules.mic)
                && self.audio_panel.is_animating())
            || (self.config.modules.network && self.network_panel.is_animating())
            || (self.config.modules.power && self.power_panel.is_animating())
            || (self.config.modules.cat && self.cat_anim.is_transitioning())
        {
            ANIM_FRAME_INTERVAL
        } else {
            frame_interval(&self.cat_state)
        }
    }

    fn sync_keyboard_interactivity(&mut self) {
        let want = if self.launcher_panel.is_open() {
            KeyboardInteractivity::OnDemand
        } else {
            KeyboardInteractivity::None
        };
        if want != self.kbd_interactivity {
            self.kbd_interactivity = want;
            self.layer.set_keyboard_interactivity(want);
            self.layer.commit();
        }
    }

    fn close_other_panels(&mut self, keep: Option<HoveredPill>) {
        if keep != Some(HoveredPill::Launcher) {
            self.launcher_panel.close();
        }
        if keep != Some(HoveredPill::Metrics) {
            self.metrics_panel.close();
        }
        if keep != Some(HoveredPill::Clock) {
            self.clock_panel.close();
        }
        if keep != Some(HoveredPill::Audio) {
            self.audio_panel.close();
        }
        if keep != Some(HoveredPill::Network) {
            self.network_panel.close();
        }
        if keep != Some(HoveredPill::Power) {
            self.power_panel.close();
        }
        self.sync_keyboard_interactivity();
    }

    fn sync_surface_height(&mut self) {
        let island_h = if self.config.modules.island {
            self.island.required_surface_height(HEIGHT)
        } else {
            HEIGHT
        };
        let launcher_h = if self.config.modules.launcher {
            (HEIGHT as f32 + self.launcher_panel.required_extra_height()).ceil() as u32
        } else {
            HEIGHT
        };
        let metrics_h = if self.config.modules.metrics {
            self.metrics_panel.required_surface_height(HEIGHT)
        } else {
            HEIGHT
        };
        let clock_h = if self.config.modules.clock {
            (HEIGHT as f32 + self.clock_panel.required_extra_height()).ceil() as u32
        } else {
            HEIGHT
        };
        let show_mic = self.config.modules.mic && self.audio_state.source.available;
        let show_sink = self.config.modules.audio && self.audio_state.sink.available;
        let audio_h = if show_mic || show_sink {
            (HEIGHT as f32 + self.audio_panel.required_extra_height(show_sink, show_mic)).ceil()
                as u32
        } else {
            HEIGHT
        };
        let net_h = if self.config.modules.network {
            (HEIGHT as f32 + self.network_panel.required_extra_height()).ceil() as u32
        } else {
            HEIGHT
        };
        let power_h = if self.config.modules.power {
            (HEIGHT as f32 + self.power_panel.required_extra_height()).ceil() as u32
        } else {
            HEIGHT
        };
        let needed = island_h
            .max(launcher_h)
            .max(metrics_h)
            .max(clock_h)
            .max(audio_h)
            .max(net_h)
            .max(power_h);
        if needed != self.requested_height {
            self.requested_height = needed;
            self.layer.set_size(0, needed);
            self.layer.commit();
        }
    }

    fn apply_layer_anchor_and_margin(&self, cfg: &Config) {
        let m_edge = cfg.bar.margin_top;
        let m_side = cfg.bar.margin_sides;
        match cfg.bar.position {
            BarPosition::Top => {
                self.layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
                self.layer.set_margin(m_edge, m_side, 0, m_side);
            }
            BarPosition::Bottom => {
                self.layer
                    .set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
                self.layer.set_margin(0, m_side, m_edge, m_side);
            }
        }
        self.layer.set_exclusive_zone(HEIGHT as i32 + m_edge);
        self.layer.commit();
    }

    fn apply_config(&mut self, cfg: Config) {
        let geom_changed = cfg.bar.position != self.config.bar.position
            || cfg.bar.margin_top != self.config.bar.margin_top
            || cfg.bar.margin_sides != self.config.bar.margin_sides;
        self.config = cfg;
        self.colors = cfg.colors;
        self.island.set_colors(cfg.colors);
        self.island.set_config(cfg.island, cfg.animations);
        self.launcher_panel.set_colors(cfg.colors);
        self.launcher_panel.set_animations(cfg.animations);
        self.metrics_panel.set_colors(cfg.colors);
        self.metrics_panel.set_animations(cfg.animations);
        self.clock_panel.set_colors(cfg.colors);
        self.clock_panel.set_animations(cfg.animations);
        self.audio_panel.set_colors(cfg.colors);
        self.audio_panel.set_animations(cfg.animations);
        self.network_panel.set_colors(cfg.colors);
        self.network_panel.set_animations(cfg.animations);
        self.power_panel.set_colors(cfg.colors);
        self.power_panel.set_animations(cfg.animations);
        if !cfg.modules.launcher {
            self.launcher_panel.close();
            self.launcher_expand.open = false;
            self.launcher_expand.snap();
            self.island.set_visibility(1.0);
            self.sync_keyboard_interactivity();
        } else if !cfg.animations.enabled {
            self.launcher_expand.open = self.launcher_panel.is_open()
                || self.hovered_pill == Some(HoveredPill::Launcher);
            self.launcher_expand.snap();
            self.island.set_visibility(1.0 - self.launcher_expand.value);
        }
        if !cfg.modules.metrics {
            self.metrics_panel.close();
        }
        if !cfg.modules.clock {
            self.clock_panel.close();
        }
        if !cfg.modules.audio && !cfg.modules.mic {
            self.audio_panel.close();
        }
        if !cfg.modules.network {
            self.network_panel.close();
        }
        if !cfg.modules.power {
            self.power_panel.close();
        }
        if !cfg.animations.enabled || !cfg.modules.cat {
            self.cat_anim.snap();
        }
        self.refresh_clock_text();
        if let Some(w) = self.weather_loader.current() {
            w.write_temp(cfg.weather.unit, &mut self.weather_text);
        }
        if geom_changed {
            self.apply_layer_anchor_and_margin(&cfg);
        }
        self.sync_surface_height();
    }

    fn advance_animations(&mut self, dt_secs: f32) {
        let want_search_expand = self.config.modules.launcher
            && (self.launcher_panel.is_open()
                || self.hovered_pill == Some(HoveredPill::Launcher));
        self.launcher_expand.open = want_search_expand;
        self.launcher_expand.advance(dt_secs, self.config.animations);
        self.island.set_visibility(1.0 - self.launcher_expand.value);
        self.island.advance(dt_secs);
        self.launcher_panel.advance(dt_secs);
        self.metrics_panel.advance(dt_secs);
        self.clock_panel.advance(dt_secs);
        self.audio_panel.advance(dt_secs);
        self.network_panel.advance(dt_secs);
        self.power_panel.advance(dt_secs);
        self.cat_anim.advance(dt_secs, self.config.animations);
        if let (Some(curr), Some(target)) = (self.ws_indicator_x, self.ws_indicator_target) {
            if !self.config.animations.enabled {
                self.ws_indicator_x = Some(target);
            } else {
                let diff = target - curr;
                if diff.abs() < 0.35 {
                    self.ws_indicator_x = Some(target);
                } else {
                    let dt = dt_secs.clamp(0.0, 0.1) * self.config.animations.speed.clamp(0.25, 3.0);
                    let factor = 1.0 - (-WS_LERP_SPEED * dt).exp();
                    self.ws_indicator_x = Some(curr + diff * factor);
                }
            }
        }
        self.sync_surface_height();
    }

    fn format_temp_text(&mut self) {
        self.temp_text.clear();
        if let Some(temp) = self.metrics_panel.cpu_details_mut().temp_c {
            let _ = write!(self.temp_text, "{}°C", temp.round() as i32);
        }
    }

    fn refresh_clock_text(&mut self) {
        write_clock_time_fmt(&mut self.clock_text, self.config.clock.show_seconds);
        if self.config.clock.show_date {
            let mut date_buf = String::with_capacity(12);
            write_date_short(
                chrono::Local::now().date_naive(),
                self.pt_br(),
                &mut date_buf,
            );
            self.clock_text.push_str(" · ");
            self.clock_text.push_str(&date_buf);
        }
    }

    fn refresh_audio(&mut self) {
        if (self.config.modules.audio || self.config.modules.mic) && self.audio_ctrl.is_available()
        {
            self.audio_state = self.audio_ctrl.poll();
            format_audio_text(&mut self.speaker_text, self.audio_state.sink.volume);
            format_audio_text(&mut self.mic_text, self.audio_state.source.volume);
        }
    }

    fn sample_detailed_metrics(&mut self) -> f32 {
        let usage = self.cpu.sample_details(self.metrics_panel.cpu_details_mut());
        self.metrics_panel.push_cpu_sample(usage);
        self.format_temp_text();
        let ram = ram_details();
        format_percent(&mut self.ram_text, ram.percent());
        self.metrics_panel.set_ram_details(ram);
        usage
    }

    /// Refreshes CPU, RAM, battery, clock, cat state, audio, weather, and center island (once per second).
    fn sample_metrics(&mut self) {
        let need_details = self.config.modules.metrics
            && (self.metrics_panel.is_visible() || self.config.metrics.show_temp);
        let usage = if need_details {
            self.sample_detailed_metrics()
        } else {
            let usage = self.cpu.sample();
            self.metrics_panel.push_cpu_sample(usage);
            format_percent(&mut self.ram_text, ram_percent());
            usage
        };
        self.cat_state = state_cat(usage);
        self.cat_anim
            .set_target(self.cat_state, self.config.animations.enabled && self.config.modules.cat);
        format_percent(&mut self.cpu_text, usage);
        self.battery = battery_info();
        format_battery_text(&mut self.battery_text, self.battery.as_ref());
        if self.config.modules.network && self.network_panel.is_visible() {
            let details = network_details();
            self.network = details.status;
            self.network_panel.update_details(details);
        } else {
            self.network = network_info();
        }
        self.refresh_audio();
        if self.config.modules.keyboard {
            self.keyboard = keyboard::active_layout();
        }
        if self.weather_loader.poll(
            self.config.modules.weather,
            self.config.weather.location.as_str(),
            self.config.weather.refresh_minutes,
        ) {
            if let Some(w) = self.weather_loader.current() {
                w.write_temp(self.config.weather.unit, &mut self.weather_text);
            }
        }
        if let Some(cfg) = self.config_watcher.reload_if_changed() {
            self.apply_config(cfg);
        }
        self.refresh_clock_text();
        if self.config.modules.island {
            self.island.refresh();
        }
    }

    /// Refreshes Hyprland workspaces (and keyboard layout) every 250 ms for snappy feedback.
    fn poll_workspaces(&mut self) -> bool {
        let mut changed = false;
        let next = workspaces::workspaces();
        if next != self.workspaces {
            self.workspaces = next;
            changed = true;
        }
        if self.config.modules.keyboard {
            let next_kb = keyboard::active_layout();
            if next_kb != self.keyboard {
                self.keyboard = next_kb;
                changed = true;
            }
        }
        changed
    }

    fn hit_test_workspace(&self, x: f32, y: f32) -> Option<i32> {
        self.ws_hits.iter().find(|h| h.contains(x, y)).map(|h| h.id)
    }

    fn hit_test_metrics(&self, x: f32, y: f32) -> bool {
        self.metrics_hit
            .is_some_and(|(rx, ry, rw, rh)| x >= rx && x <= rx + rw && y >= ry && y <= ry + rh)
    }

    fn hit_test_pill(&self, x: f32, y: f32) -> Option<HoveredPill> {
        if self.hits.launcher.is_some_and(|r| r.contains(x, y)) {
            return Some(HoveredPill::Launcher);
        }
        if self.hit_test_metrics(x, y) {
            return Some(HoveredPill::Metrics);
        }
        if self.hits.weather.is_some_and(|r| r.contains(x, y)) {
            return Some(HoveredPill::Weather);
        }
        if self.hits.audio_pill.is_some_and(|r| r.contains(x, y)) {
            return Some(HoveredPill::Audio);
        }
        if self.hits.keyboard.is_some_and(|r| r.contains(x, y)) {
            return Some(HoveredPill::Keyboard);
        }
        if self.hits.network.is_some_and(|r| r.contains(x, y)) {
            return Some(HoveredPill::Network);
        }
        if self.hits.clock.is_some_and(|r| r.contains(x, y)) {
            return Some(HoveredPill::Clock);
        }
        if self.hits.power.is_some_and(|r| r.contains(x, y)) {
            return Some(HoveredPill::Power);
        }
        None
    }

    fn any_panel_contains(&self, x: f32, y: f32) -> bool {
        self.launcher_panel.contains(x, y)
            || self.metrics_panel.contains(x, y)
            || self.clock_panel.contains(x, y)
            || self.audio_panel.contains(x, y)
            || self.network_panel.contains(x, y)
            || self.power_panel.contains(x, y)
    }

    fn any_panel_open(&self) -> bool {
        self.launcher_panel.is_open()
            || self.metrics_panel.is_open()
            || self.clock_panel.is_open()
            || self.audio_panel.is_open()
            || self.network_panel.is_open()
            || self.power_panel.is_open()
    }

    /// Ensures the reusable `Pixmap` matches `(width, height)` and clears it.
    fn ensure_pixmap(&mut self) -> Option<&mut Pixmap> {
        let needs_alloc = self
            .pixmap
            .as_ref()
            .is_none_or(|p| p.width() != self.width || p.height() != self.height);
        if needs_alloc {
            self.pixmap = Pixmap::new(self.width, self.height);
        }
        let pixmap = self.pixmap.as_mut()?;
        pixmap.data_mut().fill(0);
        Some(pixmap)
    }

    /// Draws one frame and sends it to the compositor.
    fn draw(&mut self) {
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 {
            return;
        }
        let elapsed = self.start.elapsed().as_secs_f32();
        let bottom = self.is_bottom();
        let pt_br = self.pt_br();
        let bar_y = if bottom {
            (h as f32 - HEIGHT as f32).max(0.0)
        } else {
            0.0
        };
        if self.ensure_pixmap().is_none() {
            return;
        }
        let Some(pixmap) = self.pixmap.as_mut() else {
            return;
        };
        paint_background_at(pixmap, bar_y, self.colors.background, self.config.bar.radius as f32);
        if self.config.modules.cat {
            draw_cat_animated(
                pixmap,
                &self.cat_anim,
                elapsed,
                CAT_X,
                CAT_BASE_Y + bar_y,
                CAT_SCALE,
                self.colors.accent_rgb(),
            );
        }
        let weather_pair = self
            .weather_loader
            .current()
            .map(|data| (data, self.weather_text.as_str()));
        let mut extra = ExtraSideData {
            bar_y,
            weather: weather_pair,
            audio: self.audio_state,
            speaker_text: &self.speaker_text,
            mic_text: &self.mic_text,
            keyboard: self.keyboard.as_ref(),
            show_temp: self.config.metrics.show_temp,
            temp_text: &self.temp_text,
            hovered_pill: self.hovered_pill,
            launcher_open: self.launcher_panel.is_open(),
            launcher_expand: self.launcher_expand.value,
            launcher_query: self.launcher_panel.query(),
            pt_br,
            defer_launcher: true,
            clock_open: self.clock_panel.is_open(),
            audio_open: self.audio_panel.is_open(),
            network_open: self.network_panel.is_open(),
            power_open: self.power_panel.is_open(),
            hits: Some(&mut self.hits),
        };
        let (island_min_x, island_max_x) = paint_side_pills_ext(
            pixmap,
            &mut self.text,
            &self.clock_text,
            &self.cpu_text,
            &self.ram_text,
            &self.workspaces,
            &mut self.ws_hits,
            self.hovered_ws,
            &mut self.ws_indicator_x,
            &mut self.ws_indicator_target,
            self.network,
            elapsed,
            self.battery.as_ref(),
            &self.battery_text,
            &self.colors,
            &self.config.modules,
            Some(&mut self.metrics_hit),
            self.metrics_hovered,
            self.metrics_panel.is_open(),
            &mut extra,
        );
        if self.config.modules.island {
            self.island.draw_at(
                pixmap,
                &mut self.text,
                w as f32,
                bar_y,
                HEIGHT as f32,
                island_min_x,
                island_max_x,
                bottom,
            );
        }
        // Draw the search pill above the fading/zooming music island so the sideways expand stays crisp.
        if self.config.modules.launcher {
            if let Some(r) = self.hits.launcher {
                let pill_y = bar_y + (HEIGHT as f32 - PILL_HEIGHT) * 0.5;
                let updated = draw_search_pill(
                    pixmap,
                    &mut self.text,
                    r.x,
                    pill_y,
                    bar_y,
                    HEIGHT as f32,
                    island_max_x,
                    self.launcher_expand.value,
                    self.hovered_pill == Some(HoveredPill::Launcher),
                    self.launcher_panel.is_open(),
                    self.launcher_panel.query(),
                    pt_br,
                    &self.colors,
                );
                self.hits.launcher = Some(updated);
            }
        }
        if self.config.modules.launcher {
            if let Some(r) = self.hits.launcher {
                self.launcher_panel.set_anchor_x(r.x);
            }
            self.launcher_panel.draw(
                pixmap,
                &mut self.text,
                elapsed,
                w as f32,
                bar_y,
                HEIGHT as f32,
                bottom,
                pt_br,
            );
        }
        if self.config.modules.metrics {
            if let Some((mx, _, _, _)) = self.metrics_hit {
                self.metrics_panel.set_anchor_x(mx);
            }
            self.metrics_panel
                .draw_at(pixmap, &mut self.text, w as f32, bar_y, HEIGHT as f32, bottom);
        }
        if self.config.modules.clock {
            if let Some(r) = self.hits.clock {
                self.clock_panel.set_anchor_right_x(r.x + r.w);
            }
            self.clock_panel
                .draw(pixmap, &mut self.text, w as f32, bar_y, HEIGHT as f32, bottom, pt_br);
        }
        let show_mic = self.config.modules.mic && self.audio_state.source.available;
        let show_sink = self.config.modules.audio && self.audio_state.sink.available;
        if show_mic || show_sink {
            if let Some(r) = self.hits.audio_pill {
                self.audio_panel.set_anchor_right_x(r.x + r.w);
            }
            self.audio_panel.draw(
                pixmap,
                &mut self.text,
                self.audio_state,
                show_sink,
                show_mic,
                w as f32,
                bar_y,
                HEIGHT as f32,
                bottom,
                pt_br,
            );
        }
        if self.config.modules.network {
            if let Some(r) = self.hits.network {
                self.network_panel.set_anchor_right_x(r.x + r.w);
            }
            self.network_panel
                .draw(pixmap, &mut self.text, w as f32, bar_y, HEIGHT as f32, bottom, pt_br);
        }
        if self.config.modules.power {
            if let Some(r) = self.hits.power {
                self.power_panel.set_anchor_right_x(r.x + r.w);
            }
            self.power_panel
                .draw(pixmap, &mut self.text, w as f32, bar_y, HEIGHT as f32, bottom, pt_br);
        }

        let stride = w as i32 * 4;
        let (buffer, canvas) = match self.pool.create_buffer(
            w as i32,
            h as i32,
            stride,
            wl_shm::Format::Argb8888,
        ) {
            Ok(pair) => pair,
            Err(err) => {
                eprintln!("astatine: failed to allocate Wayland buffer: {err}");
                return;
            }
        };
        rgba_to_argb(pixmap.data(), canvas);

        let surface = self.layer.wl_surface();
        // Keep transparent areas beside expanded cards click-through to windows below.
        if h > HEIGHT {
            if let Ok(region) = Region::new(&self.compositor) {
                region.add(0, bar_y.floor() as i32, w as i32, HEIGHT as i32);
                let add_rect = |rect: (f32, f32, f32, f32, f32)| {
                    let (rx, ry, rw, rh, _) = rect;
                    let ix = (rx.floor() as i32 - 2).max(0);
                    let iy = (ry.floor() as i32).max(0);
                    let iw = (rw.ceil() as i32 + 4).min(w as i32 - ix).max(0);
                    let ih = (rh.ceil() as i32 + 2).min(h as i32 - iy).max(0);
                    region.add(ix, iy, iw, ih);
                };
                if self.config.modules.island {
                    if let Some(r) = self.island.expanded_rect() {
                        add_rect(r);
                    }
                }
                if self.config.modules.launcher {
                    if let Some(r) = self.launcher_panel.expanded_rect() {
                        add_rect(r);
                    }
                }
                if self.config.modules.metrics {
                    if let Some(r) = self.metrics_panel.expanded_rect() {
                        add_rect(r);
                    }
                }
                if self.config.modules.clock {
                    if let Some(r) = self.clock_panel.expanded_rect() {
                        add_rect(r);
                    }
                }
                if show_mic || show_sink {
                    if let Some(r) = self.audio_panel.expanded_rect() {
                        add_rect(r);
                    }
                }
                if self.config.modules.network {
                    if let Some(r) = self.network_panel.expanded_rect() {
                        add_rect(r);
                    }
                }
                if self.config.modules.power {
                    if let Some(r) = self.power_panel.expanded_rect() {
                        add_rect(r);
                    }
                }
                surface.set_input_region(Some(region.wl_region()));
            }
        } else {
            surface.set_input_region(None);
        }
        surface.damage_buffer(0, 0, w as i32, h as i32);
        if let Err(err) = buffer.attach_to(surface) {
            eprintln!("astatine: failed to attach Wayland buffer: {err}");
            return;
        }
        self.layer.commit();
    }

    /// Called after every wake-up of the event loop: polls workspaces, samples
    /// system metrics once per second, advances animations, and redraws when due.
    fn tick(&mut self) {
        if !self.configured {
            return;
        }
        let mut force_draw = false;
        if self.last_ws_poll.elapsed() >= WORKSPACE_POLL_INTERVAL {
            self.last_ws_poll = Instant::now();
            if self.poll_workspaces() {
                force_draw = true;
            }
        }
        if self.last_sample.elapsed() >= METRICS_POLL_INTERVAL {
            self.last_sample = Instant::now();
            self.sample_metrics();
            force_draw = true;
        }
        if self.island.poll_art() {
            force_draw = true;
        }
        let draw_elapsed = self.last_draw.elapsed();
        if force_draw || draw_elapsed >= self.current_frame_interval() {
            self.advance_animations(draw_elapsed.as_secs_f32());
            self.last_draw = Instant::now();
            self.draw();
        }
    }

    /// How long the event loop may sleep before the next wake-up is due.
    fn timeout(&self) -> Duration {
        if !self.configured {
            return Duration::from_millis(100);
        }
        let next_frame = self
            .current_frame_interval()
            .saturating_sub(self.last_draw.elapsed());
        let next_ws = WORKSPACE_POLL_INTERVAL.saturating_sub(self.last_ws_poll.elapsed());
        let next_sample = METRICS_POLL_INTERVAL.saturating_sub(self.last_sample.elapsed());
        next_frame.min(next_ws).min(next_sample)
    }
}

/// Formats an audio volume percentage (`0..=150`) into `buf` without allocating.
fn format_audio_text(buf: &mut String, pct: u8) {
    buf.clear();
    let _ = write!(buf, "{pct}%");
}

/// Interface entry point: creates the window and runs the event loop.
pub fn run() -> Result<(), String> {
    let text = TextRenderer::new()?;

    let conn = Connection::connect_to_env()
        .map_err(|err| format!("could not connect to Wayland display: {err}"))?;
    let (globals, queue) = registry_queue_init::<Bar>(&conn)
        .map_err(|err| format!("failed to query Wayland globals: {err}"))?;
    let qh = queue.handle();

    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|err| format!("wl_compositor not available: {err}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|err| {
        format!("zwlr_layer_shell_v1 not supported by this compositor: {err}")
    })?;
    let shm = Shm::bind(&globals, &qh).map_err(|err| format!("wl_shm not available: {err}"))?;

    let surface = compositor.create_surface(&qh);
    let layer =
        layer_shell.create_layer_surface(&qh, surface, Layer::Top, Some("astatine"), None);

    let config_watcher = ConfigWatcher::load_and_init();
    let config = config_watcher.config();
    let colors = config.colors;

    let mut island = Island::new();
    island.set_colors(colors);
    island.set_config(config.island, config.animations);
    if config.modules.island {
        island.refresh();
    }
    let mut launcher_panel = LauncherPanel::new();
    launcher_panel.set_colors(colors);
    launcher_panel.set_animations(config.animations);
    let mut metrics_panel = MetricsPanel::new();
    metrics_panel.set_colors(colors);
    metrics_panel.set_animations(config.animations);
    let mut clock_panel = ClockPanel::new();
    clock_panel.set_colors(colors);
    clock_panel.set_animations(config.animations);
    let mut audio_panel = AudioPanel::new();
    audio_panel.set_colors(colors);
    audio_panel.set_animations(config.animations);
    let mut network_panel = NetworkPanel::new();
    network_panel.set_colors(colors);
    network_panel.set_animations(config.animations);
    let mut power_panel = PowerPanel::new();
    power_panel.set_colors(colors);
    power_panel.set_animations(config.animations);

    let initial_height = if config.modules.island {
        island.required_surface_height(HEIGHT)
    } else {
        HEIGHT
    };

    // Stretch across the anchored top or bottom edge; width 0 = "use the screen's".
    match config.bar.position {
        BarPosition::Top => {
            layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
            layer.set_margin(
                config.bar.margin_top,
                config.bar.margin_sides,
                0,
                config.bar.margin_sides,
            );
        }
        BarPosition::Bottom => {
            layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
            layer.set_margin(
                0,
                config.bar.margin_sides,
                config.bar.margin_top,
                config.bar.margin_sides,
            );
        }
    }
    layer.set_size(0, initial_height);
    // Reserve space for the compact bar only so expanded cards float over windows.
    layer.set_exclusive_zone(HEIGHT as i32 + config.bar.margin_top);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.commit();

    let pool = SlotPool::new(1920 * HEIGHT as usize * 4, &shm)
        .map_err(|err| format!("failed to create shared memory pool: {err}"))?;

    let now = Instant::now();
    let mut cpu_text = String::with_capacity(8);
    let mut ram_text = String::with_capacity(8);
    let temp_text = String::with_capacity(8);
    let mut battery_text = String::with_capacity(8);
    let mut clock_text = String::with_capacity(24);
    let mut speaker_text = String::with_capacity(8);
    let mut mic_text = String::with_capacity(8);
    let mut weather_text = String::with_capacity(12);
    format_percent(&mut cpu_text, 0.0);
    format_percent(&mut ram_text, ram_percent());
    let battery = battery_info();
    format_battery_text(&mut battery_text, battery.as_ref());
    write_clock_time_fmt(&mut clock_text, config.clock.show_seconds);
    if config.clock.show_date {
        let mut date_buf = String::with_capacity(12);
        write_date_short(
            chrono::Local::now().date_naive(),
            use_pt_br(config.clock.locale),
            &mut date_buf,
        );
        clock_text.push_str(" · ");
        clock_text.push_str(&date_buf);
    }
    let audio_ctrl = AudioController::new();
    let audio_state = if (config.modules.audio || config.modules.mic) && audio_ctrl.is_available() {
        let st = audio_ctrl.poll();
        format_audio_text(&mut speaker_text, st.sink.volume);
        format_audio_text(&mut mic_text, st.source.volume);
        st
    } else {
        AudioState::default()
    };
    let keyboard = if config.modules.keyboard {
        keyboard::active_layout()
    } else {
        None
    };
    let mut weather_loader = WeatherLoader::new();
    let _ = weather_loader.poll(
        config.modules.weather,
        config.weather.location.as_str(),
        config.weather.refresh_minutes,
    );
    if let Some(w) = weather_loader.current() {
        w.write_temp(config.weather.unit, &mut weather_text);
    }

    let mut bar = Bar {
        registry_state: RegistryState::new(&globals),
        compositor,
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        pointer: None,
        wl_keyboard: None,
        kbd_shift: false,
        kbd_caps: false,
        kbd_interactivity: KeyboardInteractivity::None,
        shm,
        pool,
        layer,
        width: 1920,
        height: initial_height,
        pixmap: None,
        text,
        island,
        launcher_panel,
        launcher_expand: CardSpring::new(),
        metrics_panel,
        clock_panel,
        audio_panel,
        network_panel,
        power_panel,
        hits: PillHits::default(),
        hovered_pill: None,
        metrics_hit: None,
        metrics_hovered: false,
        exit: false,
        configured: false,
        start: now,
        last_draw: now,
        last_sample: now,
        last_ws_poll: now,
        cpu: CpuSampler::new(),
        cat_state: State::Sleeping,
        cat_anim: CatAnimator::new(State::Sleeping),
        workspaces: workspaces::workspaces(),
        ws_hits: Vec::with_capacity(10),
        hovered_ws: None,
        ws_indicator_x: None,
        ws_indicator_target: None,
        weather_loader,
        weather_text,
        audio_ctrl,
        audio_state,
        speaker_text,
        mic_text,
        keyboard,
        battery,
        battery_text,
        network: network_info(),
        config_watcher,
        config,
        colors,
        requested_height: initial_height,
        clock_text,
        cpu_text,
        ram_text,
        temp_text,
    };

    // Event loop: Wayland events plus our own wake-ups for animation.
    let mut event_loop: EventLoop<Bar> = EventLoop::try_new()
        .map_err(|err| format!("failed to create event loop: {err}"))?;
    WaylandSource::new(conn, queue)
        .insert(event_loop.handle())
        .map_err(|err| format!("failed to register Wayland source: {err}"))?;

    while !bar.exit {
        let timeout = bar.timeout();
        event_loop
            .dispatch(timeout, &mut bar)
            .map_err(|err| format!("event loop error: {err}"))?;
        bar.tick();
    }

    Ok(())
}

// ---- Wayland handlers ----

impl LayerShellHandler for Bar {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        // The compositor tells us the final size; 0 means "any".
        let (w, h) = configure.new_size;
        if w > 0 {
            self.width = w;
        }
        if h > 0 {
            self.height = h;
        }
        self.configured = true;
        self.last_draw = Instant::now();
        self.draw();
    }
}

impl SeatHandler for Bar {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            match self.seat_state.get_pointer(qh, &seat) {
                Ok(pointer) => self.pointer = Some(pointer),
                Err(err) => eprintln!("astatine: failed to bind Wayland pointer: {err}"),
            }
        } else if capability == Capability::Keyboard && self.wl_keyboard.is_none() {
            self.wl_keyboard = Some(seat.get_keyboard(qh, ()));
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer {
            if let Some(pointer) = self.pointer.take() {
                pointer.release();
            }
        } else if capability == Capability::Keyboard {
            if let Some(kbd) = self.wl_keyboard.take() {
                kbd.release();
            }
            self.kbd_shift = false;
            self.kbd_caps = false;
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Bar {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut needs_redraw = false;
        match event {
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                ..
            } => {
                state.kbd_shift = (mods_depressed & 1) != 0 || (mods_latched & 1) != 0;
                state.kbd_caps = (mods_locked & 2) != 0;
            }
            wl_keyboard::Event::Leave { .. } => {
                state.kbd_shift = false;
            }
            wl_keyboard::Event::Key {
                key,
                state: key_state,
                ..
            } => {
                let pressed = matches!(key_state, WEnum::Value(wl_keyboard::KeyState::Pressed));
                if key == KEY_LEFTSHIFT || key == KEY_RIGHTSHIFT {
                    state.kbd_shift = pressed;
                    return;
                }
                if pressed && state.launcher_panel.is_open() {
                    let shifted = state.kbd_shift ^ state.kbd_caps;
                    match state.launcher_panel.handle_key(key, shifted) {
                        LauncherKeyOutcome::Ignored => {}
                        LauncherKeyOutcome::Redraw => {
                            needs_redraw = true;
                        }
                        LauncherKeyOutcome::Closed => {
                            state.sync_keyboard_interactivity();
                            state.sync_surface_height();
                            needs_redraw = true;
                        }
                        LauncherKeyOutcome::Launch(app) => {
                            state.sync_keyboard_interactivity();
                            state.sync_surface_height();
                            apps::launch_app(&app);
                            needs_redraw = true;
                        }
                    }
                }
            }
            _ => {}
        }
        if needs_redraw && state.configured {
            let dt = state.last_draw.elapsed().as_secs_f32();
            state.advance_animations(dt);
            state.last_draw = Instant::now();
            state.draw();
        }
    }
}

impl PointerHandler for Bar {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        let mut needs_redraw = false;
        for event in events {
            if &event.surface != self.layer.wl_surface() {
                continue;
            }
            let (x, y) = (event.position.0 as f32, event.position.1 as f32);
            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    if self.island.set_hover(Some((x, y))) {
                        needs_redraw = true;
                    }
                    if self.launcher_panel.set_hover(Some((x, y))) {
                        needs_redraw = true;
                    }
                    if self.clock_panel.set_hover(Some((x, y))) {
                        needs_redraw = true;
                    }
                    if self.audio_panel.set_hover(Some((x, y))) {
                        needs_redraw = true;
                    }
                    if self.power_panel.set_hover(Some((x, y))) {
                        needs_redraw = true;
                    }
                    let next_ws = self.hit_test_workspace(x, y);
                    if next_ws != self.hovered_ws {
                        self.hovered_ws = next_ws;
                        needs_redraw = true;
                    }
                    let next_pill = self.hit_test_pill(x, y);
                    if next_pill != self.hovered_pill {
                        self.hovered_pill = next_pill;
                        self.metrics_hovered = next_pill == Some(HoveredPill::Metrics);
                        self.launcher_expand.open = self.config.modules.launcher
                            && (self.launcher_panel.is_open()
                                || next_pill == Some(HoveredPill::Launcher));
                        needs_redraw = true;
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if self.island.set_hover(None) {
                        needs_redraw = true;
                    }
                    if self.clock_panel.set_hover(None) {
                        needs_redraw = true;
                    }
                    if self.audio_panel.set_hover(None) {
                        needs_redraw = true;
                    }
                    if self.power_panel.set_hover(None) {
                        needs_redraw = true;
                    }
                    if self.hovered_ws.take().is_some() {
                        needs_redraw = true;
                    }
                    if self.hovered_pill.take().is_some() || self.metrics_hovered {
                        self.metrics_hovered = false;
                        self.launcher_expand.open =
                            self.config.modules.launcher && self.launcher_panel.is_open();
                        needs_redraw = true;
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let step = if vertical.discrete != 0 {
                        -vertical.discrete.signum() * 5
                    } else if vertical.absolute.abs() > 0.1 {
                        -(vertical.absolute.signum() as i32) * 5
                    } else {
                        0
                    };
                    if step != 0 && self.audio_ctrl.is_available() {
                        if self.hits.mic.is_some_and(|r| r.contains(x, y)) {
                            self.audio_ctrl.adjust_source_volume(step as i8);
                            self.refresh_audio();
                            needs_redraw = true;
                        } else if self.hits.speaker.is_some_and(|r| r.contains(x, y)) {
                            self.audio_ctrl.adjust_sink_volume(step as i8);
                            self.refresh_audio();
                            needs_redraw = true;
                        }
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_RIGHT => {
                    if self.audio_ctrl.is_available() {
                        if self.hits.mic.is_some_and(|r| r.contains(x, y)) {
                            self.audio_ctrl.toggle_source_mute();
                            self.refresh_audio();
                            needs_redraw = true;
                        } else if self.hits.speaker.is_some_and(|r| r.contains(x, y)) {
                            self.audio_ctrl.toggle_sink_mute();
                            self.refresh_audio();
                            needs_redraw = true;
                        }
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    if let Some(pill) = self.hit_test_pill(x, y) {
                        match pill {
                            HoveredPill::Launcher => {
                                self.close_other_panels(Some(HoveredPill::Launcher));
                                self.launcher_panel.toggle();
                                self.sync_keyboard_interactivity();
                            }
                            HoveredPill::Metrics => {
                                self.close_other_panels(Some(HoveredPill::Metrics));
                                if self.metrics_panel.toggle() {
                                    let fresh_window =
                                        self.last_sample.elapsed() >= Duration::from_millis(250);
                                    if fresh_window {
                                        let usage = self.sample_detailed_metrics();
                                        self.cat_state = state_cat(usage);
                                        self.cat_anim.set_target(
                                            self.cat_state,
                                            self.config.animations.enabled
                                                && self.config.modules.cat,
                                        );
                                        format_percent(&mut self.cpu_text, usage);
                                        self.last_sample = Instant::now();
                                    } else {
                                        let prev_pct =
                                            self.metrics_panel.cpu_details_mut().total_percent;
                                        let _ = self
                                            .cpu
                                            .sample_details(self.metrics_panel.cpu_details_mut());
                                        self.metrics_panel.cpu_details_mut().total_percent =
                                            prev_pct;
                                        self.format_temp_text();
                                        let ram = ram_details();
                                        format_percent(&mut self.ram_text, ram.percent());
                                        self.metrics_panel.set_ram_details(ram);
                                    }
                                }
                            }
                            HoveredPill::Weather => {
                                self.close_other_panels(None);
                                self.weather_loader
                                    .force_refresh(self.config.weather.location.as_str());
                            }
                            HoveredPill::Keyboard => {
                                self.close_other_panels(None);
                                let dev = self.keyboard.as_ref().map(|k| k.device.as_str());
                                keyboard::switch_next(dev);
                                self.keyboard = keyboard::active_layout();
                            }
                            HoveredPill::Audio => {
                                self.close_other_panels(Some(HoveredPill::Audio));
                                if self.audio_panel.toggle() {
                                    self.refresh_audio();
                                }
                            }
                            HoveredPill::Network => {
                                self.close_other_panels(Some(HoveredPill::Network));
                                if self.network_panel.toggle() {
                                    let details = network_details();
                                    self.network = details.status;
                                    self.network_panel.update_details(details);
                                }
                            }
                            HoveredPill::Clock => {
                                self.close_other_panels(Some(HoveredPill::Clock));
                                self.clock_panel.toggle();
                            }
                            HoveredPill::Power => {
                                self.close_other_panels(Some(HoveredPill::Power));
                                self.power_panel.toggle();
                            }
                        }
                        self.sync_surface_height();
                        needs_redraw = true;
                    } else if let Some(ws_id) = self.hit_test_workspace(x, y) {
                        self.close_other_panels(None);
                        workspaces::switch_to(ws_id);
                        self.poll_workspaces();
                        needs_redraw = true;
                    } else if let Some(app) = self.launcher_panel.click(x, y) {
                        self.sync_keyboard_interactivity();
                        self.sync_surface_height();
                        apps::launch_app(&app);
                        needs_redraw = true;
                    } else if self.launcher_panel.contains(x, y) {
                        needs_redraw = true;
                    } else if self.clock_panel.click(x, y) {
                        needs_redraw = true;
                    } else if let Some(action) = self.audio_panel.click(x, y) {
                        match action {
                            AudioPanelAction::ToggleSinkMute => self.audio_ctrl.toggle_sink_mute(),
                            AudioPanelAction::ToggleSourceMute => {
                                self.audio_ctrl.toggle_source_mute()
                            }
                            AudioPanelAction::SetSinkVolume(v) => {
                                self.audio_ctrl.set_sink_volume(v)
                            }
                            AudioPanelAction::SetSourceVolume(v) => {
                                self.audio_ctrl.set_source_volume(v)
                            }
                        }
                        self.refresh_audio();
                        needs_redraw = true;
                    } else if let Some(action) = self.power_panel.click(x, y) {
                        action.execute();
                        needs_redraw = true;
                    } else if self.power_panel.contains(x, y) {
                        // Armed confirmation changed inside power panel.
                        needs_redraw = true;
                    } else if self.island.click(x, y) {
                        self.close_other_panels(None);
                        needs_redraw = true;
                    } else if self.any_panel_open() && !self.any_panel_contains(x, y) {
                        self.close_other_panels(None);
                        needs_redraw = true;
                    }
                }
                _ => {}
            }
        }
        if needs_redraw && self.configured {
            let dt = self.last_draw.elapsed().as_secs_f32();
            self.advance_animations(dt);
            self.last_draw = Instant::now();
            self.draw();
        }
    }
}

impl CompositorHandler for Bar {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Bar {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Bar {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_compositor!(Bar);
delegate_output!(Bar);
delegate_seat!(Bar);
delegate_pointer!(Bar);
delegate_shm!(Bar);
delegate_layer!(Bar);
delegate_registry!(Bar);

impl ProvidesRegistryState for Bar {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_rect_builds_expected_bounds() {
        let path = rounded_rect(0.0, 0.0, 100.0, 34.0, RADIUS).expect("valid path");
        let bounds = path.bounds();
        assert_eq!(bounds.left(), 0.0);
        assert_eq!(bounds.top(), 0.0);
        assert_eq!(bounds.right(), 100.0);
        assert_eq!(bounds.bottom(), 34.0);
    }

    #[test]
    fn paint_background_fills_center_and_rounds_corners() {
        let mut pixmap = Pixmap::new(100, HEIGHT).expect("valid pixmap");
        let bg = Colors::default().background;
        paint_background(&mut pixmap, bg);

        let corner = pixmap.pixel(0, 0).expect("corner pixel");
        assert_eq!(corner.alpha(), 0);

        let center = pixmap.pixel(50, HEIGHT / 2).expect("center pixel");
        assert_eq!(center.alpha(), bg.3);
        assert!(center.red() > 0 && center.red() <= bg.0);
    }

    #[test]
    fn frame_interval_matches_cat_activity() {
        assert_eq!(frame_interval(&State::Sleeping), Duration::from_millis(50));
        assert_eq!(frame_interval(&State::Awake), Duration::from_millis(50));
        assert_eq!(frame_interval(&State::Walking), Duration::from_millis(33));
        assert_eq!(frame_interval(&State::Agitated), Duration::from_millis(33));
    }

    #[test]
    fn format_percent_clamps_and_rounds() {
        let mut buf = String::new();
        format_percent(&mut buf, -5.0);
        assert_eq!(buf, "0%");
        format_percent(&mut buf, 42.6);
        assert_eq!(buf, "43%");
        format_percent(&mut buf, 120.0);
        assert_eq!(buf, "100%");
    }

    #[test]
    fn paint_side_pills_renders_metrics_workspaces_battery_and_clock() {
        let mut renderer = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(1280, HEIGHT).expect("valid pixmap");
        let ws = vec![
            Workspace { id: 1, active: false, windows: 2 },
            Workspace { id: 2, active: true, windows: 1 },
            Workspace { id: 3, active: false, windows: 0 },
        ];
        let mut hits = Vec::new();
        let mut ind_x = None;
        let mut ind_target = None;
        let bat = Battery {
            percent: "85".to_string(),
            state: "Discharging".to_string(),
        };

        let net_wifi = NetworkStatus {
            kind: NetworkKind::Wifi { strength: 82 },
            limited: false,
            vpn: true,
        };
        let colors = Colors::default();
        let mods = ModulesConfig::default();
        let (min_x_full, max_x_full) = paint_side_pills(
            &mut pixmap,
            &mut renderer,
            "21:45",
            "24%",
            "61%",
            &ws,
            &mut hits,
            None,
            &mut ind_x,
            &mut ind_target,
            net_wifi,
            0.0,
            Some(&bat),
            "85%",
            &colors,
            &mods,
        );

        assert_eq!(hits.len(), 3);
        assert_eq!(hits[1].id, 2);
        assert_eq!(ind_target, Some(hits[1].x));
        assert_eq!(ind_x, Some(hits[1].x));

        let mut pixmap_minimal = Pixmap::new(1280, HEIGHT).expect("valid pixmap");
        let mut empty_hits = Vec::new();
        let (min_x_min, max_x_min) = paint_side_pills(
            &mut pixmap_minimal,
            &mut renderer,
            "21:45",
            "24%",
            "61%",
            &[],
            &mut empty_hits,
            None,
            &mut None,
            &mut None,
            NetworkStatus {
                kind: NetworkKind::Ethernet,
                limited: false,
                vpn: false,
            },
            0.0,
            None,
            "",
            &colors,
            &mods,
        );

        assert!(empty_hits.is_empty());
        assert!(min_x_full > min_x_min, "workspaces pill should expand left bounds");
        assert!(
            max_x_full < max_x_min,
            "combined network+battery pill should be wider than standalone network pill"
        );
        assert!(max_x_full - min_x_full > 400.0);
    }

    /// Generates a refined obsidian-indigo atmospheric wallpaper with layered
    /// silk horizon ridges and crisp rim highlights so frosted-glass blur behind
    /// the bar and expanded cards looks clean and editorial.
    fn build_preview_wallpaper(w: u32, h: u32) -> Pixmap {
        use tiny_skia::{Color, GradientStop, LinearGradient, Point, RadialGradient, SpreadMode};

        let mut pm = Pixmap::new(w, h).unwrap();
        let (wf, hf) = (w as f32, h as f32);

        // Deep obsidian-to-midnight-slate atmospheric gradient.
        let base = LinearGradient::new(
            Point::from_xy(0.0, 0.0),
            Point::from_xy(wf, hf),
            vec![
                GradientStop::new(0.0, Color::from_rgba8(9, 12, 20, 255)),
                GradientStop::new(0.38, Color::from_rgba8(14, 21, 36, 255)),
                GradientStop::new(0.72, Color::from_rgba8(20, 18, 34, 255)),
                GradientStop::new(1.0, Color::from_rgba8(9, 14, 22, 255)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        pm.fill_rect(
            tiny_skia::Rect::from_xywh(0.0, 0.0, wf, hf).unwrap(),
            &Paint {
                shader: base,
                ..Paint::default()
            },
            Transform::identity(),
            None,
        );

        // Restrained studio color blooms (champagne, steel-blue, twilight violet, deep teal).
        let orbs: [(f32, f32, f32, (u8, u8, u8, u8)); 4] = [
            (0.16, 0.22, 0.30, (176, 134, 78, 86)),
            (0.46, 0.14, 0.34, (66, 118, 214, 92)),
            (0.74, 0.36, 0.30, (116, 78, 178, 82)),
            (0.88, 0.78, 0.28, (36, 142, 152, 74)),
        ];
        for (ox, oy, or, c) in orbs {
            let cx = wf * ox;
            let cy = hf * oy;
            let r = wf.max(hf) * or;
            if let Some(rg) = RadialGradient::new(
                Point::from_xy(cx, cy),
                Point::from_xy(cx, cy),
                r,
                vec![
                    GradientStop::new(0.0, Color::from_rgba8(c.0, c.1, c.2, c.3)),
                    GradientStop::new(0.50, Color::from_rgba8(c.0, c.1, c.2, c.3 / 3)),
                    GradientStop::new(1.0, Color::from_rgba8(c.0, c.1, c.2, 0)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                pm.fill_rect(
                    tiny_skia::Rect::from_xywh(0.0, 0.0, wf, hf).unwrap(),
                    &Paint {
                        shader: rg,
                        ..Paint::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }

        // Layered sweeping silk glass ridges with delicate specular rim lighting.
        let ridges: [(f32, f32, f32, f32, (u8, u8, u8, u8), (u8, u8, u8, u8)); 3] = [
            // (left_y, c1_y, c2_y, right_y, top_fill, rim_color)
            (0.62, 0.26, 0.72, 0.38, (24, 34, 58, 145), (168, 200, 255, 58)),
            (0.76, 0.44, 0.84, 0.56, (18, 24, 42, 168), (218, 198, 162, 46)),
            (0.88, 0.64, 0.94, 0.74, (11, 15, 24, 205), (140, 215, 224, 40)),
        ];
        for (ly, c1y, c2y, ry, fill_c, rim_c) in ridges {
            let mut pb = PathBuilder::new();
            pb.move_to(0.0, hf * ly);
            pb.cubic_to(wf * 0.30, hf * c1y, wf * 0.68, hf * c2y, wf, hf * ry);
            pb.line_to(wf, hf);
            pb.line_to(0.0, hf);
            pb.close();
            if let Some(fill_path) = pb.finish() {
                let lg = LinearGradient::new(
                    Point::from_xy(0.0, hf * (ly.min(c1y).min(ry))),
                    Point::from_xy(0.0, hf),
                    vec![
                        GradientStop::new(0.0, Color::from_rgba8(fill_c.0, fill_c.1, fill_c.2, fill_c.3)),
                        GradientStop::new(1.0, Color::from_rgba8(8, 11, 18, 235)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                )
                .unwrap();
                pm.fill_path(
                    &fill_path,
                    &Paint {
                        shader: lg,
                        anti_alias: true,
                        ..Paint::default()
                    },
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }

            let mut rim = PathBuilder::new();
            rim.move_to(0.0, hf * ly);
            rim.cubic_to(wf * 0.30, hf * c1y, wf * 0.68, hf * c2y, wf, hf * ry);
            if let Some(rim_path) = rim.finish() {
                let mut rp = Paint::default();
                rp.set_color_rgba8(rim_c.0, rim_c.1, rim_c.2, rim_c.3);
                rp.anti_alias = true;
                pm.stroke_path(
                    &rim_path,
                    &rp,
                    &Stroke {
                        width: 1.25,
                        ..Stroke::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }

        // Subtle radial edge vignette for studio depth.
        if let Some(vig) = RadialGradient::new(
            Point::from_xy(wf * 0.5, hf * 0.45),
            Point::from_xy(wf * 0.5, hf * 0.45),
            wf.max(hf) * 0.72,
            vec![
                GradientStop::new(0.55, Color::from_rgba8(0, 0, 0, 0)),
                GradientStop::new(1.0, Color::from_rgba8(4, 6, 10, 128)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            pm.fill_rect(
                tiny_skia::Rect::from_xywh(0.0, 0.0, wf, hf).unwrap(),
                &Paint {
                    shader: vig,
                    ..Paint::default()
                },
                Transform::identity(),
                None,
            );
        }

        pm
    }

    /// Fast 3-pass separable box blur approximating a Gaussian frosted-glass backdrop blur.
    fn blur_pixmap_copy(src: &Pixmap, radius: usize) -> Pixmap {
        let w = src.width() as usize;
        let h = src.height() as usize;
        let mut buf = src.data().to_vec();
        let mut tmp = vec![0u8; buf.len()];
        let win = (radius * 2 + 1) as u32;

        for _ in 0..3 {
            // Horizontal pass.
            for y in 0..h {
                let row = y * w * 4;
                let mut sr = 0u32;
                let mut sg = 0u32;
                let mut sb = 0u32;
                for k in -(radius as isize)..=(radius as isize) {
                    let cx = k.clamp(0, w as isize - 1) as usize;
                    let i = row + cx * 4;
                    sr += buf[i] as u32;
                    sg += buf[i + 1] as u32;
                    sb += buf[i + 2] as u32;
                }
                for x in 0..w {
                    let out = row + x * 4;
                    tmp[out] = (sr / win) as u8;
                    tmp[out + 1] = (sg / win) as u8;
                    tmp[out + 2] = (sb / win) as u8;
                    tmp[out + 3] = 255;

                    let rem_x = (x as isize - radius as isize).clamp(0, w as isize - 1) as usize;
                    let add_x = (x as isize + radius as isize + 1).clamp(0, w as isize - 1) as usize;
                    let ri = row + rem_x * 4;
                    let ai = row + add_x * 4;
                    sr = sr + buf[ai] as u32 - buf[ri] as u32;
                    sg = sg + buf[ai + 1] as u32 - buf[ri + 1] as u32;
                    sb = sb + buf[ai + 2] as u32 - buf[ri + 2] as u32;
                }
            }
            // Vertical pass.
            for x in 0..w {
                let mut sr = 0u32;
                let mut sg = 0u32;
                let mut sb = 0u32;
                for k in -(radius as isize)..=(radius as isize) {
                    let cy = k.clamp(0, h as isize - 1) as usize;
                    let i = (cy * w + x) * 4;
                    sr += tmp[i] as u32;
                    sg += tmp[i + 1] as u32;
                    sb += tmp[i + 2] as u32;
                }
                for y in 0..h {
                    let out = (y * w + x) * 4;
                    buf[out] = (sr / win) as u8;
                    buf[out + 1] = (sg / win) as u8;
                    buf[out + 2] = (sb / win) as u8;
                    buf[out + 3] = 255;

                    let rem_y = (y as isize - radius as isize).clamp(0, h as isize - 1) as usize;
                    let add_y = (y as isize + radius as isize + 1).clamp(0, h as isize - 1) as usize;
                    let ri = (rem_y * w + x) * 4;
                    let ai = (add_y * w + x) * 4;
                    sr = sr + tmp[ai] as u32 - tmp[ri] as u32;
                    sg = sg + tmp[ai + 1] as u32 - tmp[ri + 1] as u32;
                    sb = sb + tmp[ai + 2] as u32 - tmp[ri + 2] as u32;
                }
            }
        }

        let mut out = Pixmap::new(src.width(), src.height()).unwrap();
        out.data_mut().copy_from_slice(&buf);
        out
    }

    /// Composites a translucent bar (and optional expanded rectangular music card) onto `canvas`
    /// using a pre-blurred wallpaper copy to simulate Hyprland `layerrule = blur, astatine`.
    #[allow(clippy::too_many_arguments)]
    fn composite_with_backdrop_blur(
        canvas: &mut Pixmap,
        blurred_bg: &Pixmap,
        bar_pm: &Pixmap,
        dst_x: i32,
        dst_y: i32,
        bar_w: u32,
        bar_h: u32,
        bar_radius: f32,
        expanded_card: Option<(f32, f32, f32, f32, f32)>,
        second_card: Option<(f32, f32, f32, f32, f32)>,
    ) {
        let fx = dst_x as f32;
        let fy = dst_y as f32;

        // Soft ambient drop shadow beneath the floating bar.
        if let Some(shadow) = rounded_rect(fx + 2.0, fy + 4.0, bar_w as f32 - 4.0, bar_h as f32, bar_radius) {
            let mut sp = Paint::default();
            sp.set_color_rgba8(0, 0, 0, 72);
            sp.anti_alias = true;
            canvas.fill_path(&shadow, &sp, FillRule::Winding, Transform::identity(), None);
        }

        // Clipped frosted-glass backdrop inside the floating bar + any expanded cards.
        if let Some(mut mask) = tiny_skia::Mask::new(canvas.width(), canvas.height()) {
            if let Some(bar_path) = rounded_rect(fx, fy, bar_w as f32, bar_h as f32, bar_radius) {
                mask.fill_path(&bar_path, FillRule::Winding, true, Transform::identity());
            }
            for card in [expanded_card, second_card].into_iter().flatten() {
                let (cx, cy, cw, ch, cr) = card;
                if let Some(card_path) = rounded_rect(fx + cx, fy + cy, cw, ch, cr) {
                    mask.fill_path(&card_path, FillRule::Winding, true, Transform::identity());
                }
            }
            canvas.draw_pixmap(
                0,
                0,
                blurred_bg.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                Some(&mask),
            );
        }

        // Subtle glass rim highlight around the outer floating bar (drawn underneath expanded cards).
        if let Some(bar_path) =
            rounded_rect(fx + 0.5, fy + 0.5, bar_w as f32 - 1.0, bar_h as f32 - 1.0, bar_radius)
        {
            let mut hp = Paint::default();
            hp.set_color_rgba8(255, 255, 255, 28);
            hp.anti_alias = true;
            let stroke = Stroke {
                width: 1.0,
                ..Stroke::default()
            };
            canvas.stroke_path(&bar_path, &hp, &stroke, Transform::identity(), None);
        }

        // Actual translucent bar + widgets + expanded island.
        canvas.draw_pixmap(
            dst_x,
            dst_y,
            bar_pm.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    #[test]
    #[ignore = "manual preview generator"]
    fn generate_preview_png() {
        use crate::data::music::Track;
        use crate::data::ram::RamDetails;

        let bar_w: u32 = 1280;
        let pad_x: u32 = 24;
        let canvas_w = bar_w + pad_x * 2;
        let row_heights: [u32; 4] = [266, 74, 132, 78];
        let top_pad: u32 = 18;
        let canvas_h = top_pad * 2 + row_heights.iter().sum::<u32>();

        let mut canvas = build_preview_wallpaper(canvas_w, canvas_h);
        let blurred_bg = blur_pixmap_copy(&canvas, 14);

        let mut text = TextRenderer::new().unwrap();
        let mods = ModulesConfig::default();

        type Scenario<'a> = (
            &'a str,
            State,
            f32,
            &'a str,
            &'a str,
            i32,
            &'a str,
            Option<(&'a str, &'a str)>,
            Option<Track>,
            bool, // expanded rectangular music card
            bool, // expanded CPU/RAM details card
        );
        let scenarios: [Scenario; 4] = [
            (
                "gold (default) — Expanded CPU/RAM details card · sharper expanded Octocat cover · simulated glass blur",
                State::Awake,
                1.2,
                "28%",
                "61%",
                2,
                "21:45",
                Some(("85", "Discharging")),
                Some(Track {
                    title: "Midnight City".to_string(),
                    artist: "M83".to_string(),
                    playing: true,
                    position: 112,
                    length: 243,
                }),
                true,
                true,
            ),
            (
                "tokyo-night — Sleeping (balanced proportions) · idle · desktop standalone Ethernet pill",
                State::Sleeping,
                2.5,
                "6%",
                "48%",
                1,
                "21:45",
                None,
                None,
                false,
                false,
            ),
            (
                "catppuccin — Expanded paused card · sharper warm cover · Wi-Fi fair · charging 42%",
                State::Walking,
                0.3,
                "54%",
                "72%",
                3,
                "21:45",
                Some(("42", "Charging")),
                Some(Track {
                    title: "Resonance".to_string(),
                    artist: "HOME".to_string(),
                    playing: false,
                    position: 94,
                    length: 212,
                }),
                true,
                false,
            ),
            (
                "emerald — Agitated · compact pill · truncated title · offline · low battery 12%",
                State::Agitated,
                0.2,
                "88%",
                "84%",
                4,
                "21:45",
                Some(("12", "Discharging")),
                Some(Track {
                    title: "A Very Long Synthwave Track Title That Truncates Cleanly".to_string(),
                    artist: "Astatine Radio".to_string(),
                    playing: true,
                    position: 198,
                    length: 260,
                }),
                false,
                false,
            ),
        ];

        let mut row_y = top_pad;
        for (
            idx,
            (caption, state, anim_t, cpu, ram, active_ws, clock, bat_spec, track, expanded, show_metrics),
        ) in scenarios.into_iter().enumerate()
        {
            text.draw_baseline(
                &mut canvas,
                caption,
                pad_x as f32 + 4.0,
                row_y as f32 + 13.0,
                11.0,
                (232, 234, 244, 235),
            );

            let ws = (1..=4)
                .map(|id| Workspace {
                    id,
                    active: id == active_ws,
                    windows: if id <= 3 { 2 } else { 0 },
                })
                .collect::<Vec<_>>();
            let bat = bat_spec.map(|(p, s)| Battery {
                percent: p.to_string(),
                state: s.to_string(),
            });
            let mut bat_text = String::new();
            format_battery_text(&mut bat_text, bat.as_ref());

            let colors = match idx {
                1 => Colors::preset("tokyo-night").unwrap(),
                2 => Colors::preset("catppuccin").unwrap(),
                3 => Colors::preset("emerald").unwrap(),
                _ => Colors::default(),
            };

            let mut island = Island::new();
            island.set_colors(colors);
            island.set_track(track);
            let art = match idx {
                0 => load_demo_cover().or_else(|| {
                    Some(sample_album_art(
                        (195, 55, 165),
                        (255, 140, 66),
                        (82, 42, 165),
                    ))
                }),
                2 => Some(sample_album_art(
                    (242, 118, 152),
                    (250, 198, 110),
                    (118, 72, 178),
                )),
                3 => Some(sample_album_art(
                    (28, 195, 170),
                    (46, 120, 235),
                    (125, 52, 196),
                )),
                _ => None,
            };
            island.set_art(art);
            island.set_expanded(expanded);
            island.snap_animations();

            let mut metrics_panel = MetricsPanel::new();
            metrics_panel.set_colors(colors);
            if show_metrics {
                for s in [
                    18.0, 22.0, 20.0, 26.0, 31.0, 29.0, 24.0, 22.0, 35.0, 42.0, 38.0, 33.0, 27.0,
                    25.0, 28.0, 30.0,
                ] {
                    metrics_panel.push_cpu_sample(s);
                }
                let details = metrics_panel.cpu_details_mut();
                details.cores = vec![24.0, 36.0, 18.0, 48.0, 29.0, 14.0, 31.0, 22.0];
                details.load_avg = [1.24, 0.98, 0.72];
                details.freq_ghz = Some(3.62);
                details.temp_c = Some(52.0);
                metrics_panel.set_ram_details(RamDetails {
                    total_kib: 16 * 1024 * 1024,
                    available_kib: 6_390_000,
                    used_kib: 10_387_216,
                    cached_kib: 2_621_440,
                    buffers_kib: 327_680,
                    swap_total_kib: 4 * 1024 * 1024,
                    swap_used_kib: 900 * 1024,
                });
                metrics_panel.set_anchor_x(METRICS_PILL_X);
                metrics_panel.toggle();
                for _ in 0..40 {
                    metrics_panel.advance(0.03);
                }
            }

            let surf_h = island
                .required_surface_height(HEIGHT)
                .max(metrics_panel.required_surface_height(HEIGHT));
            let mut bar_pm = Pixmap::new(bar_w, surf_h).unwrap();
            paint_background_with_radius(&mut bar_pm, colors.background, RADIUS);
            let cat_anim = CatAnimator::new(state);
            draw_cat_animated(
                &mut bar_pm,
                &cat_anim,
                anim_t,
                CAT_X,
                CAT_BASE_Y,
                CAT_SCALE,
                colors.accent_rgb(),
            );
            let mut hits = Vec::new();
            let net = match idx {
                0 => NetworkStatus {
                    kind: NetworkKind::Wifi { strength: 90 },
                    limited: false,
                    vpn: true,
                },
                1 => NetworkStatus {
                    kind: NetworkKind::Ethernet,
                    limited: false,
                    vpn: false,
                },
                2 => NetworkStatus {
                    kind: NetworkKind::Wifi { strength: 45 },
                    limited: false,
                    vpn: false,
                },
                _ => NetworkStatus {
                    kind: NetworkKind::Offline,
                    limited: false,
                    vpn: false,
                },
            };
            let (min_x, max_x) = paint_side_pills_inner(
                &mut bar_pm,
                &mut text,
                clock,
                cpu,
                ram,
                &ws,
                &mut hits,
                None,
                &mut None,
                &mut None,
                net,
                anim_t,
                bat.as_ref(),
                &bat_text,
                &colors,
                &mods,
                None,
                false,
                show_metrics,
            );
            island.draw(&mut bar_pm, &mut text, bar_w as f32, HEIGHT as f32, min_x, max_x);
            if show_metrics {
                metrics_panel.draw(&mut bar_pm, &mut text, bar_w as f32, HEIGHT as f32);
            }

            composite_with_backdrop_blur(
                &mut canvas,
                &blurred_bg,
                &bar_pm,
                pad_x as i32,
                (row_y + 20) as i32,
                bar_w,
                HEIGHT,
                RADIUS,
                island.expanded_rect(),
                metrics_panel.expanded_rect(),
            );
            row_y += row_heights[idx];
        }

        std::fs::create_dir_all("assets/v0.7.0-beta").unwrap();
        canvas.save_png("assets/v0.7.0-beta/preview.png").unwrap();
    }

    #[test]
    #[ignore = "manual preview generator"]
    fn generate_preview_gif() {
        use crate::data::config::AnimationsConfig;
        use crate::data::music::Track;
        use crate::data::ram::RamDetails;
        use std::process::Command;

        let bar_w: u32 = 1120;
        let pad_x: u32 = 20;
        let pad_top: u32 = 18;
        let pad_bottom: u32 = 18;
        let surf_h: u32 = 234;
        let canvas_w = bar_w + pad_x * 2;
        let canvas_h = pad_top + surf_h + pad_bottom;

        let fps: u32 = 30;
        let dt = 1.0_f32 / fps as f32;
        let total_frames: u32 = 276; // 9.2s seamless loop

        let bg = build_preview_wallpaper(canvas_w, canvas_h);
        let blurred_bg = blur_pixmap_copy(&bg, 14);

        let frames_dir = std::env::temp_dir().join("astatine_preview_gif_frames");
        let _ = std::fs::remove_dir_all(&frames_dir);
        std::fs::create_dir_all(&frames_dir).unwrap();

        let mut text = TextRenderer::new().unwrap();
        let mods = ModulesConfig::default();
        let anim_cfg = AnimationsConfig::default();
        let mut island = Island::new();
        let mut metrics_panel = MetricsPanel::new();
        metrics_panel.set_anchor_x(METRICS_PILL_X);
        for s in [14.0, 18.0, 22.0, 25.0, 29.0, 24.0, 28.0, 32.0] {
            metrics_panel.push_cpu_sample(s);
        }
        {
            let d = metrics_panel.cpu_details_mut();
            d.cores = vec![24.0, 38.0, 19.0, 46.0, 31.0, 16.0, 33.0, 27.0];
            d.load_avg = [1.24, 0.98, 0.72];
            d.freq_ghz = Some(3.62);
            d.temp_c = Some(52.0);
        }
        metrics_panel.set_ram_details(RamDetails {
            total_kib: 16 * 1024 * 1024,
            available_kib: 6_390_000,
            used_kib: 10_387_216,
            cached_kib: 2_621_440,
            buffers_kib: 327_680,
            swap_total_kib: 4 * 1024 * 1024,
            swap_used_kib: 900 * 1024,
        });
        let mut cat_anim = CatAnimator::new(State::Sleeping);
        let mut ws_ind_x: Option<f32> = None;
        let mut ws_ind_target: Option<f32> = None;
        let mut current_stage: u8 = 255;

        let octocat = load_demo_cover();

        for frame in 0..total_frames {
            let t = frame as f32 * dt;

            // Timeline:
            //   0: idle (No media, Sleeping)
            //   1: appear compact with blurred Octocat cover (Awake transition)
            //   2: expand music card (sharper cover focuses in) + open CPU/RAM details card
            //   3: track change inside expanded card (tokyo-night, Walking transition)
            //   4: collapse both cards back to compact paused pill (catppuccin, Agitated morph)
            //   5: disappear back to idle (seamless loop, Sleeping)
            let (stage, cat_state, cpu, ram, bat_spec): (
                u8,
                State,
                &str,
                &str,
                (&str, &str),
            ) = if t < 1.0 {
                (0, State::Sleeping, "8%", "46%", ("85", "Discharging"))
            } else if t < 2.2 {
                (1, State::Awake, "24%", "58%", ("85", "Discharging"))
            } else if t < 4.7 {
                (2, State::Awake, "28%", "60%", ("85", "Discharging"))
            } else if t < 6.4 {
                (3, State::Walking, "54%", "71%", ("84", "Discharging"))
            } else if t < 7.9 {
                (4, State::Agitated, "82%", "80%", ("42", "Charging"))
            } else {
                (5, State::Sleeping, "8%", "46%", ("85", "Discharging"))
            };

            let active_ws = if t < 1.8 {
                1
            } else if t < 4.4 {
                2
            } else if t < 6.2 {
                3
            } else if t < 7.7 {
                4
            } else {
                1
            };

            if stage != current_stage {
                current_stage = stage;
                cat_anim.set_target(cat_state, true);
                match stage {
                    0 | 5 => {
                        metrics_panel.close();
                        island.set_expanded(false);
                        island.set_track(None);
                        island.set_art(None);
                    }
                    1 => {
                        metrics_panel.close();
                        island.set_expanded(false);
                        island.set_track(Some(Track {
                            title: "Midnight City".to_string(),
                            artist: "M83".to_string(),
                            playing: true,
                            position: 112,
                            length: 243,
                        }));
                        island.set_art(octocat.clone().or_else(|| {
                            Some(sample_album_art(
                                (195, 55, 165),
                                (255, 140, 66),
                                (82, 42, 165),
                            ))
                        }));
                    }
                    2 => {
                        island.set_expanded(true);
                        if !metrics_panel.is_open() {
                            metrics_panel.toggle();
                        }
                    }
                    3 => {
                        metrics_panel.close();
                        island.set_expanded(true);
                        island.set_track(Some(Track {
                            title: "A Very Long Synthwave Track Title That Truncates Cleanly"
                                .to_string(),
                            artist: "Astatine Radio".to_string(),
                            playing: true,
                            position: 165,
                            length: 260,
                        }));
                        island.set_art(Some(sample_album_art(
                            (42, 182, 245),
                            (122, 92, 250),
                            (235, 78, 158),
                        )));
                    }
                    4 => {
                        metrics_panel.close();
                        island.set_expanded(false);
                        island.set_track(Some(Track {
                            title: "Resonance".to_string(),
                            artist: "HOME".to_string(),
                            playing: false,
                            position: 94,
                            length: 212,
                        }));
                        island.set_art(Some(sample_album_art(
                            (242, 118, 152),
                            (250, 198, 110),
                            (118, 72, 178),
                        )));
                    }
                    _ => {}
                }
            } else if (stage == 1 || stage == 2) && frame % fps == 0 {
                let elapsed = (t - 1.0).max(0.0) as u64;
                island.set_track(Some(Track {
                    title: "Midnight City".to_string(),
                    artist: "M83".to_string(),
                    playing: true,
                    position: 112 + elapsed * 14,
                    length: 243,
                }));
                metrics_panel.push_cpu_sample(24.0 + (elapsed as f32 * 5.0) % 18.0);
            } else if stage == 3 && frame % fps == 0 {
                let elapsed = (t - 4.7).max(0.0) as u64;
                island.set_track(Some(Track {
                    title: "A Very Long Synthwave Track Title That Truncates Cleanly"
                        .to_string(),
                    artist: "Astatine Radio".to_string(),
                    playing: true,
                    position: 165 + elapsed * 18,
                    length: 260,
                }));
            }

            island.advance(dt);
            metrics_panel.advance(dt);
            cat_anim.advance(dt, anim_cfg);
            if let (Some(curr), Some(target)) = (ws_ind_x, ws_ind_target) {
                let diff = target - curr;
                if diff.abs() < 0.35 {
                    ws_ind_x = Some(target);
                } else {
                    let factor = 1.0 - (-WS_LERP_SPEED * dt).exp();
                    ws_ind_x = Some(curr + diff * factor);
                }
            }

            let ws = (1..=4)
                .map(|id| Workspace {
                    id,
                    active: id == active_ws,
                    windows: if id <= 3 { 2 } else { 0 },
                })
                .collect::<Vec<_>>();
            let bat = Battery {
                percent: bat_spec.0.to_string(),
                state: bat_spec.1.to_string(),
            };
            let mut bat_text = String::new();
            format_battery_text(&mut bat_text, Some(&bat));

            let colors = match stage {
                3 => Colors::preset("tokyo-night").unwrap(),
                4 => Colors::preset("catppuccin").unwrap(),
                _ => Colors::default(),
            };
            island.set_colors(colors);
            metrics_panel.set_colors(colors);
            let mut bar_pm = Pixmap::new(bar_w, surf_h).unwrap();
            paint_background_with_radius(&mut bar_pm, colors.background, RADIUS);
            draw_cat_animated(
                &mut bar_pm,
                &cat_anim,
                t,
                CAT_X,
                CAT_BASE_Y,
                CAT_SCALE,
                colors.accent_rgb(),
            );
            let mut hits = Vec::new();
            let net = match stage {
                0 => NetworkStatus {
                    kind: NetworkKind::Wifi { strength: 88 },
                    limited: false,
                    vpn: false,
                },
                1 | 2 => NetworkStatus {
                    kind: NetworkKind::Wifi { strength: 88 },
                    limited: false,
                    vpn: true,
                },
                3 => NetworkStatus {
                    kind: NetworkKind::Ethernet,
                    limited: false,
                    vpn: true,
                },
                4 => NetworkStatus {
                    kind: NetworkKind::Wifi { strength: 35 },
                    limited: true,
                    vpn: false,
                },
                _ => NetworkStatus {
                    kind: NetworkKind::Offline,
                    limited: false,
                    vpn: false,
                },
            };
            let (min_x, max_x) = paint_side_pills_inner(
                &mut bar_pm,
                &mut text,
                "21:45",
                cpu,
                ram,
                &ws,
                &mut hits,
                None,
                &mut ws_ind_x,
                &mut ws_ind_target,
                net,
                t,
                Some(&bat),
                &bat_text,
                &colors,
                &mods,
                None,
                false,
                metrics_panel.is_open(),
            );
            island.draw(&mut bar_pm, &mut text, bar_w as f32, HEIGHT as f32, min_x, max_x);
            metrics_panel.draw(&mut bar_pm, &mut text, bar_w as f32, HEIGHT as f32);

            let mut frame_pm = bg.clone();
            composite_with_backdrop_blur(
                &mut frame_pm,
                &blurred_bg,
                &bar_pm,
                pad_x as i32,
                pad_top as i32,
                bar_w,
                HEIGHT,
                RADIUS,
                island.expanded_rect(),
                metrics_panel.expanded_rect(),
            );

            let frame_path = frames_dir.join(format!("frame_{frame:04}.png"));
            frame_pm.save_png(&frame_path).unwrap();
        }

        std::fs::create_dir_all("assets/v0.7.0-beta").unwrap();
        let input_pattern = frames_dir.join("frame_%04d.png");
        let status = Command::new("ffmpeg")
            .args([
                "-y",
                "-framerate",
                &fps.to_string(),
                "-i",
                input_pattern.to_str().unwrap(),
                "-filter_complex",
                "split[s0][s1];[s0]palettegen=max_colors=256:stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=2:diff_mode=rectangle",
                "-loop",
                "0",
                "assets/v0.7.0-beta/preview.gif",
            ])
            .status()
            .expect("ffmpeg must be installed to generate preview.gif");

        let _ = std::fs::remove_dir_all(&frames_dir);
        assert!(status.success(), "ffmpeg failed to encode assets/v0.7.0-beta/preview.gif");
    }

    fn load_demo_cover() -> Option<crate::data::album_art::AlbumArt> {
        let bytes = std::fs::read("assets/demo-cover.png").ok()?;
        crate::data::album_art::decode_and_prepare(&bytes)
    }

    fn sample_album_art(
        c1: (u8, u8, u8),
        c2: (u8, u8, u8),
        c3: (u8, u8, u8),
    ) -> crate::data::album_art::AlbumArt {
        let (w, h) = (64usize, 64usize);
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            let fy = y as f32 / (h - 1) as f32;
            for x in 0..w {
                let fx = x as f32 / (w - 1) as f32;
                let dx = fx - 0.72;
                let dy = fy - 0.42;
                let glow = (1.0 - (dx * dx + dy * dy).sqrt() * 2.2).clamp(0.0, 1.0);
                let r = c1.0 as f32 * (1.0 - fx) + c3.0 as f32 * fx * (1.0 - fy) + c2.0 as f32 * glow;
                let g = c1.1 as f32 * (1.0 - fx) + c3.1 as f32 * fx * (1.0 - fy) + c2.1 as f32 * glow;
                let b = c1.2 as f32 * (1.0 - fx) + c3.2 as f32 * fx * (1.0 - fy) + c2.2 as f32 * glow;
                let i = (y * w + x) * 4;
                rgba[i] = r.round().clamp(0.0, 255.0) as u8;
                rgba[i + 1] = g.round().clamp(0.0, 255.0) as u8;
                rgba[i + 2] = b.round().clamp(0.0, 255.0) as u8;
                rgba[i + 3] = 255;
            }
        }
        crate::data::album_art::AlbumArt::from_rgba_blurred(&rgba, w as u32, h as u32)
            .expect("valid sample art")
    }
}
