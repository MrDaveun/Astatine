//! Expandable CPU & RAM details dropdown card anchored beneath the `[CPU | RAM]` pill.
//!
//! Uses a critically-damped spring matching [`super::island::Island`] and keeps
//! zero per-frame heap allocations via reusable formatting scratch buffers and
//! fixed-size history ring buffers.

use std::fmt::Write as _;

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use super::text::TextRenderer;
use super::window::rounded_rect;
use crate::data::config::{AnimationsConfig, Colors};
use crate::data::cpu::CpuDetails;
use crate::data::ram::{fmt_kib_into, RamDetails};

const HISTORY_LEN: usize = 24;

const CARD_W: f32 = 292.0;
const CARD_PAD_X: f32 = 14.0;
const CARD_PAD_Y: f32 = 11.0;
const CARD_GAP_Y: f32 = 5.0;
const CARD_RADIUS: f32 = 14.0;
const EXPAND_SPRING_OMEGA: f32 = 14.5;

const SPARK_H: f32 = 24.0;
const CORE_BARS_H: f32 = 15.0;
const RAM_BAR_H: f32 = 6.0;
const SWAP_BAR_H: f32 = 3.5;

const HEADER_SIZE: f32 = 9.4;
const SECTION_LABEL_SIZE: f32 = 10.6;
const HERO_PCT_SIZE: f32 = 12.8;
const META_SIZE: f32 = 9.4;
const SMALL_META_SIZE: f32 = 9.0;

const BORDER_SHEEN: (u8, u8, u8, u8) = (255, 255, 255, 24);
const DIVIDER_COLOR: (u8, u8, u8, u8) = (255, 255, 255, 28);
const TRACK_BG: (u8, u8, u8, u8) = (255, 255, 255, 24);

/// State, ring-buffer history, spring animation, and renderer for the CPU/RAM details card.
pub struct MetricsPanel {
    open: bool,
    expand_t: f32,
    expand_vel: f32,
    anchor_x: f32,
    card_rect: Option<(f32, f32, f32, f32, f32)>,
    cpu: CpuDetails,
    ram: RamDetails,
    cpu_history: [f32; HISTORY_LEN],
    hist_len: usize,
    hist_head: usize,
    colors: Colors,
    anim_cfg: AnimationsConfig,
    // Reusable scratch strings to avoid per-frame allocations.
    buf_a: String,
    buf_b: String,
}

impl MetricsPanel {
    pub fn new() -> Self {
        Self {
            open: false,
            expand_t: 0.0,
            expand_vel: 0.0,
            anchor_x: 50.0,
            card_rect: None,
            cpu: CpuDetails::default(),
            ram: RamDetails::default(),
            cpu_history: [0.0; HISTORY_LEN],
            hist_len: 0,
            hist_head: 0,
            colors: Colors::default(),
            anim_cfg: AnimationsConfig::default(),
            buf_a: String::with_capacity(48),
            buf_b: String::with_capacity(48),
        }
    }

    pub fn set_colors(&mut self, colors: Colors) {
        self.colors = colors;
    }

    pub fn set_animations(&mut self, anim_cfg: AnimationsConfig) {
        self.anim_cfg = anim_cfg;
        if !anim_cfg.enabled {
            self.expand_t = if self.open { 1.0 } else { 0.0 };
            self.expand_vel = 0.0;
        }
    }

    pub fn set_anchor_x(&mut self, x: f32) {
        self.anchor_x = x;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_visible(&self) -> bool {
        self.open || self.expand_t > 0.008
    }

    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        if !self.anim_cfg.enabled {
            self.expand_t = if self.open { 1.0 } else { 0.0 };
            self.expand_vel = 0.0;
        }
        self.open
    }

    pub fn close(&mut self) -> bool {
        if !self.open {
            return false;
        }
        self.open = false;
        if !self.anim_cfg.enabled {
            self.expand_t = 0.0;
            self.expand_vel = 0.0;
        }
        true
    }

