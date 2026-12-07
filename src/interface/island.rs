//! Center multitasking island with smooth expand/collapse and track-change animations.
//!
//! Designed around [`IslandMode`] so future modes (such as search or quick
//! actions) can plug in alongside the active music player view.

use std::fmt::Write as _;

use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pixmap, PixmapPaint, PixmapRef, Point, Rect, SpreadMode, Stroke, Transform,
};

use super::text::TextRenderer;
use super::window::rounded_rect;
use crate::data::album_art::{self, AlbumArt, ArtLoader};
use crate::data::config::Colors;
use crate::data::music::{self, Track};

// ---- Compact island measurements (in pixels) ----
const ISLAND_HEIGHT: f32 = 24.0;
const ISLAND_PAD_X: f32 = 9.0;
const IDLE_WIDTH: f32 = 96.0;
const MIN_ACTIVE_WIDTH: f32 = 176.0;
const MAX_ACTIVE_WIDTH: f32 = 285.0;
const MIN_ART_WIDTH: f32 = 240.0;
const MAX_ART_WIDTH: f32 = 342.0;
const ART_EXTRA_WIDTH: f32 = 52.0;
const MIN_DRAW_WIDTH: f32 = 68.0;
const BTN_SIZE: f32 = 17.0;
const BTN_GAP: f32 = 1.5;
const SECTION_GAP: f32 = 7.0;
const PROGRESS_HEIGHT: f32 = 1.8;

// ---- Animation parameters ----
const WIDTH_LERP_SPEED: f32 = 14.0;
const PROGRESS_LERP_SPEED: f32 = 10.0;
const TRANSITION_DURATION: f32 = 0.28;
const SLIDE_OFFSET_PX: f32 = 4.5;

// ---- Typography ----
const LABEL_FONT_SIZE: f32 = 11.5;
const TIME_FONT_SIZE: f32 = 9.8;

// ---- Colors (RGBA) ----
const BORDER_IDLE: (u8, u8, u8, u8) = (255, 255, 255, 30);
const HOVER_BG: (u8, u8, u8, u8) = (255, 255, 255, 28);
const PROGRESS_TRACK: (u8, u8, u8, u8) = (255, 255, 255, 26);

/// Active mode displayed inside the center multitasking island.
///
/// New modes (e.g. search, launcher, notifications) can be added here later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandMode {
    Music,
}

/// Interactive controls exposed by the island.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandAction {
    Previous,
    PlayPause,
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransitionKind {
    None,
    Appear,
    Disappear,
    TrackChange,
}

#[derive(Debug, Clone, Copy)]
struct HitRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl HitRect {
    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// State, animation curves, and layout hitboxes for the center multitasking island.
pub struct Island {
    mode: IslandMode,
    track: Option<Track>,
    label_buf: String,
    prev_label_buf: String,
    time_buf: String,
    prev_rect: Option<HitRect>,
    play_rect: Option<HitRect>,
    next_rect: Option<HitRect>,
    hovered: Option<IslandAction>,
    // Smooth animation state.
    current_width: Option<f32>,
    target_width: f32,
    display_progress: f32,
    target_progress: f32,
    transition_kind: TransitionKind,
    transition_t: f32,
    art_loader: ArtLoader,
    art: Option<AlbumArt>,
    prev_art: Option<AlbumArt>,
    art_fade: f32,
    colors: Colors,
}

impl Island {
    pub fn new() -> Self {
        Self {
            mode: IslandMode::Music,
            track: None,
            label_buf: String::with_capacity(64),
            prev_label_buf: String::with_capacity(64),
            time_buf: String::with_capacity(16),
            prev_rect: None,
            play_rect: None,
            next_rect: None,
            hovered: None,
            current_width: None,
            target_width: IDLE_WIDTH,
            display_progress: 0.0,
            target_progress: 0.0,
            transition_kind: TransitionKind::None,
            transition_t: 1.0,
            art_loader: ArtLoader::new(),
            art: None,
            prev_art: None,
            art_fade: 1.0,
            colors: Colors::default(),
        }
    }

    /// Updates the theme palette used when drawing the island.
    pub fn set_colors(&mut self, colors: Colors) {
        self.colors = colors;
    }

    /// Directly assigns pre-blurred album artwork with a smooth cross-fade.
    pub fn set_art(&mut self, next: Option<AlbumArt>) {
        self.prev_art = self.art.take();
        self.art = next;
        self.art_fade = if self.art.is_some() || self.prev_art.is_some() {
            0.0
        } else {
            1.0
        };
    }

