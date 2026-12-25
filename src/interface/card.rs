//! Shared spring animation, glass card surface, and vector painting helpers
//! used by Astatine's expandable dropdown panels.

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use super::text::TextRenderer;
use super::window::rounded_rect;
use crate::data::config::{AnimationsConfig, Colors, Rgba};

pub const CARD_GAP_Y: f32 = 5.0;
pub const CARD_RADIUS: f32 = 14.0;
pub const CARD_PAD_X: f32 = 14.0;
pub const CARD_PAD_Y: f32 = 11.0;
pub const EXPAND_SPRING_OMEGA: f32 = 14.5;

pub const HEADER_SIZE: f32 = 9.4;
pub const BORDER_SHEEN: Rgba = (255, 255, 255, 24);
pub const DIVIDER_COLOR: Rgba = (255, 255, 255, 28);
pub const TRACK_BG: Rgba = (255, 255, 255, 24);
pub const HOVER_BG: Rgba = (255, 255, 255, 26);

#[derive(Debug, Clone, Copy, Default)]
pub struct HitRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl HitRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// Critically-damped spring matching `MetricsPanel` and `Island`.
#[derive(Debug, Clone, Copy)]
pub struct CardSpring {
    pub open: bool,
    pub value: f32,
    vel: f32,
}