    /// Records the latest total CPU usage into the sparkline ring buffer (tiny constant RAM).
    pub fn push_cpu_sample(&mut self, pct: f32) {
        let clamped = pct.clamp(0.0, 100.0);
        self.cpu_history[self.hist_head] = clamped;
        self.hist_head = (self.hist_head + 1) % HISTORY_LEN;
        if self.hist_len < HISTORY_LEN {
            self.hist_len += 1;
        }
        self.cpu.total_percent = clamped;
    }

    pub fn cpu_details_mut(&mut self) -> &mut CpuDetails {
        &mut self.cpu
    }

    pub fn set_ram_details(&mut self, ram: RamDetails) {
        self.ram = ram;
    }

    pub fn card_height(&self) -> f32 {
        let cores_h = if self.cpu.cores.is_empty() {
            0.0
        } else {
            5.0 + CORE_BARS_H
        };
        let swap_h = if self.ram.swap_total_kib > 0 {
            21.0
        } else {
            15.0
        };
        // Header (29) + CPU title/spark/cores + divider + RAM title/bar/meta + swap + bottom pad.
        29.0 + 26.5 + SPARK_H + cores_h + 18.0 + 36.0 + swap_h + CARD_PAD_Y
    }

    pub fn required_surface_height(&self, base_bar_h: u32) -> u32 {
        if self.is_visible() {
            (base_bar_h as f32 + CARD_GAP_Y + self.card_height() + 8.0).ceil() as u32
        } else {
            base_bar_h
        }
    }

    pub fn expanded_rect(&self) -> Option<(f32, f32, f32, f32, f32)> {
        if self.expand_t <= 0.01 {
            return None;
        }
        self.card_rect
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        if self.expand_t <= 0.02 {
            return false;
        }
        self.card_rect
            .is_some_and(|(x, y, w, h, _)| px >= x && px <= x + w && py >= y && py <= y + h)
    }

    pub fn advance(&mut self, dt_secs: f32) {
        if !self.anim_cfg.enabled {
            self.expand_t = if self.open { 1.0 } else { 0.0 };
            self.expand_vel = 0.0;
            return;
        }
        let target = if self.open { 1.0 } else { 0.0 };
        let disp = self.expand_t - target;
        if disp.abs() < 0.0015 && self.expand_vel.abs() < 0.005 {
            self.expand_t = target;
            self.expand_vel = 0.0;
            return;
        }
        let speed = self.anim_cfg.speed.clamp(0.25, 3.0);
        let dt = dt_secs.clamp(0.0, 0.1) * speed;
        let omega = EXPAND_SPRING_OMEGA;
        let exp_term = (-omega * dt).exp();
        let temp = (self.expand_vel + omega * disp) * dt;
        self.expand_vel = (self.expand_vel - omega * temp) * exp_term;
        self.expand_t = (target + (disp + temp) * exp_term).clamp(0.0, 1.0);
    }

    pub fn is_animating(&self) -> bool {
        if !self.anim_cfg.enabled {
            return false;
        }
        let target = if self.open { 1.0 } else { 0.0 };
        (self.expand_t - target).abs() >= 0.0015 || self.expand_vel.abs() >= 0.005
    }

    /// Draws the floating CPU & RAM details card below the compact bar.
    pub fn draw(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        bar_w: f32,
        bar_h: f32,
    ) {
        self.draw_at(pixmap, text, bar_w, 0.0, bar_h, false);
    }

