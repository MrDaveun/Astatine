//! Power button vector icon and expandable session power menu card.

use std::f32::consts::PI;

use tiny_skia::{
    LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

use super::card::{
    draw_card_header, draw_card_shell, fill_path, layout_card, scale_alpha, stroke_path,
    CardSpring, HitRect, CARD_PAD_X, CARD_PAD_Y, HOVER_BG,
};
use super::text::TextRenderer;
use super::window::rounded_rect;
use crate::data::config::{AnimationsConfig, Colors, Rgba};
use crate::data::power::PowerAction;

pub const ICON_WIDTH: f32 = 14.0;
const ICON_HEIGHT: f32 = 14.0;

const CARD_W: f32 = 196.0;
const ROW_H: f32 = 28.0;
const ROW_GAP: f32 = 3.0;
const LABEL_SIZE: f32 = 11.0;

/// Draws a crisp power icon (`⏻`) centered at `(cx, cy)`.
pub fn draw_power_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, scale: f32, color: Rgba) {
    let ts = Transform::from_row(scale, 0.0, 0.0, scale, cx, cy);
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.0, color.1, color.2, color.3);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: 1.65,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    // Open ring from -52° to +232° around the top stem.
    let r = 5.1;
    let steps = 22;
    let start = (-50.0_f32) * PI / 180.0;
    let end = (230.0_f32) * PI / 180.0;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let a = start + (end - start) * (i as f32 / steps as f32);
        let px = r * a.cos();
        let py = r * a.sin();
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    if let Some(arc) = pb.finish() {
        pixmap.stroke_path(&arc, &paint, &stroke, ts, None);
    }

    let mut stem = PathBuilder::new();
    stem.move_to(0.0, -6.2);
    stem.line_to(0.0, -0.8);
    if let Some(line) = stem.finish() {
        pixmap.stroke_path(&line, &paint, &stroke, ts, None);
    }
    let _ = (ICON_WIDTH, ICON_HEIGHT);
}

/// Interactive dropdown card exposing Lock, Suspend, Logout, Reboot, and Shutdown.
pub struct PowerPanel {
    spring: CardSpring,
    anchor_right_x: f32,
    card_rect: Option<(f32, f32, f32, f32, f32)>,
    row_hits: [HitRect; 5],
    hovered: Option<usize>,
    armed: Option<PowerAction>,
    colors: Colors,
    anim_cfg: AnimationsConfig,
}

impl PowerPanel {
    pub fn new() -> Self {
        Self {
            spring: CardSpring::new(),
            anchor_right_x: 1200.0,
            card_rect: None,
            row_hits: [HitRect::default(); 5],
            hovered: None,
            armed: None,
            colors: Colors::default(),
            anim_cfg: AnimationsConfig::default(),
        }
    }

    pub fn set_colors(&mut self, colors: Colors) {
        self.colors = colors;
    }

    pub fn set_animations(&mut self, anim: AnimationsConfig) {
        self.anim_cfg = anim;
        if !anim.enabled {
            self.spring.snap();
        }
    }

    pub fn set_anchor_right_x(&mut self, x: f32) {
        self.anchor_right_x = x;
    }

    pub fn is_open(&self) -> bool {
        self.spring.open
    }

    pub fn is_visible(&self) -> bool {
        self.spring.is_visible()
    }

    pub fn toggle(&mut self) -> bool {
        self.armed = None;
        self.spring.toggle(self.anim_cfg)
    }

    pub fn close(&mut self) -> bool {
        self.armed = None;
        self.hovered = None;
        self.spring.close(self.anim_cfg)
    }

    pub fn card_height(&self) -> f32 {
        36.0 + PowerAction::ALL.len() as f32 * ROW_H + 4.0 * ROW_GAP + CARD_PAD_Y
    }

    pub fn required_extra_height(&self) -> f32 {
        if self.is_visible() {
            super::card::CARD_GAP_Y + self.card_height() + 8.0
        } else {
            0.0
        }
    }