impl CardSpring {
    pub fn new() -> Self {
        Self {
            open: false,
            value: 0.0,
            vel: 0.0,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.open || self.value > 0.008
    }

    pub fn toggle(&mut self, anim: AnimationsConfig) -> bool {
        self.open = !self.open;
        if !anim.enabled {
            self.snap();
        }
        self.open
    }

    pub fn close(&mut self, anim: AnimationsConfig) -> bool {
        if !self.open {
            return false;
        }
        self.open = false;
        if !anim.enabled {
            self.snap();
        }
        true
    }

    pub fn snap(&mut self) {
        self.value = if self.open { 1.0 } else { 0.0 };
        self.vel = 0.0;
    }

    pub fn advance(&mut self, dt_secs: f32, anim: AnimationsConfig) {
        if !anim.enabled {
            self.snap();
            return;
        }
        let target = if self.open { 1.0 } else { 0.0 };
        let disp = self.value - target;
        if disp.abs() < 0.0015 && self.vel.abs() < 0.005 {
            self.value = target;
            self.vel = 0.0;
            return;
        }
        let speed = anim.speed.clamp(0.25, 3.0);
        let dt = dt_secs.clamp(0.0, 0.1) * speed;
        let omega = EXPAND_SPRING_OMEGA;
        let exp_term = (-omega * dt).exp();
        let temp = (self.vel + omega * disp) * dt;
        self.vel = (self.vel - omega * temp) * exp_term;
        self.value = (target + (disp + temp) * exp_term).clamp(0.0, 1.0);
    }

    pub fn is_animating(&self, anim: AnimationsConfig) -> bool {
        if !anim.enabled {
            return false;
        }
        let target = if self.open { 1.0 } else { 0.0 };
        (self.value - target).abs() >= 0.0015 || self.vel.abs() >= 0.005
    }
}

impl Default for CardSpring {
    fn default() -> Self {
        Self::new()
    }
}

/// Computes the `(x, y, w, h)` for a dropdown card anchored either beneath a top bar
/// or above a bottom bar.
pub fn layout_card(
    anchor_x: f32,
    anchor_right: bool,
    bar_w: f32,
    bar_y: f32,
    bar_h: f32,
    surface_h: f32,
    card_w: f32,
    full_h: f32,
    exp: f32,
    bottom_anchor: bool,
) -> (f32, f32, f32, f32) {
    let w = card_w.min((bar_w - 20.0).max(160.0));
    let max_h = if bottom_anchor {
        (bar_y - 4.0).max(20.0)
    } else {
        (surface_h - (bar_y + bar_h) - 4.0).max(20.0)
    };
    let h = (full_h * (0.28 + 0.72 * exp)).min(max_h);
    let raw_x = if anchor_right { anchor_x - w } else { anchor_x };
    let x = raw_x.clamp(8.0, (bar_w - w - 8.0).max(8.0));
    let slide = (1.0 - exp) * 6.0;
    let y = if bottom_anchor {
        bar_y - CARD_GAP_Y - h + slide
    } else {
        bar_y + bar_h + CARD_GAP_Y - slide
    };
    (x, y, w, h)
}

/// Paints the translucent dark card surface, shadow, border, and inner sheen.
pub fn draw_card_shell(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    exp: f32,
    colors: &Colors,
) {
    let shadow_alpha = (exp * 96.0).round().clamp(0.0, 255.0) as u8;
    if let Some(shadow) = rounded_rect(x + 1.5, y + 3.0 * exp, w - 3.0, h, CARD_RADIUS) {
        fill_path(pixmap, &shadow, (0, 0, 0, shadow_alpha));
    }

    let card_bg = scale_alpha(
        (
            colors.pill.0.min(26),
            colors.pill.1.min(26),
            colors.pill.2.min(32),
            244,
        ),
        exp,
    );
    let border = scale_alpha((255, 255, 255, 38), exp);
    if let Some(path) = rounded_rect(x, y, w, h, CARD_RADIUS) {
        fill_path(pixmap, &path, card_bg);
        stroke_path(pixmap, &path, 1.0, border);
    }
    if exp > 0.2 {
        if let Some(inner) = rounded_rect(
            x + 1.0,
            y + 1.0,
            (w - 2.0).max(1.0),
            (h - 2.0).max(1.0),
            (CARD_RADIUS - 1.0).max(1.0),
        ) {
            stroke_path(pixmap, &inner, 1.0, scale_alpha(BORDER_SHEEN, exp));
        }
    }
}

/// Draws the signature Astatine dot + uppercase title header row inside a card.
/// Returns the `y` coordinate of the divider beneath the header.
#[allow(clippy::too_many_arguments)]
pub fn draw_card_header(
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    title: &str,
    lx: f32,
    y: f32,
    inner_w: f32,
    alpha: f32,
    colors: &Colors,
    clip_l: i32,
    clip_r: i32,
) -> f32 {
    let dot_cy = y + CARD_PAD_Y + 4.5;
    if let Some(dot) = PathBuilder::from_circle(lx + 2.5, dot_cy, 2.5) {
        fill_path(pixmap, &dot, scale_alpha(colors.accent, alpha));
    }
    text.draw_baseline_clipped(
        pixmap,
        title,
        lx + 9.0,
        dot_cy + HEADER_SIZE * 0.34,
        HEADER_SIZE,
        scale_alpha(colors.text, alpha * 0.92),
        clip_l,
        clip_r,
    );
    let div_y = y + 28.0;
    draw_card_divider(pixmap, lx, div_y, inner_w, alpha);
    div_y
}

pub fn draw_card_divider(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, alpha: f32) {
    if let Some(path) = rounded_rect(x, y, w, 1.0, 0.5) {
        fill_path(pixmap, &path, scale_alpha(DIVIDER_COLOR, alpha));
    }
}

pub fn scale_alpha(color: Rgba, factor: f32) -> Rgba {
    let a = (color.3 as f32 * factor.clamp(0.0, 1.0)).round() as u8;
    (color.0, color.1, color.2, a)
}

pub fn make_paint(color: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(color.0, color.1, color.2, color.3);
    p.anti_alias = true;
    p
}

pub fn fill_path(pixmap: &mut Pixmap, path: &Path, color: Rgba) {
    if color.3 == 0 {
        return;
    }
    pixmap.fill_path(path, &make_paint(color), FillRule::Winding, Transform::identity(), None);
}

pub fn stroke_path(pixmap: &mut Pixmap, path: &Path, width: f32, color: Rgba) {
    if color.3 == 0 {
        return;
    }
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(path, &make_paint(color), &stroke, Transform::identity(), None);
}