    /// Draws the floating CPU & RAM details card anchored below a top bar
    /// or above a bottom bar.
    pub fn draw_at(
        &mut self,
        pixmap: &mut Pixmap,
        text: &mut TextRenderer,
        bar_w: f32,
        bar_y: f32,
        bar_h: f32,
        bottom_anchor: bool,
    ) {
        let exp = self.expand_t.clamp(0.0, 1.0);
        if exp <= 0.01 {
            self.card_rect = None;
            return;
        }

        let card_w = CARD_W.min((bar_w - 20.0).max(180.0));
        let full_h = self.card_height();
        let max_h = if bottom_anchor {
            (bar_y - 4.0).max(20.0)
        } else {
            (pixmap.height() as f32 - (bar_y + bar_h) - 4.0).max(20.0)
        };
        let card_h = (full_h * (0.28 + 0.72 * exp)).min(max_h);
        let slide = (1.0 - exp) * 6.0;
        let x = self.anchor_x.clamp(8.0, (bar_w - card_w - 8.0).max(8.0));
        let y = if bottom_anchor {
            bar_y - CARD_GAP_Y - card_h + slide
        } else {
            bar_y + bar_h + CARD_GAP_Y - slide
        };

        self.card_rect = Some((x, y, card_w, card_h, CARD_RADIUS));

        // Soft drop shadow beneath the card.
        let shadow_alpha = (exp * 96.0).round().clamp(0.0, 255.0) as u8;
        if let Some(shadow) = rounded_rect(x + 1.5, y + 3.0 * exp, card_w - 3.0, card_h, CARD_RADIUS)
        {
            fill_path(pixmap, &shadow, (0, 0, 0, shadow_alpha));
        }

        // Translucent dark card surface + accent-tinted border.
        let card_bg = scale_alpha(
            (
                self.colors.pill.0.min(26),
                self.colors.pill.1.min(26),
                self.colors.pill.2.min(32),
                244,
            ),
            exp.clamp(0.0, 1.0),
        );
        let border = scale_alpha((255, 255, 255, 38), exp);
        if let Some(path) = rounded_rect(x, y, card_w, card_h, CARD_RADIUS) {
            fill_path(pixmap, &path, card_bg);
            stroke_path(pixmap, &path, 1.0, border);
        }
        if exp > 0.2 {
            if let Some(inner) = rounded_rect(
                x + 1.0,
                y + 1.0,
                (card_w - 2.0).max(1.0),
                (card_h - 2.0).max(1.0),
                (CARD_RADIUS - 1.0).max(1.0),
            ) {
                stroke_path(pixmap, &inner, 1.0, scale_alpha(BORDER_SHEEN, exp));
            }
        }

        let content_alpha = ((exp - 0.22) / 0.78).clamp(0.0, 1.0);
        if content_alpha <= 0.01 || card_h < 60.0 {
            return;
        }

        let lx = x + CARD_PAD_X;
        let rx = x + card_w - CARD_PAD_X;
        let inner_w = (rx - lx).max(60.0);
        let clip_l = lx.floor() as i32;
        let clip_r = rx.ceil() as i32;

        // ---- Header row ----
        let dot_cy = y + CARD_PAD_Y + 4.5;
        if let Some(dot) = PathBuilder::from_circle(lx + 2.5, dot_cy, 2.5) {
            fill_path(pixmap, &dot, scale_alpha(self.colors.accent, content_alpha));
        }
        text.draw_baseline_clipped(
            pixmap,
            "SYSTEM",
            lx + 9.0,
            dot_cy + HEADER_SIZE * 0.34,
            HEADER_SIZE,
            scale_alpha(self.colors.text, content_alpha * 0.92),
            clip_l,
            clip_r,
        );

        let [l1, l5, l15] = self.cpu.load_avg;
        if l1 > 0.0 || l5 > 0.0 || l15 > 0.0 {
            self.buf_a.clear();
            let _ = write!(self.buf_a, "load {l1:.2} · {l5:.2} · {l15:.2}");
            let lw = text.measure(&self.buf_a, SMALL_META_SIZE);
            text.draw_baseline_clipped(
                pixmap,
                &self.buf_a,
                rx - lw,
                dot_cy + SMALL_META_SIZE * 0.34,
                SMALL_META_SIZE,
                scale_alpha(self.colors.muted, content_alpha),
                clip_l,
                clip_r,
            );
        }

        let div1_y = y + 28.0;
        draw_divider(pixmap, lx, div1_y, inner_w, content_alpha);

        // ---- CPU section ----
        let cpu_row_base = div1_y + 18.0;
        let cpu_label_w = text.measure("CPU", SECTION_LABEL_SIZE);
        text.draw_baseline_clipped(
            pixmap,
            "CPU",
            lx,
            cpu_row_base,
            SECTION_LABEL_SIZE,
            scale_alpha(self.colors.accent, content_alpha),
            clip_l,
            clip_r,
        );

        let cpu_pct = self.cpu.total_percent.clamp(0.0, 100.0);
        self.buf_a.clear();
        let _ = write!(self.buf_a, "{}%", cpu_pct.round() as u32);
        let pct_x = lx + cpu_label_w + 6.0;
        let pct_w = text.measure(&self.buf_a, HERO_PCT_SIZE);
        text.draw_baseline_clipped(
            pixmap,
            &self.buf_a,
            pct_x,
            cpu_row_base,
            HERO_PCT_SIZE,
            scale_alpha(
                if cpu_pct >= 90.0 { self.colors.danger } else { self.colors.text },
                content_alpha,
            ),
            clip_l,
            clip_r,
        );

        if !self.cpu.cores.is_empty() {
            self.buf_a.clear();
            let _ = write!(self.buf_a, "· {}c", self.cpu.cores.len());
            text.draw_baseline_clipped(
                pixmap,
                &self.buf_a,
                pct_x + pct_w + 5.0,
                cpu_row_base - 0.5,
                SMALL_META_SIZE,
                scale_alpha(self.colors.muted, content_alpha * 0.85),
                clip_l,
                clip_r,
            );
        }

        // Right-aligned CPU frequency & temperature.
        self.buf_a.clear();
        let mut temp_hot = false;
        if let Some(freq) = self.cpu.freq_ghz {
            let _ = write!(self.buf_a, "{freq:.2} GHz");
        }
        if let Some(temp) = self.cpu.temp_c {
            if !self.buf_a.is_empty() {
                self.buf_a.push_str(" · ");
            }
            let _ = write!(self.buf_a, "{}°C", temp.round() as i32);
            temp_hot = temp >= 85.0;
        }
        if !self.buf_a.is_empty() {
            let mw = text.measure(&self.buf_a, META_SIZE);
            text.draw_baseline_clipped(
                pixmap,
                &self.buf_a,
                rx - mw,
                cpu_row_base - 0.5,
                META_SIZE,
                scale_alpha(
                    if temp_hot { self.colors.danger } else { self.colors.muted },
                    content_alpha,
                ),
                clip_l,
                clip_r,
            );
        }

        // Sparkline box (last 24 CPU samples).
        let spark_y = cpu_row_base + 7.5;
        self.draw_sparkline(pixmap, lx, spark_y, inner_w, SPARK_H, content_alpha);

        // Per-core mini bar strip.
        let mut cursor_y = spark_y + SPARK_H;
        if !self.cpu.cores.is_empty() {
            cursor_y += 5.0;
            self.draw_core_bars(pixmap, lx, cursor_y, inner_w, CORE_BARS_H, content_alpha);
            cursor_y += CORE_BARS_H;
        }

        // ---- Divider between CPU and RAM ----
        let div2_y = cursor_y + 9.0;
        draw_divider(pixmap, lx, div2_y, inner_w, content_alpha);

        // ---- RAM section ----
        let ram_row_base = div2_y + 18.0;
        let ram_label_w = text.measure("RAM", SECTION_LABEL_SIZE);
        text.draw_baseline_clipped(
            pixmap,
            "RAM",
            lx,
            ram_row_base,
            SECTION_LABEL_SIZE,
            scale_alpha(self.colors.accent, content_alpha),
            clip_l,
            clip_r,
        );

        let ram_pct = self.ram.percent();
        self.buf_a.clear();
        let _ = write!(self.buf_a, "{}%", ram_pct.round() as u32);
        text.draw_baseline_clipped(
            pixmap,
            &self.buf_a,
            lx + ram_label_w + 6.0,
            ram_row_base,
            HERO_PCT_SIZE,
            scale_alpha(
                if ram_pct >= 90.0 { self.colors.danger } else { self.colors.text },
                content_alpha,
            ),
            clip_l,
            clip_r,
        );

        // Right-aligned used / total GiB.
        self.buf_a.clear();
        fmt_kib_into(self.ram.used_kib, &mut self.buf_a);
        self.buf_a.push_str(" / ");
        fmt_kib_into(self.ram.total_kib, &mut self.buf_a);
        let ram_val_w = text.measure(&self.buf_a, META_SIZE);
        text.draw_baseline_clipped(
            pixmap,
            &self.buf_a,
            rx - ram_val_w,
            ram_row_base - 0.5,
            META_SIZE,
            scale_alpha(self.colors.muted, content_alpha),
            clip_l,
            clip_r,
        );

        // Segmented RAM bar: Used (accent/danger) + Cache (accent 30%).
        let ram_bar_y = ram_row_base + 7.5;
        let ram_bar_r = RAM_BAR_H * 0.5;
        if let Some(track) = rounded_rect(lx, ram_bar_y, inner_w, RAM_BAR_H, ram_bar_r) {
            fill_path(pixmap, &track, scale_alpha(TRACK_BG, content_alpha));
        }
        let used_frac = (ram_pct / 100.0).clamp(0.0, 1.0);
        let cache_frac = (self.ram.cache_percent() / 100.0).clamp(0.0, (1.0 - used_frac).max(0.0));
        let used_w = inner_w * used_frac;
        let cache_w = inner_w * cache_frac;
        if cache_w >= 1.5 {
            let cx = (lx + used_w - ram_bar_r).max(lx);
            let cw = (lx + used_w + cache_w - cx).min(lx + inner_w - cx);
            if cw >= 1.5 {
                if let Some(seg) = rounded_rect(cx, ram_bar_y, cw, RAM_BAR_H, ram_bar_r) {
                    fill_path(pixmap, &seg, scale_alpha(self.colors.accent, content_alpha * 0.30));
                }
            }
        }
        if used_w >= 1.5 {
            let fill_color = if ram_pct >= 90.0 {
                self.colors.danger
            } else {
                self.colors.accent
            };
            if let Some(seg) = rounded_rect(lx, ram_bar_y, used_w.min(inner_w), RAM_BAR_H, ram_bar_r)
            {
                fill_path(pixmap, &seg, scale_alpha(fill_color, content_alpha));
            }
        }

        // Compact RAM breakdown row: Avail / Cache / Buf.
        let meta_y = ram_bar_y + RAM_BAR_H + 12.5;
        self.buf_a.clear();
        self.buf_a.push_str("Avail ");
        fmt_kib_into(self.ram.available_kib, &mut self.buf_a);
        self.buf_a.push_str(" · Cache ");
        fmt_kib_into(self.ram.cached_kib, &mut self.buf_a);
        self.buf_a.push_str(" · Buf ");
        fmt_kib_into(self.ram.buffers_kib, &mut self.buf_a);
        text.draw_baseline_clipped(
            pixmap,
            &self.buf_a,
            lx,
            meta_y,
            SMALL_META_SIZE,
            scale_alpha(self.colors.muted, content_alpha * 0.92),
            clip_l,
            clip_r,
        );

        // Swap row.
        let swap_base = meta_y + 15.0;
        text.draw_baseline_clipped(
            pixmap,
            "SWAP",
            lx,
            swap_base,
            SMALL_META_SIZE,
            scale_alpha(self.colors.muted, content_alpha * 0.85),
            clip_l,
            clip_r,
        );

        if self.ram.swap_total_kib > 0 {
            self.buf_b.clear();
            fmt_kib_into(self.ram.swap_used_kib, &mut self.buf_b);
            self.buf_b.push_str(" / ");
            fmt_kib_into(self.ram.swap_total_kib, &mut self.buf_b);
            let sw = text.measure(&self.buf_b, SMALL_META_SIZE);
            text.draw_baseline_clipped(
                pixmap,
                &self.buf_b,
                rx - sw,
                swap_base,
                SMALL_META_SIZE,
                scale_alpha(self.colors.muted, content_alpha),
                clip_l,
                clip_r,
            );

            let sb_y = swap_base + 4.5;
            let sb_r = SWAP_BAR_H * 0.5;
            if let Some(track) = rounded_rect(lx, sb_y, inner_w, SWAP_BAR_H, sb_r) {
                fill_path(pixmap, &track, scale_alpha(TRACK_BG, content_alpha));
            }
            let sw_frac = (self.ram.swap_percent() / 100.0).clamp(0.0, 1.0);
            let sw_fill_w = inner_w * sw_frac;
            if sw_fill_w >= 1.5 {
                let sw_color = if sw_frac >= 0.85 {
                    self.colors.danger
                } else {
                    self.colors.accent
                };
                if let Some(seg) = rounded_rect(lx, sb_y, sw_fill_w, SWAP_BAR_H, sb_r) {
                    fill_path(pixmap, &seg, scale_alpha(sw_color, content_alpha * 0.78));
                }
            }
        } else {
            let sw = text.measure("off", SMALL_META_SIZE);
            text.draw_baseline_clipped(
                pixmap,
                "off",
                rx - sw,
                swap_base,
                SMALL_META_SIZE,
                scale_alpha(self.colors.muted, content_alpha * 0.65),
                clip_l,
                clip_r,
            );
        }
    }