    /// Polls the background artwork thread without blocking. Returns `true` if art updated.
    pub fn poll_art(&mut self) -> bool {
        if let Some(loaded) = self.art_loader.poll() {
            self.set_art(loaded);
            true
        } else {
            false
        }
    }

    /// Queries the current MPRIS player and updates cached display strings and artwork.
    pub fn refresh(&mut self) {
        match self.mode {
            IslandMode::Music => {
                let track = music::current_track();
                let art_url = if track.is_some() {
                    album_art::current_art_url()
                } else {
                    None
                };
                self.set_track(track);
                if self.art_loader.request(art_url) {
                    self.set_art(None);
                }
            }
        }
    }

    /// Replaces the displayed track, detects transitions (appear / disappear /
    /// track change), and reformats cached label/time buffers.
    pub fn set_track(&mut self, track: Option<Track>) {
        let had_track = self.track.is_some();
        let has_track = track.is_some();
        let identity_changed = match (&self.track, &track) {
            (Some(old), Some(new)) => old.title != new.title || old.artist != new.artist,
            _ => false,
        };

        if !had_track && has_track {
            self.prev_label_buf.clear();
            self.transition_kind = TransitionKind::Appear;
            self.transition_t = 0.0;
        } else if had_track && !has_track {
            self.prev_label_buf.clear();
            self.prev_label_buf.push_str(&self.label_buf);
            self.transition_kind = TransitionKind::Disappear;
            self.transition_t = 0.0;
        } else if identity_changed {
            self.prev_label_buf.clear();
            self.prev_label_buf.push_str(&self.label_buf);
            self.transition_kind = TransitionKind::TrackChange;
            self.transition_t = 0.0;
        }

        self.label_buf.clear();
        self.time_buf.clear();
        self.target_progress = 0.0;

        if let Some(ref t) = track {
            if t.artist.is_empty() {
                self.label_buf.push_str(&t.title);
            } else {
                let _ = write!(self.label_buf, "{} — {}", t.title, t.artist);
            }
            if t.length > 0 {
                let _ = write!(
                    self.time_buf,
                    "{} / {}",
                    music::fmt_time(t.position),
                    music::fmt_time(t.length)
                );
                self.target_progress = (t.position as f32 / t.length as f32).clamp(0.0, 1.0);
            }
        }

        if !had_track && has_track {
            self.display_progress = self.target_progress;
        }

        self.track = track;
    }

    /// Immediately finishes any running animation (useful for initial frames or tests).
    #[cfg(test)]
    pub fn snap_animations(&mut self) {
        self.transition_t = 1.0;
        self.transition_kind = TransitionKind::None;
        self.art_fade = 1.0;
        self.prev_art = None;
        self.current_width = None;
        self.display_progress = self.target_progress;
    }

    /// Advances smooth width morphing, content fade/slide, artwork cross-fade, and progress easing.
    pub fn advance(&mut self, dt_secs: f32) {
        let dt = dt_secs.clamp(0.0, 0.1);

        if self.transition_t < 1.0 {
            self.transition_t = (self.transition_t + dt / TRANSITION_DURATION).min(1.0);
            if self.transition_t >= 1.0 {
                self.transition_kind = TransitionKind::None;
                self.prev_label_buf.clear();
            }
        }

        if self.art_fade < 1.0 {
            self.art_fade = (self.art_fade + dt / (TRANSITION_DURATION * 1.25)).min(1.0);
            if self.art_fade >= 1.0 {
                self.prev_art = None;
            }
        }

        if let Some(cw) = self.current_width {
            let diff = self.target_width - cw;
            if diff.abs() < 0.35 {
                self.current_width = Some(self.target_width);
            } else {
                let factor = 1.0 - (-WIDTH_LERP_SPEED * dt).exp();
                self.current_width = Some(cw + diff * factor);
            }
        }

        let pdiff = self.target_progress - self.display_progress;
        if pdiff.abs() < 0.002 {
            self.display_progress = self.target_progress;
        } else {
            let factor = 1.0 - (-PROGRESS_LERP_SPEED * dt).exp();
            self.display_progress += pdiff * factor;
        }
    }

    /// Returns `true` while any island transition is active (requests 60 fps redraws).
    pub fn is_animating(&self) -> bool {
        let width_moving = self
            .current_width
            .is_some_and(|cw| (self.target_width - cw).abs() >= 0.35);
        let progress_moving = (self.target_progress - self.display_progress).abs() >= 0.002;
        self.transition_t < 1.0 || self.art_fade < 1.0 || width_moving || progress_moving
    }

    /// Updates pointer hover state. Returns `true` if a redraw is needed.
    pub fn set_hover(&mut self, pos: Option<(f32, f32)>) -> bool {
        let next = pos.and_then(|(x, y)| self.hit_test(x, y));
        if next != self.hovered {
            self.hovered = next;
            true
        } else {
            false
        }
    }

