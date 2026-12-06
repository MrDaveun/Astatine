//! Center multitasking island.
//!
//! Designed around [`IslandMode`] so future modes (such as search or quick
//! actions) can plug in alongside the active music player view.

use std::fmt::Write as _;

use tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

use super::text::TextRenderer;
use super::window::rounded_rect;
use crate::data::music::{self, Track};

// ---- Island measurements (in pixels) ----
const ISLAND_HEIGHT: f32 = 28.0;
const ISLAND_PAD_X: f32 = 12.0;
const IDLE_WIDTH: f32 = 124.0;
const MIN_ACTIVE_WIDTH: f32 = 220.0;
const MAX_ACTIVE_WIDTH: f32 = 460.0;
const MIN_DRAW_WIDTH: f32 = 80.0;
const BTN_SIZE: f32 = 20.0;
const BTN_GAP: f32 = 2.0;
const SECTION_GAP: f32 = 10.0;
const PROGRESS_HEIGHT: f32 = 2.0;

// ---- Typography ----
const LABEL_FONT_SIZE: f32 = 12.5;
const TIME_FONT_SIZE: f32 = 11.0;

// ---- Colors (RGBA) ----
const PILL_BG: (u8, u8, u8, u8) = (32, 32, 36, 224);
const PILL_BG_IDLE: (u8, u8, u8, u8) = (32, 32, 36, 195);
const BORDER_IDLE: (u8, u8, u8, u8) = (255, 255, 255, 30);
const BORDER_PLAYING: (u8, u8, u8, u8) = (212, 175, 55, 90);
const HOVER_BG: (u8, u8, u8, u8) = (255, 255, 255, 28);
const TEXT_LIGHT: (u8, u8, u8, u8) = (242, 242, 242, 255);
const TEXT_MUTED: (u8, u8, u8, u8) = (165, 165, 174, 255);
const GOLD: (u8, u8, u8, u8) = (212, 175, 55, 255); // #D4AF37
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

/// State and layout hitboxes for the center multitasking island.
pub struct Island {
    mode: IslandMode,
    track: Option<Track>,
    label_buf: String,
    time_buf: String,
    prev_rect: Option<HitRect>,
    play_rect: Option<HitRect>,
    next_rect: Option<HitRect>,
    hovered: Option<IslandAction>,
}

impl Island {
    pub fn new() -> Self {
        Self {
            mode: IslandMode::Music,
            track: None,
            label_buf: String::with_capacity(64),
            time_buf: String::with_capacity(16),
            prev_rect: None,
            play_rect: None,
            next_rect: None,
            hovered: None,
        }
    }

    /// Queries the current MPRIS player and updates cached display strings.
    pub fn refresh(&mut self) {
        match self.mode {
            IslandMode::Music => self.set_track(music::current_track()),
        }
    }