    fn draw_sparkline(&self, pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
        if let Some(bg) = rounded_rect(x, y, w, h, 5.0) {
            fill_path(pixmap, &bg, scale_alpha((255, 255, 255, 11), alpha));
            stroke_path(pixmap, &bg, 1.0, scale_alpha((255, 255, 255, 18), alpha));
        }

        // Subtle 50% horizontal guide line.
        let mut guide = PathBuilder::new();
        guide.move_to(x + 2.0, y + h * 0.5);
        guide.line_to(x + w - 2.0, y + h * 0.5);
        if let Some(gpath) = guide.finish() {
            stroke_path(pixmap, &gpath, 0.8, scale_alpha((255, 255, 255, 16), alpha));
        }

        if self.hist_len == 0 {
            return;
        }
        let pad_x = 3.0;
        let pad_y = 3.0;
        let usable_w = (w - pad_x * 2.0).max(1.0);
        let usable_h = (h - pad_y * 2.0).max(1.0);
        let base_y = y + h - pad_y;
        let slots = (HISTORY_LEN - 1) as f32;
        let start_slot = (HISTORY_LEN - self.hist_len) as f32;

        let mut line = PathBuilder::new();
        let mut area = PathBuilder::new();
        let mut last_x = x + pad_x;

        for i in 0..self.hist_len {
            let idx = (self.hist_head + HISTORY_LEN - self.hist_len + i) % HISTORY_LEN;
            let val = self.cpu_history[idx].clamp(0.0, 100.0) / 100.0;
            let px = x + pad_x + ((start_slot + i as f32) / slots) * usable_w;
            let py = base_y - val * usable_h;
            if i == 0 {
                line.move_to(px, py);
                area.move_to(px, base_y);
                area.line_to(px, py);
            } else {
                line.line_to(px, py);
                area.line_to(px, py);
            }
            last_x = px;
        }

        area.line_to(last_x, base_y);
        area.close();

        if self.hist_len >= 2 {
            if let Some(apath) = area.finish() {
                fill_path(pixmap, &apath, scale_alpha(self.colors.accent, alpha * 0.22));
            }
            if let Some(lpath) = line.finish() {
                stroke_path(pixmap, &lpath, 1.6, scale_alpha(self.colors.accent, alpha));
            }
        } else {
            let idx = (self.hist_head + HISTORY_LEN - 1) % HISTORY_LEN;
            let val = self.cpu_history[idx].clamp(0.0, 100.0) / 100.0;
            let py = base_y - val * usable_h;
            if let Some(dot) = PathBuilder::from_circle(last_x, py, 2.0) {
                fill_path(pixmap, &dot, scale_alpha(self.colors.accent, alpha));
            }
        }
    }