    /// Returns the interactive control under `(x, y)`, if any.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<IslandAction> {
        if self.prev_rect.is_some_and(|r| r.contains(x, y)) {
            Some(IslandAction::Previous)
        } else if self.play_rect.is_some_and(|r| r.contains(x, y)) {
            Some(IslandAction::PlayPause)
        } else if self.next_rect.is_some_and(|r| r.contains(x, y)) {
            Some(IslandAction::Next)
        } else {
            None
        }
    }

    /// Handles a left click at `(x, y)`. Returns `true` if an action ran.
    pub fn click(&mut self, x: f32, y: f32) -> bool {
        let Some(action) = self.hit_test(x, y) else {
            return false;
        };
        match action {
            IslandAction::Previous => music::previous(),
            IslandAction::PlayPause => music::play_pause(),
            IslandAction::Next => music::next(),
        }
        self.refresh();
        true
    }

    /// Draws the island centered inside the bar, clamped to `[min_x, max_x]`
    /// so it never overlaps the left pills or right pills.
    pub fn draw(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        bar_w: f32,
        bar_h: f32,
        min_x: f32,
        max_x: f32,
    ) {
        self.prev_rect = None;
        self.play_rect = None;
        self.next_rect = None;

        let available = (max_x - min_x).max(0.0);
        if available < MIN_DRAW_WIDTH {
            return;
        }

        match self.mode {
            IslandMode::Music => self.draw_music(pixmap, text, bar_w, bar_h, min_x, max_x),
        }
    }