    pub fn expanded_rect(&self) -> Option<(f32, f32, f32, f32, f32)> {
        if self.spring.value <= 0.01 {
            return None;
        }
        self.card_rect
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        self.spring.value > 0.02
            && self
                .card_rect
                .is_some_and(|(x, y, w, h, _)| px >= x && px <= x + w && py >= y && py <= y + h)
    }

    pub fn set_hover(&mut self, pos: Option<(f32, f32)>) -> bool {
        let next = pos.and_then(|(px, py)| {
            if !self.contains(px, py) {
                return None;
            }
            self.row_hits.iter().position(|r| r.contains(px, py))
        });
        if next != self.hovered {
            self.hovered = next;
            true
        } else {
            false
        }
    }

    /// Handles a click inside the panel. Returns `Some(action)` when an action should execute.
    pub fn click(&mut self, px: f32, py: f32) -> Option<PowerAction> {
        if !self.contains(px, py) {
            return None;
        }
        let idx = self.row_hits.iter().position(|r| r.contains(px, py))?;
        let action = PowerAction::ALL[idx];
        if action.needs_confirm() && self.armed != Some(action) {
            self.armed = Some(action);
            return None;
        }
        self.armed = None;
        self.close();
        Some(action)
    }

    pub fn advance(&mut self, dt_secs: f32) {
        self.spring.advance(dt_secs, self.anim_cfg);
    }

    pub fn is_animating(&self) -> bool {
        self.spring.is_animating(self.anim_cfg)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        bar_w: f32,
        bar_y: f32,
        bar_h: f32,
        bottom_anchor: bool,
        pt_br: bool,
    ) {
        let exp = self.spring.value.clamp(0.0, 1.0);
        if exp <= 0.01 {
            self.card_rect = None;
            return;
        }

        let (x, y, w, h) = layout_card(
            self.anchor_right_x,
            true,
            bar_w,
            bar_y,
            bar_h,
            pixmap.height() as f32,
            CARD_W,
            self.card_height(),
            exp,
            bottom_anchor,
        );
        self.card_rect = Some((x, y, w, h, super::card::CARD_RADIUS));
        draw_card_shell(pixmap, x, y, w, h, exp, &self.colors);

        let content_alpha = ((exp - 0.22) / 0.78).clamp(0.0, 1.0);
        if content_alpha <= 0.01 || h < 60.0 {
            return;
        }

        let lx = x + CARD_PAD_X;
        let rx = x + w - CARD_PAD_X;
        let inner_w = (rx - lx).max(40.0);
        let clip_l = lx.floor() as i32;
        let clip_r = rx.ceil() as i32;

        let header = if pt_br { "ENERGIA" } else { "POWER" };
        let div_y = draw_card_header(
            pixmap,
            text,
            header,
            lx,
            y,
            inner_w,
            content_alpha,
            &self.colors,
            clip_l,
            clip_r,
        );

        let mut ry = div_y + 8.0;
        for (i, action) in PowerAction::ALL.iter().copied().enumerate() {
            let rect = HitRect::new(lx, ry, inner_w, ROW_H);
            self.row_hits[i] = rect;

            let is_armed = self.armed == Some(action);
            let is_hovered = self.hovered == Some(i);
            let accent_col = match action {
                PowerAction::Shutdown => self.colors.danger,
                PowerAction::Reboot | PowerAction::Logout => self.colors.warning,
                _ => self.colors.accent,
            };

            if is_armed {
                if let Some(bg) = rounded_rect(rect.x, rect.y, rect.w, rect.h, 8.0) {
                    fill_path(pixmap, &bg, scale_alpha(accent_col, content_alpha * 0.22));
                    stroke_path(pixmap, &bg, 1.0, scale_alpha(accent_col, content_alpha * 0.70));
                }
            } else if is_hovered {
                if let Some(bg) = rounded_rect(rect.x, rect.y, rect.w, rect.h, 8.0) {
                    fill_path(pixmap, &bg, scale_alpha(HOVER_BG, content_alpha));
                }
            }

            let dot_color = if is_armed || is_hovered {
                accent_col
            } else {
                self.colors.muted
            };
            draw_action_glyph(pixmap, action, rect.x + 12.0, rect.y + ROW_H * 0.5, scale_alpha(dot_color, content_alpha));

            let label = if is_armed {
                if pt_br { "Confirmar?" } else { "Confirm?" }
            } else {
                action.label(pt_br)
            };
            let text_color = if is_armed {
                accent_col
            } else {
                self.colors.text
            };
            let base_y = text.centered_baseline(ROW_H, LABEL_SIZE) + rect.y;
            text.draw_baseline_clipped(
                pixmap,
                label,
                rect.x + 26.0,
                base_y,
                LABEL_SIZE,
                scale_alpha(text_color, content_alpha),
                clip_l,
                clip_r,
            );

            ry += ROW_H + ROW_GAP;
        }
    }
}