    fn draw_core_bars(&self, pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
        let count = self.cpu.cores.len().min(32);
        if count == 0 {
            return;
        }
        let gap = if count > 16 { 2.0 } else { 3.0 };
        let bar_w = ((w - gap * (count - 1) as f32) / count as f32).max(2.0);
        let radius = (bar_w * 0.5).min(2.2);

        for (i, &pct) in self.cpu.cores.iter().take(count).enumerate() {
            let bx = x + i as f32 * (bar_w + gap);
            if let Some(track) = rounded_rect(bx, y, bar_w, h, radius) {
                fill_path(pixmap, &track, scale_alpha(TRACK_BG, alpha * 0.85));
            }
            let frac = (pct / 100.0).clamp(0.0, 1.0);
            let bh = (h * frac).max(if frac > 0.01 { 2.0 } else { 0.0 });
            if bh > 0.0 {
                let by = y + h - bh;
                let color = if pct >= 90.0 {
                    self.colors.danger
                } else {
                    self.colors.accent
                };
                if let Some(fill) = rounded_rect(bx, by, bar_w, bh, radius.min(bh * 0.5)) {
                    fill_path(pixmap, &fill, scale_alpha(color, alpha * 0.90));
                }
            }
        }
    }
}

impl Default for MetricsPanel {
    fn default() -> Self {
        Self::new()
    }
}

