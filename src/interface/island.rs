//! Center multitasking island with smooth compact-to-rectangle morphing and track-change animations.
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
use crate::data::album_art::{AlbumArt, ArtLoader};
use crate::data::config::{AnimationsConfig, Colors, ExpandMode, IslandConfig};
use crate::data::music::{self, Track};

// ---- Compact & expanded island measurements (in pixels) ----
const ISLAND_HEIGHT: f32 = 24.0;
pub const EXPANDED_HEIGHT: f32 = 82.0;
const EXPANDED_WIDTH: f32 = 356.0;
const EXPANDED_RADIUS: f32 = 14.0;
const EXPANDED_PAD_X: f32 = 14.0;
const EXPANDED_PAD_Y: f32 = 11.0;
const EXPANDED_BTN_SIZE: f32 = 22.0;
const EXPANDED_BTN_GAP: f32 = 4.0;
const EXPANDED_PROGRESS_HEIGHT: f32 = 2.8;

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
const WIDTH_LERP_SPEED: f32 = 15.0;
const PROGRESS_LERP_SPEED: f32 = 11.0;
const HOVER_LERP_SPEED: f32 = 20.0;
const EXPAND_SPRING_OMEGA: f32 = 14.5;
const TRANSITION_DURATION: f32 = 0.28;
const ART_FADE_DURATION: f32 = 0.36;
const SLIDE_OFFSET_PX: f32 = 5.0;

// ---- Typography ----
const LABEL_FONT_SIZE: f32 = 11.5;
const TIME_FONT_SIZE: f32 = 9.8;
const EXPANDED_TITLE_SIZE: f32 = 13.0;
const EXPANDED_ARTIST_SIZE: f32 = 10.6;
const EXPANDED_TIME_SIZE: f32 = 9.6;

// ---- Colors (RGBA) ----
const BORDER_IDLE: (u8, u8, u8, u8) = (255, 255, 255, 32);
const BORDER_SHEEN: (u8, u8, u8, u8) = (255, 255, 255, 26);
const HOVER_BG: (u8, u8, u8, u8) = (255, 255, 255, 34);
const PROGRESS_TRACK: (u8, u8, u8, u8) = (255, 255, 255, 28);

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

/// State, spring/easing curves, and layout hitboxes for the center multitasking island.
pub struct Island {
    mode: IslandMode,
    track: Option<Track>,
    label_buf: String,
    prev_label_buf: String,
    time_buf: String,
    fit_buf: String,
    pill_rect: Option<HitRect>,
    last_radius: f32,
    prev_rect: Option<HitRect>,
    play_rect: Option<HitRect>,
    next_rect: Option<HitRect>,
    hovered: Option<IslandAction>,
    island_hovered: bool,
    pinned_expanded: bool,
    forced_expanded: Option<bool>,
    // Smooth animation state.
    current_width: Option<f32>,
    target_width: f32,
    expand_t: f32,
    expand_vel: f32,
    hover_alpha: [f32; 3],
    display_progress: f32,
    target_progress: f32,
    transition_kind: TransitionKind,
    transition_t: f32,
    art_loader: ArtLoader,
    art: Option<AlbumArt>,
    prev_art: Option<AlbumArt>,
    art_canvas: Option<Pixmap>,
    art_mask: Option<Mask>,
    art_tile: Option<Pixmap>,
    art_fade: f32,
    visibility: f32,
    vis_canvas: Option<Pixmap>,
    colors: Colors,
    island_cfg: IslandConfig,
    anim_cfg: AnimationsConfig,
}

impl Island {
    pub fn new() -> Self {
        Self {
            mode: IslandMode::Music,
            track: None,
            label_buf: String::with_capacity(64),
            prev_label_buf: String::with_capacity(64),
            time_buf: String::with_capacity(16),
            fit_buf: String::new(),
            pill_rect: None,
            last_radius: ISLAND_HEIGHT * 0.5,
            prev_rect: None,
            play_rect: None,
            next_rect: None,
            hovered: None,
            island_hovered: false,
            pinned_expanded: false,
            forced_expanded: None,
            current_width: None,
            target_width: IDLE_WIDTH,
            expand_t: 0.0,
            expand_vel: 0.0,
            hover_alpha: [0.0; 3],
            display_progress: 0.0,
            target_progress: 0.0,
            transition_kind: TransitionKind::None,
            transition_t: 1.0,
            art_loader: ArtLoader::new(),
            art: None,
            prev_art: None,
            art_canvas: None,
            art_mask: None,
            art_tile: None,
            art_fade: 1.0,
            visibility: 1.0,
            vis_canvas: None,
            colors: Colors::default(),
            island_cfg: IslandConfig::default(),
            anim_cfg: AnimationsConfig::default(),
        }
    }

    /// Updates the theme palette used when drawing the island.
    pub fn set_colors(&mut self, colors: Colors) {
        self.colors = colors;
    }

    /// Applies island & animation configuration options (supports live hot-reload).
    pub fn set_config(&mut self, island_cfg: IslandConfig, anim_cfg: AnimationsConfig) {
        let art_disabled = self.island_cfg.album_art && !island_cfg.album_art;
        self.island_cfg = island_cfg;
        self.anim_cfg = anim_cfg;
        if art_disabled {
            self.set_art(None);
        }
        if island_cfg.expand == ExpandMode::Never {
            self.pinned_expanded = false;
        }
        if !anim_cfg.enabled {
            self.snap_state_now();
        }
    }

    /// Programmatically forces expanded/collapsed state (used by previews and tests).
    #[cfg(test)]
    pub fn set_expanded(&mut self, expanded: bool) {
        self.forced_expanded = Some(expanded);
    }

    /// Computes whether the island should currently expand into its rectangular card.
    fn target_expanded(&self) -> bool {
        if self.track.is_none() {
            return false;
        }
        if let Some(forced) = self.forced_expanded {
            return forced;
        }
        match self.island_cfg.expand {
            ExpandMode::Hover => self.island_hovered || self.pinned_expanded,
            ExpandMode::Click => self.pinned_expanded,
            ExpandMode::Always => true,
            ExpandMode::Never => false,
        }
    }

    /// Returns `true` while the island is expanded or animating into/out of the card view.
    pub fn is_expanded(&self) -> bool {
        self.visibility > 0.01 && (self.expand_t > 0.008 || self.target_expanded())
    }

    /// Sets the island visibility (`0.0` = hidden while search expands, `1.0` = fully visible).
    /// Returning from `0.0` to `1.0` applies a smooth fade + subtle zoom-in effect.
    pub fn set_visibility(&mut self, visibility: f32) {
        let v = visibility.clamp(0.0, 1.0);
        self.visibility = v;
        if v <= 0.05 {
            self.island_hovered = false;
            self.hovered = None;
        }
    }

    /// Returns the Wayland surface height needed to fit the floating bar and any expanded card.
    pub fn required_surface_height(&self, base_bar_h: u32) -> u32 {
        if self.is_expanded() {
            let top_inset = ((base_bar_h as f32 - ISLAND_HEIGHT) * 0.5).max(0.0);
            (top_inset + EXPANDED_HEIGHT + 8.0).ceil() as u32
        } else {
            base_bar_h
        }
    }