    fn draw_music(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        bar_w: f32,
        bar_h: f32,
        min_x: f32,
        max_x: f32,
    ) {
        let available = max_x - min_x;
        let y = (bar_h - ISLAND_HEIGHT) * 0.5;
        let radius = ISLAND_HEIGHT * 0.5;
        let ease = ease_out_cubic(self.transition_t);

        let Some(ref track) = self.track else {
            self.target_width = IDLE_WIDTH.min(available);
            let pill_w = self.current_width.get_or_insert(self.target_width).min(available);
            let pill_x = centered_clamped(bar_w, pill_w, min_x, max_x);
            fill_and_stroke_pill(
                pixmap,
                pill_x,
                y,
                pill_w,
                ISLAND_HEIGHT,
                radius,
                self.colors.pill_idle(),
                BORDER_IDLE,
            );

            let alpha_mul = if self.transition_kind == TransitionKind::Disappear {
                ease
            } else {
                1.0
            };
            let dy = if self.transition_kind == TransitionKind::Disappear {
                SLIDE_OFFSET_PX * (1.0 - ease)
            } else {
                0.0
            };

            let label = "No media";
            let label_w = text.measure(label, TIME_FONT_SIZE);
            let dot_r = 2.1;
            let dot_gap = 6.0;
            let content_w = dot_r * 2.0 + dot_gap + label_w;
            let start_x = pill_x + (pill_w - content_w) * 0.5;
            let cy = y + ISLAND_HEIGHT * 0.5 + dy;
            let color = scale_alpha(self.colors.muted, alpha_mul);

            if let Some(dot) = PathBuilder::from_circle(start_x + dot_r, cy, dot_r) {
                fill_path(pixmap, &dot, color);
            }
            let base = text.centered_baseline(bar_h, TIME_FONT_SIZE) + dy;
            text.draw_baseline_clipped(
                pixmap,
                label,
                start_x + dot_r * 2.0 + dot_gap,
                base,
                TIME_FONT_SIZE,
                color,
                (pill_x + 4.0) as i32,
                (pill_x + pill_w - 4.0) as i32,
            );
            return;
        };

        let controls_w = BTN_SIZE * 3.0 + BTN_GAP * 2.0;
        let label_w = text.measure(&self.label_buf, LABEL_FONT_SIZE);
        let has_time = !self.time_buf.is_empty();
        let time_w = if has_time {
            text.measure(&self.time_buf, TIME_FONT_SIZE)
        } else {
            0.0
        };
        let has_art = self.art.is_some() || (self.prev_art.is_some() && self.art_fade < 1.0);
        let desired_w = ISLAND_PAD_X * 2.0
            + controls_w
            + SECTION_GAP
            + label_w
            + if has_time { SECTION_GAP + time_w } else { 0.0 }
            + if has_art { ART_EXTRA_WIDTH } else { 0.0 };
        let (min_w, max_w) = if has_art {
            (MIN_ART_WIDTH, MAX_ART_WIDTH)
        } else {
            (MIN_ACTIVE_WIDTH, MAX_ACTIVE_WIDTH)
        };
        self.target_width = desired_w.clamp(min_w.min(available), max_w.min(available));

        let pill_w = self.current_width.get_or_insert(self.target_width).min(available);
        let pill_x = centered_clamped(bar_w, pill_w, min_x, max_x);

        let border = if track.playing {
            self.colors.accent_border()
        } else {
            BORDER_IDLE
        };
        let appear_alpha = if self.transition_kind == TransitionKind::Appear {
            ease
        } else {
            1.0
        };

        if has_art {
            let buttons_end_x = ISLAND_PAD_X + controls_w + 4.0;
            draw_art_pill(
                pixmap,
                pill_x,
                y,
                pill_w,
                ISLAND_HEIGHT,
                radius,
                buttons_end_x,
                self.prev_art.as_ref(),
                self.art.as_ref(),
                ease_out_cubic(self.art_fade),
                appear_alpha,
                border,
            );
        } else {
            fill_and_stroke_pill(
                pixmap,
                pill_x,
                y,
                pill_w,
                ISLAND_HEIGHT,
                radius,
                self.colors.pill,
                border,
            );
        }

        // Media transport controls on the left side of the island.
        let btn_y = y + (ISLAND_HEIGHT - BTN_SIZE) * 0.5;
        let prev_x = pill_x + ISLAND_PAD_X - 1.5;
        let play_x = prev_x + BTN_SIZE + BTN_GAP;
        let next_x = play_x + BTN_SIZE + BTN_GAP;

        self.prev_rect = Some(HitRect { x: prev_x, y: btn_y, w: BTN_SIZE, h: BTN_SIZE });
        self.play_rect = Some(HitRect { x: play_x, y: btn_y, w: BTN_SIZE, h: BTN_SIZE });
        self.next_rect = Some(HitRect { x: next_x, y: btn_y, w: BTN_SIZE, h: BTN_SIZE });

        draw_control_bg(pixmap, prev_x, btn_y, self.hovered == Some(IslandAction::Previous));
        draw_control_bg(pixmap, play_x, btn_y, self.hovered == Some(IslandAction::PlayPause));
        draw_control_bg(pixmap, next_x, btn_y, self.hovered == Some(IslandAction::Next));

        let cy = y + ISLAND_HEIGHT * 0.5;
        let icon_light = scale_alpha(self.colors.text, appear_alpha);
        let play_color = scale_alpha(
            if track.playing { self.colors.accent } else { self.colors.text },
            appear_alpha,
        );
        draw_prev_icon(pixmap, prev_x + BTN_SIZE * 0.5, cy, icon_light);
        if track.playing {
            draw_pause_icon(pixmap, play_x + BTN_SIZE * 0.5, cy, play_color);
        } else {
            draw_play_icon(pixmap, play_x + BTN_SIZE * 0.5, cy, play_color);
        }
        draw_next_icon(pixmap, next_x + BTN_SIZE * 0.5, cy, icon_light);

        // Decide whether there is room for the timestamp on the right.
        let text_left = next_x + BTN_SIZE + SECTION_GAP;
        let art_right_pad = if has_art && pill_w > MIN_ACTIVE_WIDTH + 28.0 {
            24.0
        } else {
            0.0
        };
        let text_right = pill_x + pill_w - ISLAND_PAD_X - art_right_pad;
        let show_time = has_time && (text_right - text_left) > time_w + SECTION_GAP + 48.0;

        let max_label_w = if show_time {
            (text_right - time_w - SECTION_GAP - text_left).max(0.0)
        } else {
            (text_right - text_left).max(0.0)
        };

        let content_h = if track.length > 0 { bar_h - 1.8 } else { bar_h };
        let base_y = text.centered_baseline(content_h, LABEL_FONT_SIZE);
        let clip_l = text_left.floor() as i32;
        let clip_r = (text_left + max_label_w).ceil() as i32;

        if max_label_w > 12.0 {
            // Outgoing track label slides up & fades out during TrackChange.
            if self.transition_kind == TransitionKind::TrackChange
                && !self.prev_label_buf.is_empty()
                && self.transition_t < 1.0
            {
                let out_color = scale_alpha(self.colors.text, 1.0 - ease);
                let out_y = base_y - SLIDE_OFFSET_PX * ease;
                let prev_w = text.measure(&self.prev_label_buf, LABEL_FONT_SIZE);
                if prev_w <= max_label_w {
                    text.draw_baseline_clipped(
                        pixmap,
                        &self.prev_label_buf,
                        text_left,
                        out_y,
                        LABEL_FONT_SIZE,
                        out_color,
                        clip_l,
                        clip_r,
                    );
                } else {
                    let fitted = fit_text(text, &self.prev_label_buf, LABEL_FONT_SIZE, max_label_w);
                    text.draw_baseline_clipped(
                        pixmap,
                        &fitted,
                        text_left,
                        out_y,
                        LABEL_FONT_SIZE,
                        out_color,
                        clip_l,
                        clip_r,
                    );
                }
            }

            // Incoming/current track label.
            let (in_alpha, in_dy) = match self.transition_kind {
                TransitionKind::Appear | TransitionKind::TrackChange => {
                    (ease, SLIDE_OFFSET_PX * (1.0 - ease))
                }
                _ => (1.0, 0.0),
            };
            let in_color = scale_alpha(self.colors.text, in_alpha);
            if label_w <= max_label_w {
                text.draw_baseline_clipped(
                    pixmap,
                    &self.label_buf,
                    text_left,
                    base_y + in_dy,
                    LABEL_FONT_SIZE,
                    in_color,
                    clip_l,
                    clip_r,
                );
            } else {
                let fitted = fit_text(text, &self.label_buf, LABEL_FONT_SIZE, max_label_w);
                text.draw_baseline_clipped(
                    pixmap,
                    &fitted,
                    text_left,
                    base_y + in_dy,
                    LABEL_FONT_SIZE,
                    in_color,
                    clip_l,
                    clip_r,
                );
            }
        }

        if show_time {
            let time_base = text.centered_baseline(content_h, TIME_FONT_SIZE);
            let time_x = text_right - time_w;
            let t_clip_l = text_left.floor() as i32;
            let t_clip_r = text_right.ceil() as i32;
            if has_art {
                text.draw_baseline_clipped(
                    pixmap,
                    &self.time_buf,
                    time_x,
                    time_base + 0.9,
                    TIME_FONT_SIZE,
                    scale_alpha((0, 0, 0, 175), appear_alpha),
                    t_clip_l,
                    t_clip_r,
                );
            }
            let time_color = if has_art {
                scale_alpha(self.colors.text, appear_alpha * 0.92)
            } else {
                scale_alpha(self.colors.muted, appear_alpha)
            };
            text.draw_baseline_clipped(
                pixmap,
                &self.time_buf,
                time_x,
                time_base,
                TIME_FONT_SIZE,
                time_color,
                t_clip_l,
                t_clip_r,
            );
        }

        // Thin progress bar along the bottom edge of the island.
        if track.length > 0 {
            let progress = self.display_progress.clamp(0.0, 1.0);
            let bar_left = pill_x + radius;
            let bar_span = (pill_w - radius * 2.0).max(0.0);
            let bar_y = y + ISLAND_HEIGHT - PROGRESS_HEIGHT - 0.4;
            if bar_span > 4.0 {
                if let Some(bg) = rounded_rect(bar_left, bar_y, bar_span, PROGRESS_HEIGHT, 0.9) {
                    fill_path(pixmap, &bg, scale_alpha(PROGRESS_TRACK, appear_alpha));
                }
                let fill_w = bar_span * progress;
                if fill_w >= 1.0 {
                    if let Some(fg) = rounded_rect(bar_left, bar_y, fill_w, PROGRESS_HEIGHT, 0.9) {
                        fill_path(pixmap, &fg, scale_alpha(self.colors.accent, appear_alpha));
                    }
                }
            }
        }
    }
}