fn draw_divider(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, alpha: f32) {
    if let Some(path) = rounded_rect(x, y, w, 1.0, 0.5) {
        fill_path(pixmap, &path, scale_alpha(DIVIDER_COLOR, alpha));
    }
}

fn scale_alpha(color: (u8, u8, u8, u8), factor: f32) -> (u8, u8, u8, u8) {
    let a = (color.3 as f32 * factor.clamp(0.0, 1.0)).round() as u8;
    (color.0, color.1, color.2, a)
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

fn stroke_path(pixmap: &mut Pixmap, path: &Path, width: f32, color: (u8, u8, u8, u8)) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_expands_animates_and_renders_details() {
        let mut panel = MetricsPanel::new();
        assert!(!panel.is_open());
        assert_eq!(panel.required_surface_height(34), 34);

        panel.push_cpu_sample(22.0);
        panel.push_cpu_sample(48.0);
        panel.push_cpu_sample(65.0);
        {
            let cpu = panel.cpu_details_mut();
            cpu.cores = vec![35.0, 62.0, 91.0, 18.0];
            cpu.load_avg = [1.12, 0.85, 0.64];
            cpu.freq_ghz = Some(3.45);
            cpu.temp_c = Some(58.0);
        }
        panel.set_ram_details(RamDetails {
            total_kib: 16 * 1024 * 1024,
            available_kib: 6 * 1024 * 1024,
            used_kib: 10 * 1024 * 1024,
            cached_kib: 3 * 1024 * 1024,
            buffers_kib: 350 * 1024,
            swap_total_kib: 4 * 1024 * 1024,
            swap_used_kib: 1024 * 1024,
        });

        panel.set_anchor_x(50.0);
        assert!(panel.toggle());
        assert!(panel.required_surface_height(34) > 180);

        for _ in 0..35 {
            panel.advance(0.03);
        }
        assert!(!panel.is_animating());

        let surf_h = panel.required_surface_height(34);
        let mut text = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(640, surf_h).expect("valid pixmap");
        panel.draw(&mut pixmap, &mut text, 640.0, 34.0);

        let (x, y, w, h, _r) = panel.expanded_rect().expect("expanded card rect");
        assert!(y >= 34.0);
        assert!(panel.contains(x + w * 0.5, y + h * 0.5));
        assert!(!panel.contains(x + w + 40.0, y + h * 0.5));

        let drawn = pixmap.pixels().iter().any(|p| p.alpha() > 0);
        assert!(drawn, "expected visible pixels in expanded metrics card");

        assert!(panel.close());
        assert!(panel.is_animating());
    }
}
