//! Expandable clock & interactive month calendar dropdown card.

use std::fmt::Write as _;

use chrono::{Datelike, Local};
use tiny_skia::{PathBuilder, Pixmap};

use super::card::{
    draw_card_divider, draw_card_header, draw_card_shell, fill_path, layout_card, scale_alpha,
    stroke_path, CardSpring, HitRect, CARD_PAD_X, CARD_PAD_Y, HOVER_BG,
};
use super::text::TextRenderer;
use super::window::rounded_rect;
use crate::data::clock::{
    month_metrics, shift_month, weekday_headers, write_clock_time_fmt, write_date_long,
    write_month_year,
};
use crate::data::config::{AnimationsConfig, Colors};

const CARD_W: f32 = 248.0;
const CARD_H: f32 = 248.0;
const NAV_BTN: f32 = 20.0;
const CELL_H: f32 = 20.0;

pub struct ClockPanel {
    spring: CardSpring,
    anchor_right_x: f32,
    card_rect: Option<(f32, f32, f32, f32, f32)>,
    view_year: i32,
    view_month: u32,
    prev_btn: HitRect,
    next_btn: HitRect,
    hovered_nav: Option<i32>, // -1 prev, +1 next
    colors: Colors,
    anim_cfg: AnimationsConfig,
    buf_a: String,
    buf_b: String,
}

impl ClockPanel {
    pub fn new() -> Self {
        let today = Local::now().date_naive();
        Self {
            spring: CardSpring::new(),
            anchor_right_x: 1200.0,
            card_rect: None,
            view_year: today.year(),
            view_month: today.month(),
            prev_btn: HitRect::default(),
            next_btn: HitRect::default(),
            hovered_nav: None,
            colors: Colors::default(),
            anim_cfg: AnimationsConfig::default(),
            buf_a: String::with_capacity(48),
            buf_b: String::with_capacity(32),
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
        let open = self.spring.toggle(self.anim_cfg);
        if open {
            let today = Local::now().date_naive();
            self.view_year = today.year();
            self.view_month = today.month();
        }
        open
    }

    pub fn close(&mut self) -> bool {
        self.hovered_nav = None;
        self.spring.close(self.anim_cfg)
    }

    pub fn required_extra_height(&self) -> f32 {
        if self.is_visible() {
            super::card::CARD_GAP_Y + CARD_H + 8.0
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
            if self.prev_btn.w > 0.0 && self.prev_btn.contains(px, py) {
                Some(-1)
            } else if self.next_btn.w > 0.0 && self.next_btn.contains(px, py) {
                Some(1)
            } else {
                None
            }
        });
        if next != self.hovered_nav {
            self.hovered_nav = next;
            true
        } else {
            false
        }
    }

    pub fn click(&mut self, px: f32, py: f32) -> bool {
        if !self.contains(px, py) {
            return false;
        }
        if self.prev_btn.w > 0.0 && self.prev_btn.contains(px, py) {
            let (ny, nm) = shift_month(self.view_year, self.view_month, -1);
            self.view_year = ny;
            self.view_month = nm;
            return true;
        }
        if self.next_btn.w > 0.0 && self.next_btn.contains(px, py) {
            let (ny, nm) = shift_month(self.view_year, self.view_month, 1);
            self.view_year = ny;
            self.view_month = nm;
            return true;
        }
        false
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
        self.prev_btn = HitRect::default();
        self.next_btn = HitRect::default();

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
            CARD_H,
            exp,
            bottom_anchor,
        );
        self.card_rect = Some((x, y, w, h, super::card::CARD_RADIUS));
        draw_card_shell(pixmap, x, y, w, h, exp, &self.colors);

        let content_alpha = ((exp - 0.22) / 0.78).clamp(0.0, 1.0);
        if content_alpha <= 0.01 || h < 90.0 {
            return;
        }

        let lx = x + CARD_PAD_X;
        let rx = x + w - CARD_PAD_X;
        let inner_w = (rx - lx).max(100.0);
        let clip_l = lx.floor() as i32;
        let clip_r = rx.ceil() as i32;

        let div_y = draw_card_header(
            pixmap,
            text,
            if pt_br { "CALENDÁRIO" } else { "CALENDAR" },
            lx,
            y,
            inner_w,
            content_alpha,
            &self.colors,
            clip_l,
            clip_r,
        );

        let now = Local::now();
        let today = now.date_naive();

        // Live HH:MM:SS + full localized date.
        write_clock_time_fmt(&mut self.buf_a, true);
        text.draw_baseline_clipped(
            pixmap,
            &self.buf_a,
            lx,
            div_y + 23.0,
            21.0,
            scale_alpha(self.colors.accent, content_alpha),
            clip_l,
            clip_r,
        );
        write_date_long(today, pt_br, &mut self.buf_b);
        text.draw_baseline_clipped(
            pixmap,
            &self.buf_b,
            lx,
            div_y + 39.0,
            10.0,
            scale_alpha(self.colors.muted, content_alpha),
            clip_l,
            clip_r,
        );

