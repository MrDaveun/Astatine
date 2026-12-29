//! Magnifying-glass search icon and expandable program launcher dropdown card.

use std::fmt::Write as _;

use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

use super::card::{
    draw_card_header, draw_card_shell, fill_path, layout_card, scale_alpha, stroke_path,
    CardSpring, HitRect, CARD_PAD_X, CARD_PAD_Y, HOVER_BG,
};
use super::text::TextRenderer;
use super::window::rounded_rect;
use crate::data::apps::{
    self, AppEntry, KEY_BACKSPACE, KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_KPENTER, KEY_TAB, KEY_UP,
};
use crate::data::config::{AnimationsConfig, Colors, Rgba};

pub const ICON_WIDTH: f32 = 14.0;

const CARD_W: f32 = 310.0;
const SEARCH_BOX_H: f32 = 28.0;
const ROW_H: f32 = 36.0;
const ROW_GAP: f32 = 3.0;
const MAX_VISIBLE: usize = 6;
const FOOTER_H: f32 = 20.0;

/// Outcome returned when handling a keyboard press inside the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherKeyOutcome {
    Ignored,
    Redraw,
    Closed,
    Launch(AppEntry),
}

/// Draws a crisp magnifying-glass search icon centered at `(cx, cy)`.
pub fn draw_search_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, scale: f32, color: Rgba) {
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

    if let Some(lens) = PathBuilder::from_circle(-1.4, -1.4, 4.2) {
        pixmap.stroke_path(&lens, &paint, &stroke, ts, None);
    }
    let mut handle = PathBuilder::new();
    handle.move_to(1.8, 1.8);
    handle.line_to(5.4, 5.4);
    if let Some(line) = handle.finish() {
        pixmap.stroke_path(&line, &paint, &stroke, ts, None);
    }
}

/// Interactive program search & launcher dropdown card.
pub struct LauncherPanel {
    spring: CardSpring,
    anchor_x: f32,
    card_rect: Option<(f32, f32, f32, f32, f32)>,
    apps: Vec<AppEntry>,
    matches: Vec<usize>,
    row_hits: Vec<HitRect>,
    query: String,
    selected: usize,
    colors: Colors,
    anim_cfg: AnimationsConfig,
    count_buf: String,
    fit_buf: String,
}