impl Default for Island {
    fn default() -> Self {
        Self::new()
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

fn scale_alpha(color: (u8, u8, u8, u8), factor: f32) -> (u8, u8, u8, u8) {
    let a = (color.3 as f32 * factor.clamp(0.0, 1.0)).round() as u8;
    (color.0, color.1, color.2, a)
}

fn centered_clamped(bar_w: f32, pill_w: f32, min_x: f32, max_x: f32) -> f32 {
    let ideal = (bar_w - pill_w) * 0.5;
    ideal.clamp(min_x, (max_x - pill_w).max(min_x))
}

fn fit_text(text: &mut TextRenderer, raw: &str, size: f32, max_w: f32) -> String {
    let total = raw.chars().count();
    let mut lo = 1usize;
    let mut hi = total;
    let mut best = String::new();

    while lo <= hi {
        let mid = (lo + hi) / 2;
        let candidate = music::truncate(raw, mid);
        if text.measure(&candidate, size) <= max_w {
            best = candidate;
            lo = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi = mid - 1;
        }
    }
    best
}

fn make_paint(color: (u8, u8, u8, u8)) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(color.0, color.1, color.2, color.3);
    p.anti_alias = true;
    p
}

fn fill_path(pixmap: &mut Pixmap, path: &Path, color: (u8, u8, u8, u8)) {
    if color.3 == 0 {
        return;
    }
    pixmap.fill_path(path, &make_paint(color), FillRule::Winding, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
fn draw_art_pill(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    buttons_end_local_x: f32,
    prev_art: Option<&AlbumArt>,
    curr_art: Option<&AlbumArt>,
    art_ease: f32,
    appear_alpha: f32,
    border: (u8, u8, u8, u8),
) {
    let Some(path) = rounded_rect(x, y, w, h, r) else {
        return;
    };
    let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) else {
        fill_and_stroke_pill(pixmap, x, y, w, h, r, (8, 8, 10, 245), border);
        return;
    };
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());

    // Solid black base so the control buttons always rest on deep black.
    pixmap.fill_path(
        &path,
        &make_paint((6, 6, 8, 248)),
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    let blit_art = |target: &mut Pixmap, art: &AlbumArt, opacity: f32| {
        if opacity <= 0.01 || art.width == 0 || art.height == 0 {
            return;
        }
        let Some(src) = PixmapRef::from_bytes(&art.rgba, art.width, art.height) else {
            return;
        };
        // 1) Soft aspect-preserving ambient bleed across the right region for smooth color mood.
        let ambient_w = (w * 0.68).max(h);
        let ambient_scale = (ambient_w / art.width as f32).max(h / art.height as f32);
        let ambient_draw_w = art.width as f32 * ambient_scale;
        let ambient_draw_h = art.height as f32 * ambient_scale;
        let ambient_paint = PixmapPaint {
            opacity: (opacity * 0.42).clamp(0.0, 1.0),
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        target.draw_pixmap(
            0,
            0,
            src,
            &ambient_paint,
            Transform::from_row(
                ambient_scale,
                0.0,
                0.0,
                ambient_scale,
                x + w - ambient_draw_w,
                y + (h - ambient_draw_h) * 0.5,
            ),
            Some(&mask),
        );

        // 2) Proportional blurred cover anchored on the right with a feathered left edge
        //    so the artwork stays recognizable with zero vertical seam.
        let scale = (h * 1.22) / art.height as f32;
        let draw_w = art.width as f32 * scale;
        let draw_h = art.height as f32 * scale;
        let tile_w = draw_w.ceil().max(1.0) as u32;
        let tile_h = h.ceil().max(1.0) as u32;
        if let Some(mut tile) = Pixmap::new(tile_w, tile_h) {
            tile.draw_pixmap(
                0,
                0,
                src,
                &PixmapPaint {
                    quality: FilterQuality::Bilinear,
                    ..PixmapPaint::default()
                },
                Transform::from_row(scale, 0.0, 0.0, scale, 0.0, (h - draw_h) * 0.5),
                None,
            );
            if let (Some(tile_rect), Some(feather)) = (
                Rect::from_xywh(0.0, 0.0, tile_w as f32, tile_h as f32),
                LinearGradient::new(
                    Point::from_xy(0.0, 0.0),
                    Point::from_xy(tile_w as f32, 0.0),
                    vec![
                        GradientStop::new(0.0, Color::from_rgba8(255, 255, 255, 0)),
                        GradientStop::new(0.42, Color::from_rgba8(255, 255, 255, 255)),
                        GradientStop::new(1.0, Color::from_rgba8(255, 255, 255, 255)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                ),
            ) {
                let feather_paint = Paint {
                    shader: feather,
                    blend_mode: BlendMode::DestinationIn,
                    anti_alias: true,
                    ..Paint::default()
                };
                tile.fill_rect(tile_rect, &feather_paint, Transform::identity(), None);
            }
            let paint = PixmapPaint {
                opacity: opacity.clamp(0.0, 1.0),
                quality: FilterQuality::Bilinear,
                ..PixmapPaint::default()
            };
            target.draw_pixmap(
                0,
                0,
                tile.as_ref(),
                &paint,
                Transform::from_translate(x + w - draw_w - 1.0, y),
                Some(&mask),
            );
        }
    };

    if let Some(prev) = prev_art {
        if art_ease < 1.0 {
            blit_art(pixmap, prev, (1.0 - art_ease) * appear_alpha);
        }
    }
    if let Some(curr) = curr_art {
        blit_art(pixmap, curr, art_ease * appear_alpha);
    }

    // Horizontal gradient: pure black behind buttons -> smooth fade across title -> gentle veil on right.
    let btn_stop = (buttons_end_local_x / w.max(1.0)).clamp(0.18, 0.44);
    let mid_stop = (btn_stop + 0.24).min(0.72);
    if let (Some(rect), Some(shader)) = (
        Rect::from_xywh(x, y, w, h),
        LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x + w, y),
            vec![
                GradientStop::new(0.0, Color::from_rgba8(6, 6, 8, 255)),
                GradientStop::new(btn_stop, Color::from_rgba8(6, 6, 8, 254)),
                GradientStop::new(mid_stop, Color::from_rgba8(6, 6, 8, 190)),
                GradientStop::new(0.84, Color::from_rgba8(6, 6, 8, 86)),
                GradientStop::new(1.0, Color::from_rgba8(6, 6, 8, 28)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ),
    ) {
        let grad_paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        pixmap.fill_rect(rect, &grad_paint, Transform::identity(), Some(&mask));
    }

    let stroke = Stroke {
        width: 1.0,
        ..Stroke::default()
    };
    pixmap.stroke_path(
        &path,
        &make_paint(border),
        &stroke,
        Transform::identity(),
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn fill_and_stroke_pill(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: (u8, u8, u8, u8),
    border: (u8, u8, u8, u8),
) {
    let Some(path) = rounded_rect(x, y, w, h, r) else {
        return;
    };
    fill_path(pixmap, &path, fill);
    let stroke = Stroke {
        width: 1.0,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &make_paint(border), &stroke, Transform::identity(), None);
}

fn draw_control_bg(pixmap: &mut Pixmap, x: f32, y: f32, hovered: bool) {
    if !hovered {
        return;
    }
    if let Some(circle) = PathBuilder::from_circle(x + BTN_SIZE * 0.5, y + BTN_SIZE * 0.5, BTN_SIZE * 0.48) {
        fill_path(pixmap, &circle, HOVER_BG);
    }
}

fn draw_play_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: (u8, u8, u8, u8)) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 2.2, cy - 3.5);
    pb.line_to(cx + 3.4, cy);
    pb.line_to(cx - 2.2, cy + 3.5);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, color);
    }
}

fn draw_pause_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: (u8, u8, u8, u8)) {
    for dx in [-2.6_f32, 0.8] {
        if let Some(bar) = rounded_rect(cx + dx, cy - 3.4, 1.8, 6.8, 0.5) {
            fill_path(pixmap, &bar, color);
        }
    }
}

fn draw_prev_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: (u8, u8, u8, u8)) {
    if let Some(bar) = rounded_rect(cx - 3.1, cy - 3.0, 1.3, 6.0, 0.35) {
        fill_path(pixmap, &bar, color);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(cx + 2.9, cy - 3.0);
    pb.line_to(cx - 1.3, cy);
    pb.line_to(cx + 2.9, cy + 3.0);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, color);
    }
}