    /// Replaces the displayed track and reformats cached label/time buffers.
    pub fn set_track(&mut self, track: Option<Track>) {
        self.label_buf.clear();
        self.time_buf.clear();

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
            }
        }

        self.track = track;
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
    /// so it never overlaps the left metrics or right clock.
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

        let Some(ref track) = self.track else {
            let pill_w = IDLE_WIDTH.min(available);
            let pill_x = centered_clamped(bar_w, pill_w, min_x, max_x);
            fill_and_stroke_pill(pixmap, pill_x, y, pill_w, ISLAND_HEIGHT, radius, PILL_BG_IDLE, BORDER_IDLE);

            let label = "No media";
            let label_w = text.measure(label, TIME_FONT_SIZE);
            let dot_r = 2.5;
            let dot_gap = 7.0;
            let content_w = dot_r * 2.0 + dot_gap + label_w;
            let start_x = pill_x + (pill_w - content_w) * 0.5;
            let cy = y + ISLAND_HEIGHT * 0.5;

            if let Some(dot) = PathBuilder::from_circle(start_x + dot_r, cy, dot_r) {
                fill_path(pixmap, &dot, TEXT_MUTED);
            }
            text.draw_centered_y(
                pixmap,
                label,
                start_x + dot_r * 2.0 + dot_gap,
                bar_h,
                TIME_FONT_SIZE,
                TEXT_MUTED,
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
        let desired_w = ISLAND_PAD_X * 2.0
            + controls_w
            + SECTION_GAP
            + label_w
            + if has_time { SECTION_GAP + time_w } else { 0.0 };
        let pill_w = desired_w
            .clamp(MIN_ACTIVE_WIDTH.min(available), MAX_ACTIVE_WIDTH.min(available));
        let pill_x = centered_clamped(bar_w, pill_w, min_x, max_x);

        let border = if track.playing {
            BORDER_PLAYING
        } else {
            BORDER_IDLE
        };
        fill_and_stroke_pill(pixmap, pill_x, y, pill_w, ISLAND_HEIGHT, radius, PILL_BG, border);

        // Media transport controls on the left side of the island.
        let btn_y = y + (ISLAND_HEIGHT - BTN_SIZE) * 0.5;
        let prev_x = pill_x + ISLAND_PAD_X - 2.0;
        let play_x = prev_x + BTN_SIZE + BTN_GAP;
        let next_x = play_x + BTN_SIZE + BTN_GAP;

        self.prev_rect = Some(HitRect { x: prev_x, y: btn_y, w: BTN_SIZE, h: BTN_SIZE });
        self.play_rect = Some(HitRect { x: play_x, y: btn_y, w: BTN_SIZE, h: BTN_SIZE });
        self.next_rect = Some(HitRect { x: next_x, y: btn_y, w: BTN_SIZE, h: BTN_SIZE });

        draw_control_bg(pixmap, prev_x, btn_y, self.hovered == Some(IslandAction::Previous));
        draw_control_bg(pixmap, play_x, btn_y, self.hovered == Some(IslandAction::PlayPause));
        draw_control_bg(pixmap, next_x, btn_y, self.hovered == Some(IslandAction::Next));

        let cy = y + ISLAND_HEIGHT * 0.5;
        draw_prev_icon(pixmap, prev_x + BTN_SIZE * 0.5, cy, TEXT_LIGHT);
        let play_color = if track.playing { GOLD } else { TEXT_LIGHT };
        if track.playing {
            draw_pause_icon(pixmap, play_x + BTN_SIZE * 0.5, cy, play_color);
        } else {
            draw_play_icon(pixmap, play_x + BTN_SIZE * 0.5, cy, play_color);
        }
        draw_next_icon(pixmap, next_x + BTN_SIZE * 0.5, cy, TEXT_LIGHT);

        // Decide whether there is room for the timestamp on the right.
        let text_left = next_x + BTN_SIZE + SECTION_GAP;
        let text_right = pill_x + pill_w - ISLAND_PAD_X;
        let show_time = has_time && (text_right - text_left) > time_w + SECTION_GAP + 60.0;

        let max_label_w = if show_time {
            (text_right - time_w - SECTION_GAP - text_left).max(0.0)
        } else {
            (text_right - text_left).max(0.0)
        };

        let content_h = if track.length > 0 { bar_h - 2.0 } else { bar_h };

        if max_label_w > 12.0 {
            if label_w <= max_label_w {
                text.draw_centered_y(pixmap, &self.label_buf, text_left, content_h, LABEL_FONT_SIZE, TEXT_LIGHT);
            } else {
                let fitted = fit_text(text, &self.label_buf, LABEL_FONT_SIZE, max_label_w);
                text.draw_centered_y(pixmap, &fitted, text_left, content_h, LABEL_FONT_SIZE, TEXT_LIGHT);
            }
        }

        if show_time {
            text.draw_centered_y(
                pixmap,
                &self.time_buf,
                text_right - time_w,
                content_h,
                TIME_FONT_SIZE,
                TEXT_MUTED,
            );
        }

        // Thin progress bar along the bottom edge of the island.
        if track.length > 0 {
            let progress = (track.position as f32 / track.length as f32).clamp(0.0, 1.0);
            let bar_left = pill_x + radius;
            let bar_span = (pill_w - radius * 2.0).max(0.0);
            let bar_y = y + ISLAND_HEIGHT - PROGRESS_HEIGHT - 0.5;
            if bar_span > 4.0 {
                if let Some(bg) = rounded_rect(bar_left, bar_y, bar_span, PROGRESS_HEIGHT, 1.0) {
                    fill_path(pixmap, &bg, PROGRESS_TRACK);
                }
                let fill_w = bar_span * progress;
                if fill_w >= 1.0 {
                    if let Some(fg) = rounded_rect(bar_left, bar_y, fill_w, PROGRESS_HEIGHT, 1.0) {
                        fill_path(pixmap, &fg, GOLD);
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
    pixmap.fill_path(path, &make_paint(color), FillRule::Winding, Transform::identity(), None);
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
    pb.move_to(cx - 2.6, cy - 4.2);
    pb.line_to(cx + 4.0, cy);
    pb.line_to(cx - 2.6, cy + 4.2);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, color);
    }
}

fn draw_pause_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: (u8, u8, u8, u8)) {
    for dx in [-3.1_f32, 0.9] {
        if let Some(bar) = rounded_rect(cx + dx, cy - 4.0, 2.2, 8.0, 0.6) {
            fill_path(pixmap, &bar, color);
        }
    }
}

fn draw_prev_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: (u8, u8, u8, u8)) {
    if let Some(bar) = rounded_rect(cx - 3.6, cy - 3.6, 1.5, 7.2, 0.4) {
        fill_path(pixmap, &bar, color);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(cx + 3.4, cy - 3.6);
    pb.line_to(cx - 1.6, cy);
    pb.line_to(cx + 3.4, cy + 3.6);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, color);
    }
}