    /// Returns the last rendered bounds `(x, y, w, h, radius)` when expanded past the bar edge.
    pub fn expanded_rect(&self) -> Option<(f32, f32, f32, f32, f32)> {
        if self.visibility <= 0.01 || self.expand_t <= 0.01 {
            return None;
        }
        let r = self.pill_rect?;
        Some((r.x, r.y, r.w, r.h, self.last_radius))
    }

    fn release_art_buffers(&mut self) {
        if self.art.is_none() && self.prev_art.is_none() {
            self.art_canvas = None;
            self.art_mask = None;
            self.art_tile = None;
        }
    }

    /// Directly assigns pre-blurred album artwork with a smooth cross-fade.
    pub fn set_art(&mut self, next: Option<AlbumArt>) {
        let next = if self.island_cfg.album_art { next } else { None };
        self.prev_art = self.art.take();
        self.art = next;
        self.art_fade = if (self.art.is_some() || self.prev_art.is_some()) && self.anim_cfg.enabled
        {
            0.0
        } else {
            self.prev_art = None;
            1.0
        };
        self.release_art_buffers();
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
                let (track, art_url) = music::current_track_and_art(self.island_cfg.album_art);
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

        if !has_track {
            self.pinned_expanded = false;
        }

        if self.anim_cfg.enabled {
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
        } else {
            self.transition_kind = TransitionKind::None;
            self.transition_t = 1.0;
            self.prev_label_buf.clear();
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

        if (!had_track && has_track) || !self.anim_cfg.enabled {
            self.display_progress = self.target_progress;
        }

        self.track = track;
    }

    fn snap_state_now(&mut self) {
        self.transition_t = 1.0;
        self.transition_kind = TransitionKind::None;
        self.prev_label_buf.clear();
        self.art_fade = 1.0;
        self.prev_art = None;
        self.release_art_buffers();
        self.current_width = None;
        self.expand_t = if self.target_expanded() { 1.0 } else { 0.0 };
        self.expand_vel = 0.0;
        self.display_progress = self.target_progress;
        self.hover_alpha = [
            if self.hovered == Some(IslandAction::Previous) { 1.0 } else { 0.0 },
            if self.hovered == Some(IslandAction::PlayPause) { 1.0 } else { 0.0 },
            if self.hovered == Some(IslandAction::Next) { 1.0 } else { 0.0 },
        ];
    }

    /// Immediately finishes any running animation (useful for initial frames or tests).
    #[cfg(test)]
    pub fn snap_animations(&mut self) {
        self.snap_state_now();
    }

    /// Advances smooth width morphing, rectangular expansion spring, hover fades,
    /// content fade/slide, artwork cross-fade, and progress easing.
    pub fn advance(&mut self, dt_secs: f32) {
        if !self.anim_cfg.enabled {
            self.snap_state_now();
            return;
        }
        let speed = self.anim_cfg.speed.clamp(0.25, 3.0);
        let dt = (dt_secs.clamp(0.0, 0.1)) * speed;

        if self.transition_t < 1.0 {
            self.transition_t = (self.transition_t + dt / TRANSITION_DURATION).min(1.0);
            if self.transition_t >= 1.0 {
                self.transition_kind = TransitionKind::None;
                self.prev_label_buf.clear();
            }
        }

        if self.art_fade < 1.0 {
            self.art_fade = (self.art_fade + dt / ART_FADE_DURATION).min(1.0);
            if self.art_fade >= 1.0 {
                self.prev_art = None;
                self.release_art_buffers();
            }
        }

        // Critically-damped spring for smooth, organic compact <-> rectangle expansion.
        let target_exp = if self.target_expanded() { 1.0 } else { 0.0 };
        let disp = self.expand_t - target_exp;
        if disp.abs() < 0.0015 && self.expand_vel.abs() < 0.005 {
            self.expand_t = target_exp;
            self.expand_vel = 0.0;
        } else {
            let omega = EXPAND_SPRING_OMEGA;
            let exp_term = (-omega * dt).exp();
            let temp = (self.expand_vel + omega * disp) * dt;
            self.expand_vel = (self.expand_vel - omega * temp) * exp_term;
            self.expand_t = (target_exp + (disp + temp) * exp_term).clamp(0.0, 1.0);
        }

        if let Some(cw) = self.current_width {
            let diff = self.target_width - cw;
            if diff.abs() < 0.25 {
                self.current_width = Some(self.target_width);
            } else {
                let factor = 1.0 - (-WIDTH_LERP_SPEED * dt).exp();
                self.current_width = Some(cw + diff * factor);
            }
        }

        let pdiff = self.target_progress - self.display_progress;
        if pdiff.abs() < 0.0015 {
            self.display_progress = self.target_progress;
        } else {
            let factor = 1.0 - (-PROGRESS_LERP_SPEED * dt).exp();
            self.display_progress += pdiff * factor;
        }

        let hover_targets = [
            if self.hovered == Some(IslandAction::Previous) { 1.0 } else { 0.0 },
            if self.hovered == Some(IslandAction::PlayPause) { 1.0 } else { 0.0 },
            if self.hovered == Some(IslandAction::Next) { 1.0 } else { 0.0 },
        ];
        let h_factor = 1.0 - (-HOVER_LERP_SPEED * dt).exp();
        for i in 0..3 {
            let d = hover_targets[i] - self.hover_alpha[i];
            if d.abs() < 0.01 {
                self.hover_alpha[i] = hover_targets[i];
            } else {
                self.hover_alpha[i] += d * h_factor;
            }
        }
    }

    /// Returns `true` while any island transition is active (requests 60 fps redraws).
    pub fn is_animating(&self) -> bool {
        if !self.anim_cfg.enabled {
            return false;
        }
        let width_moving = self
            .current_width
            .is_some_and(|cw| (self.target_width - cw).abs() >= 0.25);
        let progress_moving = (self.target_progress - self.display_progress).abs() >= 0.0015;
        let target_exp = if self.target_expanded() { 1.0 } else { 0.0 };
        let expand_moving =
            (self.expand_t - target_exp).abs() >= 0.0015 || self.expand_vel.abs() >= 0.005;
        let hover_targets = [
            if self.hovered == Some(IslandAction::Previous) { 1.0 } else { 0.0 },
            if self.hovered == Some(IslandAction::PlayPause) { 1.0 } else { 0.0 },
            if self.hovered == Some(IslandAction::Next) { 1.0 } else { 0.0 },
        ];
        let hover_moving = (0..3).any(|i| (hover_targets[i] - self.hover_alpha[i]).abs() >= 0.01);
        self.transition_t < 1.0
            || self.art_fade < 1.0
            || width_moving
            || progress_moving
            || expand_moving
            || hover_moving
    }

    /// Updates pointer hover state (both control buttons and card body).
    /// Returns `true` if a redraw or surface resize check is needed.
    pub fn set_hover(&mut self, pos: Option<(f32, f32)>) -> bool {
        if self.visibility < 0.5 {
            let changed = self.hovered.is_some() || self.island_hovered;
            self.hovered = None;
            self.island_hovered = false;
            return changed;
        }
        let next_action = pos.and_then(|(x, y)| self.hit_test(x, y));
        let next_inside = pos
            .and_then(|(x, y)| self.pill_rect.map(|r| r.contains(x, y)))
            .unwrap_or(false);
        let changed = next_action != self.hovered || next_inside != self.island_hovered;
        self.hovered = next_action;
        self.island_hovered = next_inside;
        changed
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

    /// Handles a left click at `(x, y)`. Returns `true` if an action or expand toggle ran.
    pub fn click(&mut self, x: f32, y: f32) -> bool {
        if let Some(action) = self.hit_test(x, y) {
            match action {
                IslandAction::Previous => music::previous(),
                IslandAction::PlayPause => music::play_pause(),
                IslandAction::Next => music::next(),
            }
            self.refresh();
            return true;
        }
        if self.track.is_some()
            && self.pill_rect.is_some_and(|r| r.contains(x, y))
            && matches!(self.island_cfg.expand, ExpandMode::Click | ExpandMode::Hover)
        {
            self.pinned_expanded = !self.pinned_expanded;
            return true;
        }
        false
    }

    /// Draws the island centered inside the bar, clamped to `[min_x, max_x]` in compact mode.
    /// When expanding into the rectangular card, drops cleanly below `bar_h`.
    pub fn draw(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        bar_w: f32,
        bar_h: f32,
        min_x: f32,
        max_x: f32,
    ) {
        self.draw_at(pixmap, text, bar_w, 0.0, bar_h, min_x, max_x, false);
    }

    /// Draws the island anchored inside a bar at vertical offset `bar_y`.
    /// When `bottom_anchor` is `true`, the expanded card grows upward.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_at(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        bar_w: f32,
        bar_y: f32,
        bar_h: f32,
        min_x: f32,
        max_x: f32,
        bottom_anchor: bool,
    ) {
        self.prev_rect = None;
        self.play_rect = None;
        self.next_rect = None;
        self.pill_rect = None;

        let vis = self.visibility.clamp(0.0, 1.0);
        if vis <= 0.01 {
            return;
        }

        let available = (max_x - min_x).max(0.0);
        if available < MIN_DRAW_WIDTH {
            return;
        }

        if vis >= 0.999 {
            match self.mode {
                IslandMode::Music => {
                    self.draw_music(pixmap, text, bar_w, bar_y, bar_h, min_x, max_x, bottom_anchor);
                }
            }
            return;
        }

        // Smooth fade + subtle zoom-in when hiding/returning alongside the expanding search pill.
        let (pw, ph) = (pixmap.width(), pixmap.height());
        if self
            .vis_canvas
            .as_ref()
            .is_none_or(|p| p.width() != pw || p.height() != ph)
        {
            self.vis_canvas = Pixmap::new(pw, ph);
        }
        let Some(mut tmp) = self.vis_canvas.take() else {
            return;
        };
        tmp.data_mut().fill(0);
        match self.mode {
            IslandMode::Music => {
                self.draw_music(&mut tmp, text, bar_w, bar_y, bar_h, min_x, max_x, bottom_anchor);
            }
        }
        let alpha = ease_out_cubic(vis);
        let zoom = lerp(0.86, 1.0, ease_out_back_soft(vis));
        let (cx, cy) = self.pill_rect.map_or(
            (bar_w * 0.5, bar_y + bar_h * 0.5),
            |r| (r.x + r.w * 0.5, r.y + r.h * 0.5),
        );
        let ts = Transform::from_translate(-cx, -cy)
            .post_scale(zoom, zoom)
            .post_translate(cx, cy);
        pixmap.draw_pixmap(
            0,
            0,
            tmp.as_ref(),
            &PixmapPaint {
                opacity: alpha,
                quality: FilterQuality::Bilinear,
                ..PixmapPaint::default()
            },
            ts,
            None,
        );
        self.vis_canvas = Some(tmp);

        if vis < 0.5 {
            self.prev_rect = None;
            self.play_rect = None;
            self.next_rect = None;
            self.pill_rect = None;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_music(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        bar_w: f32,
        bar_y: f32,
        bar_h: f32,
        min_x: f32,
        max_x: f32,
        bottom_anchor: bool,
    ) {
        let available = max_x - min_x;
        let base_y = bar_y + (bar_h - ISLAND_HEIGHT) * 0.5;
        let y = base_y;
        let compact_radius = ISLAND_HEIGHT * 0.5;
        let ease = ease_out_quint(self.transition_t);

        let Some(ref t_ref) = self.track else {
            self.target_width = IDLE_WIDTH.min(available);
            let pill_w = self.current_width.get_or_insert(self.target_width).min(available);
            let pill_x = centered_clamped(bar_w, pill_w, min_x, max_x);
            self.pill_rect = Some(HitRect {
                x: pill_x,
                y,
                w: pill_w,
                h: ISLAND_HEIGHT,
            });
            self.last_radius = compact_radius;

            fill_and_stroke_pill(
                pixmap,
                pill_x,
                y,
                pill_w,
                ISLAND_HEIGHT,
                compact_radius,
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
            let base = bar_y + text.centered_baseline(bar_h, TIME_FONT_SIZE) + dy;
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

        let track_playing = t_ref.playing;
        let track_length = t_ref.length;

        // Measure compact width.
        let controls_w = BTN_SIZE * 3.0 + BTN_GAP * 2.0;
        let label_w = text.measure(&self.label_buf, LABEL_FONT_SIZE);
        let has_time = self.island_cfg.show_time && !self.time_buf.is_empty();
        let time_w = if has_time {
            text.measure(&self.time_buf, TIME_FONT_SIZE)
        } else {
            0.0
        };
        let has_art = self.island_cfg.album_art
            && (self.art.is_some() || (self.prev_art.is_some() && self.art_fade < 1.0));
        let desired_compact_w = ISLAND_PAD_X * 2.0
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
        let compact_target_w = desired_compact_w.clamp(min_w.min(available), max_w.min(available));
        let expanded_max_w = (bar_w - 32.0).max(available).max(compact_target_w);
        let expanded_target_w = EXPANDED_WIDTH
            .max(compact_target_w)
            .min(expanded_max_w);

        let exp = self.expand_t.clamp(0.0, 1.0);
        self.target_width = lerp(compact_target_w, expanded_target_w, exp);

        let max_allowed_w = lerp(available, expanded_max_w, exp);
        let pill_w = self.current_width.get_or_insert(self.target_width).min(max_allowed_w);
        let surface_max_h = if bottom_anchor {
            (base_y + ISLAND_HEIGHT - 1.0).max(ISLAND_HEIGHT)
        } else {
            (pixmap.height() as f32 - base_y - 1.0).max(ISLAND_HEIGHT)
        };
        let pill_h = lerp(ISLAND_HEIGHT, EXPANDED_HEIGHT.min(surface_max_h), exp);
        let y = if bottom_anchor {
            base_y + ISLAND_HEIGHT - pill_h
        } else {
            base_y
        };
        let radius = lerp(compact_radius, EXPANDED_RADIUS, exp).min(pill_h * 0.5);

        let compact_x = centered_clamped(bar_w, pill_w, min_x, max_x);
        let expanded_x = ((bar_w - pill_w) * 0.5).clamp(12.0, (bar_w - pill_w - 12.0).max(12.0));
        let pill_x = lerp(compact_x, expanded_x, exp);

        self.pill_rect = Some(HitRect {
            x: pill_x,
            y,
            w: pill_w,
            h: pill_h,
        });
        self.last_radius = radius;

        let border = if track_playing {
            self.colors.accent_border()
        } else {
            BORDER_IDLE
        };
        let appear_alpha = if self.transition_kind == TransitionKind::Appear {
            ease
        } else {
            1.0
        };

        // Soft drop shadow beneath the expanded rectangle card.
        if exp > 0.04 {
            let shadow_alpha = (exp * appear_alpha * 92.0).round().clamp(0.0, 255.0) as u8;
            if let Some(shadow_path) = rounded_rect(
                pill_x + 1.5,
                y + 3.0 * exp,
                pill_w - 3.0,
                pill_h,
                radius,
            ) {
                fill_path(pixmap, &shadow_path, (0, 0, 0, shadow_alpha));
            }
        }

        // Background: blurred album art with smooth gradient to pure black behind buttons.
        if has_art {
            let compact_btn_end = ISLAND_PAD_X + controls_w + 4.0;
            let expanded_btn_end = (pill_w * 0.50).max(EXPANDED_PAD_X + EXPANDED_BTN_SIZE * 3.0 + 38.0);
            let buttons_end_x = lerp(compact_btn_end, expanded_btn_end, exp);
            let art_ease = ease_in_out_cubic(self.art_fade);
            draw_art_pill(
                pixmap,
                pill_x,
                y,
                pill_w,
                pill_h,
                radius,
                buttons_end_x,
                exp,
                self.prev_art.as_ref(),
                self.art.as_ref(),
                art_ease,
                appear_alpha,
                border,
                &mut self.art_canvas,
                &mut self.art_mask,
                &mut self.art_tile,
            );
        } else {
            let bg = if exp > 0.01 {
                lerp_rgba(self.colors.pill, (12, 12, 16, 244), exp)
            } else {
                self.colors.pill
            };
            fill_and_stroke_pill(pixmap, pill_x, y, pill_w, pill_h, radius, bg, border);
        }

        // Cross-fade between compact single-line layout and expanded rectangular card layout.
        let compact_alpha = (1.0 - (exp / 0.36)).clamp(0.0, 1.0) * appear_alpha;
        let expanded_alpha = ((exp - 0.30) / 0.70).clamp(0.0, 1.0) * appear_alpha;

        if compact_alpha > 0.01 {
            self.draw_compact_contents(
                pixmap,
                text,
                track_playing,
                track_length,
                pill_x,
                y,
                pill_w,
                bar_h,
                compact_radius,
                has_art,
                has_time,
                time_w,
                compact_alpha,
                ease,
                exp < 0.5,
            );
        }

        if expanded_alpha > 0.01 && pill_h >= 46.0 {
            self.draw_expanded_contents(
                pixmap,
                text,
                track_playing,
                track_length,
                pill_x,
                y,
                pill_w,
                pill_h,
                has_art,
                has_time,
                expanded_alpha,
                ease,
                exp >= 0.5,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_compact_contents(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        track_playing: bool,
        track_length: u64,
        pill_x: f32,
        y: f32,
        pill_w: f32,
        bar_h: f32,
        radius: f32,
        has_art: bool,
        has_time: bool,
        time_w: f32,
        alpha: f32,
        ease: f32,
        register_hits: bool,
    ) {
        let btn_y = y + (ISLAND_HEIGHT - BTN_SIZE) * 0.5;
        let prev_x = pill_x + ISLAND_PAD_X - 1.5;
        let play_x = prev_x + BTN_SIZE + BTN_GAP;
        let next_x = play_x + BTN_SIZE + BTN_GAP;

        if register_hits {
            self.prev_rect = Some(HitRect { x: prev_x, y: btn_y, w: BTN_SIZE, h: BTN_SIZE });
            self.play_rect = Some(HitRect { x: play_x, y: btn_y, w: BTN_SIZE, h: BTN_SIZE });
            self.next_rect = Some(HitRect { x: next_x, y: btn_y, w: BTN_SIZE, h: BTN_SIZE });
        }

        draw_control_bg(pixmap, prev_x, btn_y, BTN_SIZE, self.hover_alpha[0] * alpha);
        draw_control_bg(pixmap, play_x, btn_y, BTN_SIZE, self.hover_alpha[1] * alpha);
        draw_control_bg(pixmap, next_x, btn_y, BTN_SIZE, self.hover_alpha[2] * alpha);

        let cy = y + ISLAND_HEIGHT * 0.5;
        let icon_light = scale_alpha(self.colors.text, alpha);
        let play_color = scale_alpha(
            if track_playing { self.colors.accent } else { self.colors.text },
            alpha,
        );
        draw_prev_icon(pixmap, prev_x + BTN_SIZE * 0.5, cy, 1.0, icon_light);
        if track_playing {
            draw_pause_icon(pixmap, play_x + BTN_SIZE * 0.5, cy, 1.0, play_color);
        } else {
            draw_play_icon(pixmap, play_x + BTN_SIZE * 0.5, cy, 1.0, play_color);
        }
        draw_next_icon(pixmap, next_x + BTN_SIZE * 0.5, cy, 1.0, icon_light);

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

        let show_progress = self.island_cfg.show_progress && track_length > 0;
        let content_h = if show_progress { bar_h - 1.8 } else { bar_h };
        let bar_top = y - (bar_h - ISLAND_HEIGHT) * 0.5;
        let base_y = bar_top + text.centered_baseline(content_h, LABEL_FONT_SIZE);
        let clip_l = text_left.floor() as i32;
        let clip_r = (text_left + max_label_w).ceil() as i32;

        if max_label_w > 12.0 {
            if self.transition_kind == TransitionKind::TrackChange
                && !self.prev_label_buf.is_empty()
                && self.transition_t < 1.0
            {
                let out_color = scale_alpha(self.colors.text, (1.0 - ease) * alpha);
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
                    fit_text_into(
                        text,
                        &self.prev_label_buf,
                        LABEL_FONT_SIZE,
                        max_label_w,
                        &mut self.fit_buf,
                    );
                    text.draw_baseline_clipped(
                        pixmap,
                        &self.fit_buf,
                        text_left,
                        out_y,
                        LABEL_FONT_SIZE,
                        out_color,
                        clip_l,
                        clip_r,
                    );
                }
            }

            let in_alpha = match self.transition_kind {
                TransitionKind::Appear | TransitionKind::TrackChange => ease * alpha,
                _ => alpha,
            };
            let in_y = match self.transition_kind {
                TransitionKind::Appear | TransitionKind::TrackChange => {
                    base_y + SLIDE_OFFSET_PX * (1.0 - ease)
                }
                _ => base_y,
            };
            let in_color = scale_alpha(self.colors.text, in_alpha);
            let cur_w = text.measure(&self.label_buf, LABEL_FONT_SIZE);
            if cur_w <= max_label_w {
                text.draw_baseline_clipped(
                    pixmap,
                    &self.label_buf,
                    text_left,
                    in_y,
                    LABEL_FONT_SIZE,
                    in_color,
                    clip_l,
                    clip_r,
                );
            } else {
                fit_text_into(
                    text,
                    &self.label_buf,
                    LABEL_FONT_SIZE,
                    max_label_w,
                    &mut self.fit_buf,
                );
                text.draw_baseline_clipped(
                    pixmap,
                    &self.fit_buf,
                    text_left,
                    in_y,
                    LABEL_FONT_SIZE,
                    in_color,
                    clip_l,
                    clip_r,
                );
            }
        }

        if show_time {
            let time_x = text_right - time_w;
            let time_y = bar_top + text.centered_baseline(content_h, TIME_FONT_SIZE);
            let t_clip_l = time_x.floor() as i32 - 1;
            let t_clip_r = text_right.ceil() as i32 + 1;
            if has_art {
                text.draw_baseline_clipped(
                    pixmap,
                    &self.time_buf,
                    time_x + 0.6,
                    time_y + 0.8,
                    TIME_FONT_SIZE,
                    scale_alpha((0, 0, 0, 210), alpha),
                    t_clip_l,
                    t_clip_r + 1,
                );
            }
            let time_color = if has_art {
                scale_alpha((236, 236, 242, 235), alpha)
            } else {
                scale_alpha(self.colors.muted, alpha)
            };
            text.draw_baseline_clipped(
                pixmap,
                &self.time_buf,
                time_x,
                time_y,
                TIME_FONT_SIZE,
                time_color,
                t_clip_l,
                t_clip_r,
            );
        }

        if show_progress {
            let progress = self.display_progress.clamp(0.0, 1.0);
            let bar_left = pill_x + radius;
            let bar_span = (pill_w - radius * 2.0).max(0.0);
            let bar_y = y + ISLAND_HEIGHT - PROGRESS_HEIGHT - 0.4;
            if bar_span > 4.0 {
                if let Some(bg) = rounded_rect(bar_left, bar_y, bar_span, PROGRESS_HEIGHT, 0.9) {
                    fill_path(pixmap, &bg, scale_alpha(PROGRESS_TRACK, alpha));
                }
                let fill_w = bar_span * progress;
                if fill_w >= 1.0 {
                    if let Some(fg) = rounded_rect(bar_left, bar_y, fill_w, PROGRESS_HEIGHT, 0.9) {
                        fill_path(pixmap, &fg, scale_alpha(self.colors.accent, alpha));
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_expanded_contents(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        track_playing: bool,
        track_length: u64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        has_art: bool,
        has_time: bool,
        alpha: f32,
        ease: f32,
        register_hits: bool,
    ) {
        // Staggered vertical slide-in for polished card reveal.
        let title_alpha = (alpha * 1.15).clamp(0.0, 1.0);
        let artist_alpha = ((alpha - 0.12) / 0.88).clamp(0.0, 1.0);
        let controls_alpha = ((alpha - 0.22) / 0.78).clamp(0.0, 1.0);

        let slide_title = (1.0 - ease_out_quint(title_alpha)) * 5.0;
        let slide_artist = (1.0 - ease_out_quint(artist_alpha)) * 6.0;
        let slide_controls = (1.0 - ease_out_quint(controls_alpha)) * 7.0;

        let track_slide = match self.transition_kind {
            TransitionKind::TrackChange | TransitionKind::Appear => (1.0 - ease) * 4.5,
            _ => 0.0,
        };
        let track_fade = match self.transition_kind {
            TransitionKind::TrackChange | TransitionKind::Appear => ease,
            _ => 1.0,
        };

        let left_x = x + EXPANDED_PAD_X;
        // Reserve clean showcase space on the right so the blurred album art shines clearly.
        let art_showcase_w = if has_art { (h * 1.02).min(w * 0.34) } else { 0.0 };
        let max_text_w = (w - EXPANDED_PAD_X * 2.0 - art_showcase_w).max(60.0);
        let clip_l = left_x.floor() as i32;
        let clip_r = (left_x + max_text_w).ceil() as i32;

        if let Some(track) = self.track.as_ref() {
            // Row 1: Track title (crisp primary text over pure black left gradient).
            let title_base_y = y + EXPANDED_PAD_Y + 12.5 + slide_title + track_slide;
            let draw_title = if text.measure(&track.title, EXPANDED_TITLE_SIZE) <= max_text_w {
                track.title.as_str()
            } else {
                fit_text_into(
                    text,
                    &track.title,
                    EXPANDED_TITLE_SIZE,
                    max_text_w,
                    &mut self.fit_buf,
                );
                self.fit_buf.as_str()
            };
            text.draw_baseline_clipped(
                pixmap,
                draw_title,
                left_x,
                title_base_y,
                EXPANDED_TITLE_SIZE,
                scale_alpha(self.colors.text, title_alpha * track_fade),
                clip_l,
                clip_r,
            );

            // Row 2: Artist subtitle.
            if !track.artist.is_empty() {
                let artist_base_y = y + EXPANDED_PAD_Y + 27.5 + slide_artist + track_slide;
                let draw_artist = if text.measure(&track.artist, EXPANDED_ARTIST_SIZE) <= max_text_w
                {
                    track.artist.as_str()
                } else {
                    fit_text_into(
                        text,
                        &track.artist,
                        EXPANDED_ARTIST_SIZE,
                        max_text_w,
                        &mut self.fit_buf,
                    );
                    self.fit_buf.as_str()
                };
                text.draw_baseline_clipped(
                    pixmap,
                    draw_artist,
                    left_x,
                    artist_base_y,
                    EXPANDED_ARTIST_SIZE,
                    scale_alpha(self.colors.muted, artist_alpha * track_fade),
                    clip_l,
                    clip_r,
                );
            }
        }

        // Row 3: Media transport controls (⏮  [⏯]  ⏭) + timestamp over pure black gradient.
        let btn_y = y + h - EXPANDED_PAD_Y - EXPANDED_BTN_SIZE - 8.5 + slide_controls;
        let prev_x = left_x - 2.0;
        let play_x = prev_x + EXPANDED_BTN_SIZE + EXPANDED_BTN_GAP;
        let next_x = play_x + EXPANDED_BTN_SIZE + EXPANDED_BTN_GAP;
        let btn_cy = btn_y + EXPANDED_BTN_SIZE * 0.5;

        if register_hits {
            self.prev_rect = Some(HitRect {
                x: prev_x,
                y: btn_y,
                w: EXPANDED_BTN_SIZE,
                h: EXPANDED_BTN_SIZE,
            });
            self.play_rect = Some(HitRect {
                x: play_x,
                y: btn_y,
                w: EXPANDED_BTN_SIZE,
                h: EXPANDED_BTN_SIZE,
            });
            self.next_rect = Some(HitRect {
                x: next_x,
                y: btn_y,
                w: EXPANDED_BTN_SIZE,
                h: EXPANDED_BTN_SIZE,
            });
        }

        draw_control_bg(
            pixmap,
            prev_x,
            btn_y,
            EXPANDED_BTN_SIZE,
            self.hover_alpha[0] * controls_alpha,
        );
        // Play/Pause circular pill button with accent fill when playing.
        if let Some(circle) = PathBuilder::from_circle(
            play_x + EXPANDED_BTN_SIZE * 0.5,
            btn_cy,
            EXPANDED_BTN_SIZE * 0.48,
        ) {
            let base_fill = if track_playing {
                self.colors.accent
            } else {
                (255, 255, 255, 30)
            };
            let hover_boost = self.hover_alpha[1] * 0.14;
            let fill = scale_alpha(base_fill, (controls_alpha * (0.92 + hover_boost)).min(1.0));
            fill_path(pixmap, &circle, fill);
        }
        draw_control_bg(
            pixmap,
            next_x,
            btn_y,
            EXPANDED_BTN_SIZE,
            self.hover_alpha[2] * controls_alpha,
        );

        let icon_light = scale_alpha(self.colors.text, controls_alpha);
        let play_icon_color = if track_playing {
            scale_alpha(self.colors.contrast_on_accent(), controls_alpha)
        } else {
            icon_light
        };
        draw_prev_icon(pixmap, prev_x + EXPANDED_BTN_SIZE * 0.5, btn_cy, 1.12, icon_light);
        if track_playing {
            draw_pause_icon(pixmap, play_x + EXPANDED_BTN_SIZE * 0.5, btn_cy, 1.08, play_icon_color);
        } else {
            draw_play_icon(pixmap, play_x + EXPANDED_BTN_SIZE * 0.5 + 0.5, btn_cy, 1.12, play_icon_color);
        }
        draw_next_icon(pixmap, next_x + EXPANDED_BTN_SIZE * 0.5, btn_cy, 1.12, icon_light);

        if has_time {
            let time_x = next_x + EXPANDED_BTN_SIZE + 11.0;
            let time_w = text.measure(&self.time_buf, EXPANDED_TIME_SIZE);
            let time_base_y = btn_cy + EXPANDED_TIME_SIZE * 0.34;
            let t_clip_l = time_x.floor() as i32 - 1;
            let t_clip_r = (time_x + time_w + 2.0).min(x + w - EXPANDED_PAD_X).ceil() as i32;
            if t_clip_r > t_clip_l + 8 {
                if has_art {
                    text.draw_baseline_clipped(
                        pixmap,
                        &self.time_buf,
                        time_x + 0.6,
                        time_base_y + 0.8,
                        EXPANDED_TIME_SIZE,
                        scale_alpha((0, 0, 0, 200), controls_alpha),
                        t_clip_l,
                        t_clip_r + 1,
                    );
                }
                text.draw_baseline_clipped(
                    pixmap,
                    &self.time_buf,
                    time_x,
                    time_base_y,
                    EXPANDED_TIME_SIZE,
                    scale_alpha(self.colors.muted, controls_alpha),
                    t_clip_l,
                    t_clip_r,
                );
            }
        }

        // Row 4: Full-width sleek playback progress bar near the bottom edge.
        if self.island_cfg.show_progress && track_length > 0 {
            let progress = self.display_progress.clamp(0.0, 1.0);
            let bar_left = left_x;
            let bar_span = (w - EXPANDED_PAD_X * 2.0).max(0.0);
            let bar_y = y + h - EXPANDED_PAD_Y - EXPANDED_PROGRESS_HEIGHT + 3.0;
            let bar_r = EXPANDED_PROGRESS_HEIGHT * 0.5;
            if bar_span > 8.0 {
                if let Some(bg) =
                    rounded_rect(bar_left, bar_y, bar_span, EXPANDED_PROGRESS_HEIGHT, bar_r)
                {
                    fill_path(pixmap, &bg, scale_alpha((255, 255, 255, 42), controls_alpha));
                }
                let fill_w = bar_span * progress;
                if fill_w >= 1.5 {
                    if let Some(fg) =
                        rounded_rect(bar_left, bar_y, fill_w, EXPANDED_PROGRESS_HEIGHT, bar_r)
                    {
                        fill_path(pixmap, &fg, scale_alpha(self.colors.accent, controls_alpha));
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

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn lerp_rgba(a: (u8, u8, u8, u8), b: (u8, u8, u8, u8), t: f32) -> (u8, u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    (
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t).round() as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t).round() as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t).round() as u8,
        (a.3 as f32 + (b.3 as f32 - a.3 as f32) * t).round() as u8,
    )
}

fn ease_out_quint(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv * inv * inv
}

fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

fn ease_out_back_soft(t: f32) -> f32 {
    let c1 = 1.15_f32;
    let c3 = c1 + 1.0;
    let u = t.clamp(0.0, 1.0) - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

fn scale_alpha(color: (u8, u8, u8, u8), factor: f32) -> (u8, u8, u8, u8) {
    let a = (color.3 as f32 * factor.clamp(0.0, 1.0)).round() as u8;
    (color.0, color.1, color.2, a)
}

fn centered_clamped(bar_w: f32, pill_w: f32, min_x: f32, max_x: f32) -> f32 {
    let ideal = (bar_w - pill_w) * 0.5;
    ideal.clamp(min_x, (max_x - pill_w).max(min_x))
}

fn fit_text_into(text: &mut TextRenderer, raw: &str, size: f32, max_w: f32, out: &mut String) {
    let total = raw.chars().count();
    let mut lo = 1usize;
    let mut hi = total;
    let mut best_byte_idx: Option<usize> = None;

    while lo <= hi {
        let mid = (lo + hi) / 2;
        out.clear();
        let keep = mid.saturating_sub(1);
        if let Some((idx, _)) = raw.char_indices().nth(keep) {
            out.push_str(&raw[..idx]);
            out.push('…');
            if text.measure(out, size) <= max_w {
                best_byte_idx = Some(idx);
                lo = mid + 1;
            } else {
                hi = mid - 1;
            }
        } else {
            out.push_str(raw);
            if text.measure(out, size) <= max_w {
                return;
            }
            hi = mid - 1;
        }
    }

    out.clear();
    if let Some(idx) = best_byte_idx {
        out.push_str(&raw[..idx]);
        out.push('…');
    }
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
    expand_t: f32,
    prev_art: Option<&AlbumArt>,
    curr_art: Option<&AlbumArt>,
    art_ease: f32,
    appear_alpha: f32,
    border: (u8, u8, u8, u8),
    art_canvas: &mut Option<Pixmap>,
    art_mask: &mut Option<Mask>,
    art_tile: &mut Option<Pixmap>,
) {
    let Some(path) = rounded_rect(x, y, w, h, r) else {
        return;
    };

    let ox = x.floor();
    let oy = y.floor();
    let cw = (x + w - ox).ceil().max(1.0) as u32;
    let ch = (y + h - oy).ceil().max(1.0) as u32;
    let lx = x - ox;
    let ly = y - oy;

    let Some(local_path) = rounded_rect(lx, ly, w, h, r) else {
        return;
    };

    if art_canvas
        .as_ref()
        .is_none_or(|p| p.width() != cw || p.height() != ch)
    {
        *art_canvas = Pixmap::new(cw, ch);
    }
    if art_mask
        .as_ref()
        .is_none_or(|m| m.width() != cw || m.height() != ch)
    {
        *art_mask = Mask::new(cw, ch);
    }
    let (Some(canvas), Some(mask)) = (art_canvas.as_mut(), art_mask.as_mut()) else {
        fill_and_stroke_pill(pixmap, x, y, w, h, r, (8, 8, 10, 245), border);
        return;
    };

    canvas.data_mut().fill(0);
    mask.data_mut().fill(0);
    mask.fill_path(&local_path, FillRule::Winding, true, Transform::identity());
    let mask: &Mask = mask;

    // Solid deep black base so control buttons and text always rest on pure black.
    canvas.fill_path(
        &local_path,
        &make_paint((6, 6, 8, 250)),
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    let mut blit_art = |target: &mut Pixmap, art: &AlbumArt, opacity: f32, settle_zoom: f32| {
        if opacity <= 0.01 || art.width == 0 || art.height == 0 {
            return;
        }
        let Some(src) = PixmapRef::from_bytes(&art.rgba, art.width, art.height) else {
            return;
        };

        // 1) Soft aspect-preserving ambient bleed kept tight on the right side so art never drifts left.
        let ambient_w = (w * lerp(0.46, 0.56, expand_t)).max(h);
        let ambient_scale = (ambient_w / art.width as f32).max(h / art.height as f32) * settle_zoom;
        let ambient_draw_w = art.width as f32 * ambient_scale;
        let ambient_draw_h = art.height as f32 * ambient_scale;
        let ambient_paint = PixmapPaint {
            opacity: (opacity * lerp(0.40, 0.46, expand_t)).clamp(0.0, 1.0),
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
                lx + w - ambient_draw_w,
                ly + (h - ambient_draw_h) * 0.5,
            ),
            Some(mask),
        );

        // 2) Proportional cover anchored exact-pixel flush on the right with a feathered left edge.
        //    Cross-fades smoothly from blurred (compact) to crisp (expanded) so the
        //    cover clearly focuses in as the card opens.
        let cover_scale_mul = lerp(1.16, 1.04, expand_t) * settle_zoom;
        let (sharp_bytes, sharp_w, sharp_h) = art.sharp_layer();
        let sharp_src = PixmapRef::from_bytes(sharp_bytes, sharp_w, sharp_h);
        let draw_ref_h = sharp_src.map_or(art.height as f32, |_| sharp_h as f32);
        let draw_ref_w = sharp_src.map_or(art.width as f32, |_| sharp_w as f32);
        let scale_sharp = (h * cover_scale_mul) / draw_ref_h;
        let draw_w = draw_ref_w * scale_sharp;
        let draw_h = draw_ref_h * scale_sharp;
        let tile_w = draw_w.ceil().max(1.0) as u32;
        let tile_h = h.ceil().max(1.0) as u32;
        if art_tile
            .as_ref()
            .is_none_or(|p| p.width() != tile_w || p.height() != tile_h)
        {
            *art_tile = Pixmap::new(tile_w, tile_h);
        }
        if let Some(tile) = art_tile.as_mut() {
            tile.data_mut().fill(0);
            let blur_scale = (h * cover_scale_mul) / art.height as f32;
            let blur_draw_w = art.width as f32 * blur_scale;
            let blur_draw_h = art.height as f32 * blur_scale;
            let blur_x = tile_w as f32 - blur_draw_w;
            let sharp_x = tile_w as f32 - draw_w;
            if expand_t < 0.99 || sharp_src.is_none() {
                tile.draw_pixmap(
                    0,
                    0,
                    src,
                    &PixmapPaint {
                        quality: FilterQuality::Bilinear,
                        ..PixmapPaint::default()
                    },
                    Transform::from_row(
                        blur_scale,
                        0.0,
                        0.0,
                        blur_scale,
                        blur_x,
                        (h - blur_draw_h) * 0.5,
                    ),
                    None,
                );
            }
            if expand_t > 0.01 {
                if let Some(crisp) = sharp_src {
                    tile.draw_pixmap(
                        0,
                        0,
                        crisp,
                        &PixmapPaint {
                            opacity: expand_t.clamp(0.0, 1.0),
                            quality: FilterQuality::Bilinear,
                            ..PixmapPaint::default()
                        },
                        Transform::from_row(
                            scale_sharp,
                            0.0,
                            0.0,
                            scale_sharp,
                            sharp_x,
                            (h - draw_h) * 0.5,
                        ),
                        None,
                    );
                }
            }
            let feather_end = lerp(0.38, 0.30, expand_t);
            if let (Some(tile_rect), Some(feather)) = (
                Rect::from_xywh(0.0, 0.0, tile_w as f32, tile_h as f32),
                LinearGradient::new(
                    Point::from_xy(0.0, 0.0),
                    Point::from_xy(tile_w as f32, 0.0),
                    vec![
                        GradientStop::new(0.0, Color::from_rgba8(255, 255, 255, 0)),
                        GradientStop::new(feather_end, Color::from_rgba8(255, 255, 255, 255)),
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
                Transform::from_translate(lx + w - tile_w as f32, ly),
                Some(mask),
            );
        }
    };

    if let Some(prev) = prev_art {
        if art_ease < 1.0 {
            blit_art(canvas, prev, (1.0 - art_ease) * appear_alpha, 1.0);
        }
    }
    if let Some(curr) = curr_art {
        let zoom = 1.0 + (1.0 - art_ease) * 0.05;
        blit_art(canvas, curr, art_ease * appear_alpha, zoom);
    }

    // Horizontal gradient: pure black behind buttons -> smooth fade across middle -> clear cover on right.
    let btn_stop = (buttons_end_local_x / w.max(1.0)).clamp(0.18, lerp(0.44, 0.52, expand_t));
    let mid_stop = (btn_stop + lerp(0.24, 0.14, expand_t)).min(0.76);
    let mid_alpha = lerp(190.0, 140.0, expand_t).round() as u8;
    let cover_edge_alpha = lerp(118.0, 44.0, expand_t).round() as u8;
    let near_right_alpha = lerp(76.0, 16.0, expand_t).round() as u8;
    let right_veil = lerp(28.0, 6.0, expand_t).round() as u8;
    if let (Some(rect), Some(shader)) = (
        Rect::from_xywh(lx, ly, w, h),
        LinearGradient::new(
            Point::from_xy(lx, ly),
            Point::from_xy(lx + w, ly),
            vec![
                GradientStop::new(0.0, Color::from_rgba8(6, 6, 8, 255)),
                GradientStop::new(btn_stop, Color::from_rgba8(6, 6, 8, 254)),
                GradientStop::new(mid_stop, Color::from_rgba8(6, 6, 8, mid_alpha)),
                GradientStop::new(0.78, Color::from_rgba8(6, 6, 8, cover_edge_alpha)),
                GradientStop::new(0.86, Color::from_rgba8(6, 6, 8, near_right_alpha)),
                GradientStop::new(1.0, Color::from_rgba8(6, 6, 8, right_veil)),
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
        canvas.fill_rect(rect, &grad_paint, Transform::identity(), Some(mask));
    }

    // Subtle bottom vignette when expanded so the full-width progress bar stays crisp over bright art.
    if expand_t > 0.05 {
        let vig_alpha = (expand_t * 115.0).round().clamp(0.0, 255.0) as u8;
        if let (Some(rect), Some(vshader)) = (
            Rect::from_xywh(lx, ly + h * 0.55, w, h * 0.45),
            LinearGradient::new(
                Point::from_xy(lx, ly + h * 0.55),
                Point::from_xy(lx, ly + h),
                vec![
                    GradientStop::new(0.0, Color::from_rgba8(6, 6, 8, 0)),
                    GradientStop::new(1.0, Color::from_rgba8(6, 6, 8, vig_alpha)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ),
        ) {
            canvas.fill_rect(
                rect,
                &Paint {
                    shader: vshader,
                    anti_alias: true,
                    ..Paint::default()
                },
                Transform::identity(),
                Some(mask),
            );
        }
    }

    pixmap.draw_pixmap(
        ox as i32,
        oy as i32,
        canvas.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );

    // Outer tinted border + subtle top inner highlight when expanded.
    let stroke = Stroke {
        width: 1.0,
        ..Stroke::default()
    };
    if expand_t > 0.1 {
        if let Some(inner) = rounded_rect(x + 1.0, y + 1.0, (w - 2.0).max(1.0), (h - 2.0).max(1.0), (r - 1.0).max(1.0)) {
            pixmap.stroke_path(
                &inner,
                &make_paint(scale_alpha(BORDER_SHEEN, expand_t * appear_alpha)),
                &stroke,
                Transform::identity(),
                None,
            );
        }
    }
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

fn draw_control_bg(pixmap: &mut Pixmap, x: f32, y: f32, size: f32, hover_alpha: f32) {
    if hover_alpha <= 0.01 {
        return;
    }
    if let Some(circle) = PathBuilder::from_circle(x + size * 0.5, y + size * 0.5, size * 0.48) {
        fill_path(pixmap, &circle, scale_alpha(HOVER_BG, hover_alpha));
    }
}

fn draw_play_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: (u8, u8, u8, u8)) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 2.2 * s, cy - 3.5 * s);
    pb.line_to(cx + 3.4 * s, cy);
    pb.line_to(cx - 2.2 * s, cy + 3.5 * s);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, color);
    }
}

fn draw_pause_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: (u8, u8, u8, u8)) {
    for dx in [-2.6_f32, 0.8] {
        if let Some(bar) = rounded_rect(cx + dx * s, cy - 3.4 * s, 1.8 * s, 6.8 * s, 0.5 * s) {
            fill_path(pixmap, &bar, color);
        }
    }
}

fn draw_prev_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: (u8, u8, u8, u8)) {
    if let Some(bar) = rounded_rect(cx - 3.1 * s, cy - 3.0 * s, 1.3 * s, 6.0 * s, 0.35 * s) {
        fill_path(pixmap, &bar, color);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(cx + 2.9 * s, cy - 3.0 * s);
    pb.line_to(cx - 1.3 * s, cy);
    pb.line_to(cx + 2.9 * s, cy + 3.0 * s);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, color);
    }
}

fn draw_next_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: (u8, u8, u8, u8)) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 2.9 * s, cy - 3.0 * s);
    pb.line_to(cx + 1.3 * s, cy);
    pb.line_to(cx - 2.9 * s, cy + 3.0 * s);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, color);
    }
    if let Some(bar) = rounded_rect(cx + 1.8 * s, cy - 3.0 * s, 1.3 * s, 6.0 * s, 0.35 * s) {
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

        for _ in 0..15 {
            island.advance(0.05);
        }
        assert_eq!(island.transition_kind, TransitionKind::None);
        assert!(!island.is_animating());

        // Playing track A -> track B triggers TrackChange and keeps prev_label_buf.
        island.set_track(Some(sample_track("Resonance", "HOME", true)));
        assert_eq!(island.transition_kind, TransitionKind::TrackChange);
        assert_eq!(island.prev_label_buf, "Midnight City — M83");
        assert!(island.is_animating());

        for _ in 0..15 {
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

    #[test]
    fn expands_into_rectangular_card_with_gradient_and_controls() {
        let mut raw = vec![0u8; 32 * 32 * 4];
        for px in raw.chunks_exact_mut(4) {
            px[0] = 90;
            px[1] = 210;
            px[2] = 245;
            px[3] = 255;
        }
        let art = AlbumArt::from_rgba_blurred(&raw, 32, 32).expect("blurred art");

        let mut island = Island::new();
        island.set_track(Some(sample_track("Midnight City", "M83", true)));
        island.set_art(Some(art));
        island.set_expanded(true);

        // Spring advances smoothly to full expansion.
        assert!(island.is_expanded());
        assert!(island.required_surface_height(34) > 34);
        for _ in 0..35 {
            island.advance(0.03);
        }
        assert!(island.expand_t > 0.98);

        let mut text = TextRenderer::new().expect("embedded font");
        let surf_h = island.required_surface_height(34);
        let mut pixmap = Pixmap::new(1200, surf_h).expect("valid pixmap");
        island.draw(&mut pixmap, &mut text, 1200.0, 34.0, 220.0, 1020.0);

        let (rx, ry, rw, rh, _rr) = island.expanded_rect().expect("expanded rect");
        assert!(rh >= EXPANDED_HEIGHT - 1.0);
        assert!(rw >= EXPANDED_WIDTH - 1.0);

        // Controls are placed in the lower left inside the expanded rectangle.
        let play = island.play_rect.expect("play hitbox");
        assert!(play.y > 34.0, "expanded play button should drop below compact bar");

        // Left side behind controls stays pure black; right side shows blurred cyan cover.
        let left_bg = pixmap.pixel(rx as u32 + 6, (ry + rh * 0.5) as u32).unwrap();
        assert!(left_bg.red() < 25 && left_bg.green() < 25 && left_bg.blue() < 25);

        let right_bg = pixmap.pixel((rx + rw) as u32 - 14, (ry + rh * 0.45) as u32).unwrap();
        assert!(right_bg.green() > 120 && right_bg.blue() > 140);
    }
}