impl Default for PowerPanel {
    fn default() -> Self {
        Self::new()
    }
}

fn draw_action_glyph(pixmap: &mut Pixmap, action: PowerAction, cx: f32, cy: f32, color: Rgba) {
    match action {
        PowerAction::Lock => {
            if let Some(body) = rounded_rect(cx - 4.0, cy - 0.5, 8.0, 5.5, 1.5) {
                fill_path(pixmap, &body, color);
            }
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 2.3, cy - 0.5);
            pb.line_to(cx - 2.3, cy - 2.6);
            pb.cubic_to(cx - 2.3, cy - 5.2, cx + 2.3, cy - 5.2, cx + 2.3, cy - 2.6);
            pb.line_to(cx + 2.3, cy - 0.5);
            if let Some(shackle) = pb.finish() {
                stroke_path(pixmap, &shackle, 1.35, color);
            }
        }
        PowerAction::Suspend => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx + 1.0, cy - 4.5);
            pb.cubic_to(cx - 5.2, cy - 4.0, cx - 5.0, cy + 5.0, cx + 2.4, cy + 3.8);
            pb.cubic_to(cx - 1.6, cy + 3.4, cx - 1.6, cy - 2.2, cx + 1.0, cy - 4.5);
            pb.close();
            if let Some(moon) = pb.finish() {
                stroke_path(pixmap, &moon, 1.35, color);
            }
        }
        PowerAction::Logout => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx + 0.5, cy - 4.5);
            pb.line_to(cx - 4.0, cy - 4.5);
            pb.line_to(cx - 4.0, cy + 4.5);
            pb.line_to(cx + 0.5, cy + 4.5);
            pb.move_to(cx - 1.0, cy);
            pb.line_to(cx + 4.6, cy);
            pb.move_to(cx + 2.4, cy - 2.4);
            pb.line_to(cx + 4.6, cy);
            pb.line_to(cx + 2.4, cy + 2.4);
            if let Some(p) = pb.finish() {
                stroke_path(pixmap, &p, 1.35, color);
            }
        }
        PowerAction::Reboot => {
            let r = 4.2;
            let mut pb = PathBuilder::new();
            for i in 0..=16 {
                let a = (-40.0 + 270.0 * (i as f32 / 16.0)) * PI / 180.0;
                let px = cx + r * a.cos();
                let py = cy + r * a.sin();
                if i == 0 {
                    pb.move_to(px, py);
                } else {
                    pb.line_to(px, py);
                }
            }
            if let Some(arc) = pb.finish() {
                stroke_path(pixmap, &arc, 1.35, color);
            }
            let mut head = PathBuilder::new();
            head.move_to(cx + 1.4, cy - 4.7);
            head.line_to(cx + 3.4, cy - 2.7);
            head.line_to(cx + 1.1, cy - 2.0);
            if let Some(h) = head.finish() {
                stroke_path(pixmap, &h, 1.3, color);
            }
        }
        PowerAction::Shutdown => {
            draw_power_icon(pixmap, cx, cy, 0.82, color);
        }
    }
}