impl LauncherPanel {
    pub fn new() -> Self {
        Self {
            spring: CardSpring::new(),
            anchor_x: 50.0,
            card_rect: None,
            apps: Vec::new(),
            matches: Vec::new(),
            row_hits: Vec::with_capacity(MAX_VISIBLE),
            query: String::with_capacity(32),
            selected: 0,
            colors: Colors::default(),
            anim_cfg: AnimationsConfig::default(),
            count_buf: String::with_capacity(12),
            fit_buf: String::new(),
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

    pub fn set_anchor_x(&mut self, x: f32) {
        self.anchor_x = x;
    }

    pub fn is_open(&self) -> bool {
        self.spring.open
    }

    pub fn is_visible(&self) -> bool {
        self.spring.is_visible()
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn toggle(&mut self) -> bool {
        let open = self.spring.toggle(self.anim_cfg);
        if open {
            self.apps = apps::load_apps();
            self.query.clear();
            self.selected = 0;
            self.refilter();
        }
        open
    }

    pub fn close(&mut self) -> bool {
        self.spring.close(self.anim_cfg)
    }

    fn refilter(&mut self) {
        self.matches = apps::filter_apps(&self.apps, &self.query, MAX_VISIBLE);
        if self.matches.is_empty() {
            self.selected = 0;
        } else if self.selected >= self.matches.len() {
            self.selected = self.matches.len() - 1;
        }
    }

    pub fn handle_key(&mut self, keycode: u32, shifted: bool) -> LauncherKeyOutcome {
        if !self.is_open() {
            return LauncherKeyOutcome::Ignored;
        }
        match keycode {
            KEY_ESC => {
                self.close();
                LauncherKeyOutcome::Closed
            }
            KEY_BACKSPACE => {
                if self.query.pop().is_some() {
                    self.selected = 0;
                    self.refilter();
                    LauncherKeyOutcome::Redraw
                } else {
                    LauncherKeyOutcome::Ignored
                }
            }
            KEY_UP => {
                if !self.matches.is_empty() {
                    self.selected = if self.selected == 0 {
                        self.matches.len() - 1
                    } else {
                        self.selected - 1
                    };
                    LauncherKeyOutcome::Redraw
                } else {
                    LauncherKeyOutcome::Ignored
                }
            }
            KEY_DOWN | KEY_TAB => {
                if !self.matches.is_empty() {
                    self.selected = (self.selected + 1) % self.matches.len();
                    LauncherKeyOutcome::Redraw
                } else {
                    LauncherKeyOutcome::Ignored
                }
            }
            KEY_ENTER | KEY_KPENTER => {
                if let Some(&idx) = self.matches.get(self.selected) {
                    let app = self.apps[idx].clone();
                    self.close();
                    LauncherKeyOutcome::Launch(app)
                } else {
                    LauncherKeyOutcome::Ignored
                }
            }
            _ => {
                if let Some(ch) = apps::evdev_key_to_char(keycode, shifted) {
                    if self.query.len() < 48 {
                        self.query.push(ch);
                        self.selected = 0;
                        self.refilter();
                        return LauncherKeyOutcome::Redraw;
                    }
                }
                LauncherKeyOutcome::Ignored
            }
        }
    }

    pub fn card_height(&self) -> f32 {
        let rows = self.matches.len().max(1) as f32;
        36.0 + SEARCH_BOX_H + 10.0 + rows * ROW_H + (rows - 1.0).max(0.0) * ROW_GAP + FOOTER_H + CARD_PAD_Y
    }

    pub fn required_extra_height(&self) -> f32 {
        if self.is_visible() {
            // Reserve room for full 6-row card so typing never jitters the surface height.
            let max_rows = MAX_VISIBLE as f32;
            let max_h = 36.0
                + SEARCH_BOX_H
                + 10.0
                + max_rows * ROW_H
                + (max_rows - 1.0) * ROW_GAP
                + FOOTER_H
                + CARD_PAD_Y;
            super::card::CARD_GAP_Y + max_h + 8.0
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
        let Some((px, py)) = pos else {
            return false;
        };
        if !self.contains(px, py) {
            return false;
        }
        if let Some(idx) = self.row_hits.iter().position(|r| r.contains(px, py)) {
            if idx != self.selected {
                self.selected = idx;
                return true;
            }
        }
        false
    }

    pub fn click(&mut self, px: f32, py: f32) -> Option<AppEntry> {
        if !self.contains(px, py) {
            return None;
        }
        let row_idx = self.row_hits.iter().position(|r| r.contains(px, py))?;
        let &app_idx = self.matches.get(row_idx)?;
        let app = self.apps[app_idx].clone();
        self.close();
        Some(app)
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
        elapsed: f32,
        bar_w: f32,
        bar_y: f32,
        bar_h: f32,
        bottom_anchor: bool,
        pt_br: bool,
    ) {
        self.row_hits.clear();
        let exp = self.spring.value.clamp(0.0, 1.0);
        if exp <= 0.01 {
            self.card_rect = None;
            return;
        }

        let (x, y, w, h) = layout_card(
            self.anchor_x,
            false,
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
        if content_alpha <= 0.01 || h < 70.0 {
            return;
        }

        let lx = x + CARD_PAD_X;
        let rx = x + w - CARD_PAD_X;
        let inner_w = (rx - lx).max(80.0);
        let clip_l = lx.floor() as i32;
        let clip_r = rx.ceil() as i32;

        let header = if pt_br { "PROGRAMAS" } else { "APPS" };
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

        self.count_buf.clear();
        let _ = write!(self.count_buf, "{}", self.apps.len());
        let cw = text.measure(&self.count_buf, 9.0);
        text.draw_baseline_clipped(
            pixmap,
            &self.count_buf,
            rx - cw,
            y + CARD_PAD_Y + 4.5 + 9.0 * 0.34,
            9.0,
            scale_alpha(self.colors.muted, content_alpha),
            clip_l,
            clip_r,
        );

        // Search input box.
        let box_y = div_y + 8.0;
        if let Some(input_bg) = rounded_rect(lx, box_y, inner_w, SEARCH_BOX_H, 8.0) {
            fill_path(pixmap, &input_bg, scale_alpha((255, 255, 255, 16), content_alpha));
            stroke_path(
                pixmap,
                &input_bg,
                1.0,
                scale_alpha(self.colors.accent_border(), content_alpha),
            );
        }
        draw_search_icon(
            pixmap,
            lx + 13.0,
            box_y + SEARCH_BOX_H * 0.5,
            0.78,
            scale_alpha(self.colors.accent, content_alpha),
        );

        let text_x = lx + 26.0;
        let text_base = box_y + text.centered_baseline(SEARCH_BOX_H, 11.2);
        let q_clip_r = (rx - 8.0).ceil() as i32;
        if self.query.is_empty() {
            let ph = if pt_br {
                "Buscar programas..."
            } else {
                "Search apps..."
            };
            text.draw_baseline_clipped(
                pixmap,
                ph,
                text_x,
                text_base,
                11.0,
                scale_alpha(self.colors.muted, content_alpha * 0.78),
                text_x.floor() as i32,
                q_clip_r,
            );
        } else {
            text.draw_baseline_clipped(
                pixmap,
                &self.query,
                text_x,
                text_base,
                11.2,
                scale_alpha(self.colors.text, content_alpha),
                text_x.floor() as i32,
                q_clip_r,
            );
        }

        // Subtle blinking caret.
        if (elapsed * 2.0) as u32 % 2 == 0 {
            let qw = if self.query.is_empty() {
                0.0
            } else {
                text.measure(&self.query, 11.2)
            };
            let cx = (text_x + qw + 1.0).min(rx - 8.0);
            if let Some(caret) = rounded_rect(cx, box_y + 7.0, 1.4, SEARCH_BOX_H - 14.0, 0.7) {
                fill_path(pixmap, &caret, scale_alpha(self.colors.accent, content_alpha));
            }
        }

        // Results list.
        let mut ry = box_y + SEARCH_BOX_H + 8.0;
        let max_bottom = y + h - FOOTER_H - 2.0;
        if self.matches.is_empty() {
            let empty_msg = if pt_br {
                "Nenhum programa encontrado"
            } else {
                "No apps found"
            };
            let ey = ry + text.centered_baseline(ROW_H, 10.6);
            text.draw_baseline_clipped(
                pixmap,
                empty_msg,
                lx + 8.0,
                ey,
                10.6,
                scale_alpha(self.colors.muted, content_alpha),
                clip_l,
                clip_r,
            );
        } else {
            for (row_i, &app_idx) in self.matches.iter().enumerate() {
                if ry + ROW_H > max_bottom + 4.0 {
                    break;
                }
                let rect = HitRect::new(lx, ry, inner_w, ROW_H);
                self.row_hits.push(rect);

                let selected = row_i == self.selected;
                if selected {
                    if let Some(bg) = rounded_rect(rect.x, rect.y, rect.w, rect.h, 8.0) {
                        fill_path(pixmap, &bg, scale_alpha(HOVER_BG, content_alpha * 1.15));
                        stroke_path(
                            pixmap,
                            &bg,
                            1.0,
                            scale_alpha(self.colors.accent_border(), content_alpha * 0.9),
                        );
                    }
                    if let Some(bar) = rounded_rect(rect.x + 3.0, rect.y + 8.0, 2.5, ROW_H - 16.0, 1.25) {
                        fill_path(pixmap, &bar, scale_alpha(self.colors.accent, content_alpha));
                    }
                }

                let app = &self.apps[app_idx];
                let label_x = rect.x + 11.0;
                let max_text_w = (rect.w - 20.0).max(40.0);
                let sub = if !app.comment.is_empty() {
                    app.comment.as_str()
                } else {
                    app.exec.as_str()
                };

                let name_str = fit_text(text, &app.name, 11.0, max_text_w, &mut self.fit_buf);
                text.draw_baseline_clipped(
                    pixmap,
                    name_str,
                    label_x,
                    rect.y + 15.0,
                    11.0,
                    scale_alpha(self.colors.text, content_alpha),
                    label_x.floor() as i32,
                    (rx - 6.0).ceil() as i32,
                );
                let sub_str = fit_text(text, sub, 9.0, max_text_w, &mut self.fit_buf);
                text.draw_baseline_clipped(
                    pixmap,
                    sub_str,
                    label_x,
                    rect.y + 28.0,
                    9.0,
                    scale_alpha(self.colors.muted, content_alpha * 0.88),
                    label_x.floor() as i32,
                    (rx - 6.0).ceil() as i32,
                );

                ry += ROW_H + ROW_GAP;
            }
        }

        // Subtle footer shortcut hint.
        let hint = "↑↓  Enter  Esc";
        let hw = text.measure(hint, 8.8);
        text.draw_baseline_clipped(
            pixmap,
            hint,
            rx - hw,
            y + h - 8.5,
            8.8,
            scale_alpha(self.colors.muted, content_alpha * 0.65),
            clip_l,
            clip_r,
        );
    }
}

impl Default for LauncherPanel {
    fn default() -> Self {
        Self::new()
    }
}

fn fit_text<'a>(
    text: &mut TextRenderer,
    raw: &str,
    size: f32,
    max_w: f32,
    buf: &'a mut String,
) -> &'a str {
    buf.clear();
    if text.measure(raw, size) <= max_w {
        buf.push_str(raw);
        return buf.as_str();
    }
    let ellipsis = '…';
    let ell_w = text.measure("…", size);
    let budget = (max_w - ell_w).max(0.0);
    let mut acc = 0.0;
    for ch in raw.chars() {
        let mut tmp = [0u8; 4];
        let s = ch.encode_utf8(&mut tmp);
        let cw = text.measure(s, size);
        if acc + cw > budget {
            break;
        }
        buf.push(ch);
        acc += cw;
    }
    buf.push(ellipsis);
    buf.as_str()
}