fn draw_next_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: (u8, u8, u8, u8)) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 3.4, cy - 3.6);
    pb.line_to(cx + 1.6, cy);
    pb.line_to(cx - 3.4, cy + 3.6);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path(pixmap, &path, color);
    }
    if let Some(bar) = rounded_rect(cx + 2.1, cy - 3.6, 1.5, 7.2, 0.4) {
        fill_path(pixmap, &bar, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(playing: bool) -> Track {
        Track {
            title: "Midnight City".to_string(),
            artist: "M83".to_string(),
            playing,
            position: 75,
            length: 243,
        }
    }

    #[test]
    fn formats_track_label_and_time() {
        let mut island = Island::new();
        assert_eq!(island.mode, IslandMode::Music);

        island.set_track(Some(sample_track(true)));
        assert_eq!(island.label_buf, "Midnight City — M83");
        assert_eq!(island.time_buf, "1:15 / 4:03");

        island.set_track(None);
        assert!(island.label_buf.is_empty());
        assert!(island.time_buf.is_empty());
    }

    #[test]
    fn idle_island_draws_centered_without_hitboxes() {
        let mut island = Island::new();
        let mut text = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(1000, 40).expect("valid pixmap");

        island.draw(&mut pixmap, &mut text, 1000.0, 40.0, 220.0, 920.0);
        assert!(island.hit_test(500.0, 20.0).is_none());

        let has_center = (440..560)
            .any(|x| (6..34).any(|y| pixmap.pixel(x, y).is_some_and(|p| p.alpha() > 0)));
        assert!(has_center, "expected idle island pixels in the center");
    }

    #[test]
    fn active_island_exposes_control_hitboxes_and_hover() {
        let mut island = Island::new();
        island.set_track(Some(sample_track(true)));
        let mut text = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(1200, 40).expect("valid pixmap");

        island.draw(&mut pixmap, &mut text, 1200.0, 40.0, 240.0, 1100.0);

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
        island.set_track(Some(sample_track(false)));
        let mut text = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(300, 40).expect("valid pixmap");

        island.draw(&mut pixmap, &mut text, 300.0, 40.0, 140.0, 180.0);
        assert!(island.prev_rect.is_none());
        assert!(pixmap.pixels().iter().all(|p| p.alpha() == 0));
    }
}