fn draw_next_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: (u8, u8, u8, u8)) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 2.9, cy - 3.0);
    pb.line_to(cx + 1.3, cy);
    pb.line_to(cx - 2.9, cy + 3.0);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, color);
    }
    if let Some(bar) = rounded_rect(cx + 1.8, cy - 3.0, 1.3, 6.0, 0.35) {
        fill_path(pixmap, &bar, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(title: &str, artist: &str, playing: bool) -> Track {
        Track {
            title: title.to_string(),
            artist: artist.to_string(),
            playing,
            position: 75,
            length: 243,
        }
    }

    #[test]
    fn formats_track_label_and_time() {
        let mut island = Island::new();
        assert_eq!(island.mode, IslandMode::Music);

        island.set_track(Some(sample_track("Midnight City", "M83", true)));
        assert_eq!(island.label_buf, "Midnight City — M83");
        assert_eq!(island.time_buf, "1:15 / 4:03");

        island.set_track(None);
        assert!(island.label_buf.is_empty());
        assert!(island.time_buf.is_empty());
    }

    #[test]
    fn triggers_and_completes_appear_track_change_and_disappear_animations() {
        let mut island = Island::new();
        assert!(!island.is_animating());

        // Idle -> Playing triggers Appear.
        island.set_track(Some(sample_track("Midnight City", "M83", true)));
        assert_eq!(island.transition_kind, TransitionKind::Appear);
        assert!(island.is_animating());

        for _ in 0..10 {
            island.advance(0.05);
        }
        assert_eq!(island.transition_kind, TransitionKind::None);
        assert!(!island.is_animating());

        // Playing track A -> track B triggers TrackChange and keeps prev_label_buf.
        island.set_track(Some(sample_track("Resonance", "HOME", true)));
        assert_eq!(island.transition_kind, TransitionKind::TrackChange);
        assert_eq!(island.prev_label_buf, "Midnight City — M83");
        assert!(island.is_animating());

        for _ in 0..10 {
            island.advance(0.05);
        }
        assert_eq!(island.transition_kind, TransitionKind::None);
        assert!(island.prev_label_buf.is_empty());

        // Playing -> Idle triggers Disappear.
        island.set_track(None);
        assert_eq!(island.transition_kind, TransitionKind::Disappear);
        assert!(island.is_animating());
    }

    #[test]
    fn clamps_long_track_width_to_compact_maximum() {
        let mut island = Island::new();
        island.set_track(Some(sample_track(
            "An Extremely Long Synthwave Song Title That Would Normally Stretch Across The Entire Bar",
            "Very Long Artist Name",
            true,
        )));
        island.snap_animations();

        let mut text = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(1280, 34).expect("valid pixmap");
        island.draw(&mut pixmap, &mut text, 1280.0, 34.0, 260.0, 1100.0);

        assert!(island.target_width <= MAX_ACTIVE_WIDTH);
    }

    #[test]
    fn idle_island_draws_centered_without_hitboxes() {
        let mut island = Island::new();
        let mut text = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(1000, 34).expect("valid pixmap");

        island.draw(&mut pixmap, &mut text, 1000.0, 34.0, 220.0, 920.0);
        assert!(island.hit_test(500.0, 17.0).is_none());

        let has_center = (450..550)
            .any(|x| (5..29).any(|y| pixmap.pixel(x, y).is_some_and(|p| p.alpha() > 0)));
        assert!(has_center, "expected idle island pixels in the center");
    }

    #[test]
    fn active_island_exposes_control_hitboxes_and_hover() {
        let mut island = Island::new();
        island.set_track(Some(sample_track("Midnight City", "M83", true)));
        island.snap_animations();
        let mut text = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(1200, 34).expect("valid pixmap");

        island.draw(&mut pixmap, &mut text, 1200.0, 34.0, 240.0, 1100.0);

        let prev = island.prev_rect.expect("prev hitbox");
        let play = island.play_rect.expect("play hitbox");
        let next = island.next_rect.expect("next hitbox");

        assert_eq!(island.hit_test(prev.x + 5.0, prev.y + 5.0), Some(IslandAction::Previous));
        assert_eq!(island.hit_test(play.x + 5.0, play.y + 5.0), Some(IslandAction::PlayPause));
        assert_eq!(island.hit_test(next.x + 5.0, next.y + 5.0), Some(IslandAction::Next));

        assert!(island.set_hover(Some((play.x + 5.0, play.y + 5.0))));
        assert!(!island.set_hover(Some((play.x + 5.0, play.y + 5.0))));
        assert!(island.set_hover(None));
    }

    #[test]
    fn skips_drawing_when_corridor_is_too_narrow() {
        let mut island = Island::new();
        island.set_track(Some(sample_track("Resonance", "HOME", false)));
        let mut text = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(300, 34).expect("valid pixmap");

        island.draw(&mut pixmap, &mut text, 300.0, 34.0, 140.0, 180.0);
        assert!(island.prev_rect.is_none());
        assert!(pixmap.pixels().iter().all(|p| p.alpha() == 0));
    }

    #[test]
    fn draws_blurred_album_art_with_black_button_gradient() {
        let mut raw = vec![0u8; 32 * 32 * 4];
        for px in raw.chunks_exact_mut(4) {
            px[0] = 240; // bright magenta-orange cover
            px[1] = 80;
            px[2] = 190;
            px[3] = 255;
        }
        let art = AlbumArt::from_rgba_blurred(&raw, 32, 32).expect("blurred art");

        let mut island = Island::new();
        island.set_track(Some(sample_track("Midnight City", "M83", true)));
        island.set_art(Some(art));
        island.snap_animations();

        let mut text = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(1200, 34).expect("valid pixmap");
        island.draw(&mut pixmap, &mut text, 1200.0, 34.0, 220.0, 1020.0);

        assert!(island.target_width >= MIN_ART_WIDTH);
        assert!(island.target_width <= MAX_ART_WIDTH);

        let pill_left = ((1200.0 - island.target_width) * 0.5) as u32;
        let pill_right = ((1200.0 + island.target_width) * 0.5) as u32;

        // Near the left edge (under control buttons), the gradient keeps the background black.
        let left_bg = pixmap.pixel(pill_left + 4, 17).expect("left pixel");
        assert!(left_bg.red() < 25 && left_bg.green() < 25 && left_bg.blue() < 25);

        // Near the right edge, the blurred magenta album art shows through vibrantly.
        let right_bg = pixmap.pixel(pill_right - 10, 17).expect("right pixel");
        assert!(right_bg.red() > 120 && right_bg.blue() > 90);
    }
}