        let div2_y = div_y + 49.0;
        draw_card_divider(pixmap, lx, div2_y, inner_w, content_alpha);

        // Month navigation row.
        let nav_y = div2_y + 7.0;
        write_month_year(self.view_year, self.view_month, pt_br, &mut self.buf_a);
        let nav_base = nav_y + text.centered_baseline(NAV_BTN, 10.8);
        text.draw_baseline_clipped(
            pixmap,
            &self.buf_a,
            lx,
            nav_base,
            10.8,
            scale_alpha(self.colors.text, content_alpha),
            clip_l,
            clip_r,
        );

        let next_rect = HitRect::new(rx - NAV_BTN, nav_y, NAV_BTN, NAV_BTN);
        let prev_rect = HitRect::new(next_rect.x - NAV_BTN - 3.0, nav_y, NAV_BTN, NAV_BTN);
        self.prev_btn = prev_rect;
        self.next_btn = next_rect;

        draw_nav_button(
            pixmap,
            prev_rect,
            false,
            self.hovered_nav == Some(-1),
            content_alpha,
            &self.colors,
        );
        draw_nav_button(
            pixmap,
            next_rect,
            true,
            self.hovered_nav == Some(1),
            content_alpha,
            &self.colors,
        );

        // Weekday headers + day cells.
        let col_w = inner_w / 7.0;
        let wd_y = nav_y + NAV_BTN + 12.0;
        for (col, wd) in weekday_headers(pt_br).iter().enumerate() {
            let tw = text.measure(wd, 9.0);
            let tx = lx + col as f32 * col_w + (col_w - tw) * 0.5;
            text.draw_baseline_clipped(
                pixmap,
                wd,
                tx,
                wd_y,
                9.0,
                scale_alpha(self.colors.muted, content_alpha * 0.85),
                clip_l,
                clip_r,
            );
        }

        let (start_wd, days) = month_metrics(self.view_year, self.view_month);
        let is_current_month =
            today.year() == self.view_year && today.month() == self.view_month;
        let grid_top = wd_y + 6.0;
        let max_bottom = y + h - CARD_PAD_Y + 4.0;
        let contrast = self.colors.contrast_on_accent();

        for day in 1..=days {
            let idx = start_wd + (day - 1);
            let col = (idx % 7) as f32;
            let row = (idx / 7) as f32;
            let cy = grid_top + row * CELL_H;
            if cy + CELL_H > max_bottom {
                break;
            }
            let cx = lx + col * col_w;
            let is_today = is_current_month && day == today.day();
            if is_today {
                let badge = 18.0;
                if let Some(bg) = rounded_rect(
                    cx + (col_w - badge) * 0.5,
                    cy + (CELL_H - badge) * 0.5,
                    badge,
                    badge,
                    badge * 0.5,
                ) {
                    fill_path(pixmap, &bg, scale_alpha(self.colors.accent, content_alpha));
                }
            }
            self.buf_a.clear();
            let _ = write!(self.buf_a, "{day}");
            let tw = text.measure(&self.buf_a, 9.6);
            let tx = cx + (col_w - tw) * 0.5;
            let ty = cy + text.centered_baseline(CELL_H, 9.6);
            let color = if is_today {
                contrast
            } else {
                self.colors.text
            };
            text.draw_baseline_clipped(
                pixmap,
                &self.buf_a,
                tx,
                ty,
                9.6,
                scale_alpha(color, content_alpha),
                clip_l,
                clip_r,
            );
        }
    }
}

impl Default for ClockPanel {
    fn default() -> Self {
        Self::new()
    }
}

fn draw_nav_button(
    pixmap: &mut Pixmap,
    rect: HitRect,
    is_next: bool,
    hovered: bool,
    alpha: f32,
    colors: &Colors,
) {
    if hovered {
        if let Some(bg) = rounded_rect(rect.x, rect.y, rect.w, rect.h, 6.0) {
            fill_path(pixmap, &bg, scale_alpha(HOVER_BG, alpha));
        }
    }
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let dir = if is_next { 1.0 } else { -1.0 };
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 2.0 * dir, cy - 3.6);
    pb.line_to(cx + 2.2 * dir, cy);
    pb.line_to(cx - 2.0 * dir, cy + 3.6);
    if let Some(path) = pb.finish() {
        stroke_path(pixmap, &path, 1.4, scale_alpha(colors.text, alpha * 0.85));
    }
}
