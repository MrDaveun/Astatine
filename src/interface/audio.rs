//! Audio speaker & microphone vector icons and interactive volume dropdown card.

use std::f32::consts::PI;
use std::fmt::Write as _;

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use super::card::{
    draw_card_divider, draw_card_header, draw_card_shell, fill_path, layout_card, scale_alpha,
    stroke_path, CardSpring, HitRect, CARD_PAD_X, HOVER_BG, TRACK_BG,
};
use super::text::TextRenderer;
use super::window::rounded_rect;
use crate::data::audio::{AudioState, ChannelState};
use crate::data::config::{AnimationsConfig, Colors, Rgba};

pub const SPEAKER_ICON_W: f32 = 16.0;
pub const MIC_ICON_W: f32 = 12.0;
const ICON_H: f32 = 14.0;
const DARK_HALO: Rgba = (22, 22, 26, 240);

const CARD_W: f32 = 248.0;
const SLIDER_H: f32 = 6.0;
const SLIDER_HIT_H: f32 = 20.0;
const MUTE_BTN_SIZE: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioPanelAction {
    ToggleSinkMute,
    ToggleSourceMute,
    SetSinkVolume(u8),
    SetSourceVolume(u8),
}

/// Draws a vector speaker icon starting at `x`, vertically centered at `y`.
pub fn draw_speaker_icon(
    pixmap: &mut Pixmap,
    state: ChannelState,
    x: f32,
    y: f32,
    scale: f32,
    colors: &Colors,
) -> f32 {
    let ts = Transform::from_row(scale, 0.0, 0.0, scale, x, y - ICON_H * 0.5 * scale);
    let mut pen = Pen { pixmap };
    let color = if state.muted {
        colors.muted
    } else {
        colors.accent
    };

    // Speaker cone.
    let mut cone = PathBuilder::new();
    cone.move_to(1.5, 5.0);
    cone.line_to(4.2, 5.0);
    cone.line_to(7.5, 2.2);
    cone.line_to(7.5, 11.8);
    cone.line_to(4.2, 9.0);
    cone.line_to(1.5, 9.0);
    cone.close();
    pen.fill(cone.finish(), ts, color);

    if state.muted {
        pen.stroke(line(9.8, 4.4, 14.6, 9.6), ts, 2.6, DARK_HALO);
        pen.stroke(line(14.6, 4.4, 9.8, 9.6), ts, 2.6, DARK_HALO);
        pen.stroke(line(9.8, 4.4, 14.6, 9.6), ts, 1.55, colors.danger);
        pen.stroke(line(14.6, 4.4, 9.8, 9.6), ts, 1.55, colors.danger);
    } else {
        if state.volume > 0 {
            pen.stroke(arc(7.6, 7.0, 3.0, -42.0, 42.0), ts, 1.45, color);
        }
        if state.volume >= 45 {
            pen.stroke(arc(7.6, 7.0, 5.6, -42.0, 42.0), ts, 1.45, color);
        }
    }

    SPEAKER_ICON_W * scale
}

/// Draws a vector microphone icon starting at `x`, vertically centered at `y`.
pub fn draw_mic_icon(
    pixmap: &mut Pixmap,
    state: ChannelState,
    x: f32,
    y: f32,
    scale: f32,
    colors: &Colors,
) -> f32 {
    let ts = Transform::from_row(scale, 0.0, 0.0, scale, x, y - ICON_H * 0.5 * scale);
    let mut pen = Pen { pixmap };
    let color = if state.muted {
        colors.muted
    } else {
        colors.accent
    };

    // Capsule body.
    if let Some(cap) = rounded_rect(3.9, 1.2, 4.2, 6.8, 2.1) {
        pen.fill(Some(cap), ts, color);
    }
    // U-shaped cradle.
    pen.stroke(arc(6.0, 6.2, 3.6, 0.0, 180.0), ts, 1.3, color);
    // Stem + base.
    pen.stroke(line(6.0, 9.8, 6.0, 12.6), ts, 1.3, color);
    pen.stroke(line(3.6, 12.6, 8.4, 12.6), ts, 1.35, color);

    if state.muted {
        pen.stroke(line(1.6, 12.2, 10.6, 1.8), ts, 2.6, DARK_HALO);
        pen.stroke(line(1.6, 12.2, 10.6, 1.8), ts, 1.55, colors.danger);
    }

    MIC_ICON_W * scale
}

/// Expandable audio mixer card for output & microphone volume/mute control.
pub struct AudioPanel {
    spring: CardSpring,
    anchor_right_x: f32,
    card_rect: Option<(f32, f32, f32, f32, f32)>,
    sink_slider: HitRect,
    sink_mute: HitRect,
    source_slider: HitRect,
    source_mute: HitRect,
    hovered_mute: Option<bool>, // Some(true) = sink, Some(false) = source
    colors: Colors,
    anim_cfg: AnimationsConfig,
    buf: String,
}

impl AudioPanel {
    pub fn new() -> Self {
        Self {
            spring: CardSpring::new(),
            anchor_right_x: 1120.0,
            card_rect: None,
            sink_slider: HitRect::default(),
            sink_mute: HitRect::default(),
            source_slider: HitRect::default(),
            source_mute: HitRect::default(),
            hovered_mute: None,
            colors: Colors::default(),
            anim_cfg: AnimationsConfig::default(),
            buf: String::with_capacity(16),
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
        self.spring.toggle(self.anim_cfg)
    }

    pub fn close(&mut self) -> bool {
        self.hovered_mute = None;
        self.spring.close(self.anim_cfg)
    }

    pub fn card_height(&self, show_sink: bool, show_source: bool) -> f32 {
        let rows = (show_sink as u8 + show_source as u8).max(1) as f32;
        let dividers = if show_sink && show_source { 10.0 } else { 0.0 };
        36.0 + rows * 44.0 + dividers + CARD_PAD_Y
    }

    pub fn required_extra_height(&self, show_sink: bool, show_source: bool) -> f32 {
        if self.is_visible() {
            super::card::CARD_GAP_Y + self.card_height(show_sink, show_source) + 8.0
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
            if self.sink_mute.w > 0.0 && self.sink_mute.contains(px, py) {
                Some(true)
            } else if self.source_mute.w > 0.0 && self.source_mute.contains(px, py) {
                Some(false)
            } else {
                None
            }
        });
        if next != self.hovered_mute {
            self.hovered_mute = next;
            true
        } else {
            false
        }
    }

    pub fn click(&mut self, px: f32, py: f32) -> Option<AudioPanelAction> {
        if !self.contains(px, py) {
            return None;
        }
        if self.sink_mute.w > 0.0 && self.sink_mute.contains(px, py) {
            return Some(AudioPanelAction::ToggleSinkMute);
        }
        if self.source_mute.w > 0.0 && self.source_mute.contains(px, py) {
            return Some(AudioPanelAction::ToggleSourceMute);
        }
        if self.sink_slider.w > 0.0 && self.sink_slider.contains(px, py) {
            let pct = ((px - self.sink_slider.x) / self.sink_slider.w)
                .clamp(0.0, 1.0)
                * 100.0;
            return Some(AudioPanelAction::SetSinkVolume(pct.round() as u8));
        }
        if self.source_slider.w > 0.0 && self.source_slider.contains(px, py) {
            let pct = ((px - self.source_slider.x) / self.source_slider.w)
                .clamp(0.0, 1.0)
                * 100.0;
            return Some(AudioPanelAction::SetSourceVolume(pct.round() as u8));
        }
        None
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
        audio: AudioState,
        show_sink: bool,
        show_source: bool,
        bar_w: f32,
        bar_y: f32,
        bar_h: f32,
        bottom_anchor: bool,
        pt_br: bool,
    ) {
        self.sink_slider = HitRect::default();
        self.sink_mute = HitRect::default();
        self.source_slider = HitRect::default();
        self.source_mute = HitRect::default();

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
            self.card_height(show_sink, show_source),
            exp,
            bottom_anchor,
        );
        self.card_rect = Some((x, y, w, h, super::card::CARD_RADIUS));
        draw_card_shell(pixmap, x, y, w, h, exp, &self.colors);

        let content_alpha = ((exp - 0.22) / 0.78).clamp(0.0, 1.0);
        if content_alpha <= 0.01 || h < 56.0 {
            return;
        }

        let lx = x + CARD_PAD_X;
        let rx = x + w - CARD_PAD_X;
        let inner_w = (rx - lx).max(60.0);
        let clip_l = lx.floor() as i32;
        let clip_r = rx.ceil() as i32;

        let div_y = draw_card_header(
            pixmap,
            text,
            if pt_br { "ÁUDIO" } else { "AUDIO" },
            lx,
            y,
            inner_w,
            content_alpha,
            &self.colors,
            clip_l,
            clip_r,
        );

        let mut cursor_y = div_y + 10.0;
        if show_sink {
            let label = if pt_br { "SAÍDA" } else { "OUTPUT" };
            let (slider, mute) = draw_channel_row(
                pixmap,
                text,
                label,
                audio.sink,
                true,
                lx,
                cursor_y,
                inner_w,
                content_alpha,
                self.hovered_mute == Some(true),
                &self.colors,
                clip_l,
                clip_r,
                &mut self.buf,
            );
            self.sink_slider = slider;
            self.sink_mute = mute;
            cursor_y += 44.0;
        }
        if show_sink && show_source {
            draw_card_divider(pixmap, lx, cursor_y, inner_w, content_alpha);
            cursor_y += 10.0;
        }
        if show_source {
            let label = if pt_br { "MICROFONE" } else { "INPUT" };
            let (slider, mute) = draw_channel_row(
                pixmap,
                text,
                label,
                audio.source,
                false,
                lx,
                cursor_y,
                inner_w,
                content_alpha,
                self.hovered_mute == Some(false),
                &self.colors,
                clip_l,
                clip_r,
                &mut self.buf,
            );
            self.source_slider = slider;
            self.source_mute = mute;
        }
    }
}

impl Default for AudioPanel {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_channel_row(
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    label: &str,
    ch: ChannelState,
    is_sink: bool,
    lx: f32,
    y: f32,
    inner_w: f32,
    alpha: f32,
    mute_hovered: bool,
    colors: &Colors,
    clip_l: i32,
    clip_r: i32,
    buf: &mut String,
) -> (HitRect, HitRect) {
    let base_y = y + 9.0;
    text.draw_baseline_clipped(
        pixmap,
        label,
        lx,
        base_y,
        9.4,
        scale_alpha(colors.accent, alpha),
        clip_l,
        clip_r,
    );

    buf.clear();
    if ch.muted {
        buf.push_str("muted");
    } else {
        let _ = write!(buf, "{}%", ch.volume);
    }
    let vw = text.measure(buf, 9.6);
    text.draw_baseline_clipped(
        pixmap,
        buf,
        lx + inner_w - vw,
        base_y,
        9.6,
        scale_alpha(if ch.muted { colors.danger } else { colors.muted }, alpha),
        clip_l,
        clip_r,
    );

    let mute_y = y + 16.0;
    let mute_rect = HitRect::new(lx, mute_y, MUTE_BTN_SIZE, MUTE_BTN_SIZE);
    if mute_hovered {
        if let Some(bg) = rounded_rect(mute_rect.x, mute_rect.y, mute_rect.w, mute_rect.h, 7.0) {
            fill_path(pixmap, &bg, scale_alpha(HOVER_BG, alpha));
        }
    }
    if is_sink {
        draw_speaker_icon(
            pixmap,
            ch,
            mute_rect.x + 5.0,
            mute_rect.y + MUTE_BTN_SIZE * 0.5,
            0.84,
            colors,
        );
    } else {
        draw_mic_icon(
            pixmap,
            ch,
            mute_rect.x + 7.0,
            mute_rect.y + MUTE_BTN_SIZE * 0.5,
            0.84,
            colors,
        );
    }

    let slider_x = mute_rect.x + MUTE_BTN_SIZE + 8.0;
    let slider_w = (inner_w - MUTE_BTN_SIZE - 8.0).max(40.0);
    let slider_y = mute_rect.y + (MUTE_BTN_SIZE - SLIDER_H) * 0.5;
    let slider_r = SLIDER_H * 0.5;
    if let Some(track) = rounded_rect(slider_x, slider_y, slider_w, SLIDER_H, slider_r) {
        fill_path(pixmap, &track, scale_alpha(TRACK_BG, alpha));
    }
    let frac = (ch.volume as f32 / 100.0).clamp(0.0, 1.0);
    let fill_w = slider_w * frac;
    if fill_w >= 2.0 {
        let bar_color = if ch.muted { colors.muted } else { colors.accent };
        if let Some(fill) = rounded_rect(slider_x, slider_y, fill_w, SLIDER_H, slider_r) {
            fill_path(pixmap, &fill, scale_alpha(bar_color, alpha));
        }
    }
    let knob_x = slider_x + fill_w.clamp(0.0, slider_w);
    if let Some(knob) = PathBuilder::from_circle(knob_x, slider_y + SLIDER_H * 0.5, 4.5) {
        fill_path(pixmap, &knob, scale_alpha(colors.text, alpha));
    }

    let slider_hit = HitRect::new(
        slider_x,
        mute_rect.y + (MUTE_BTN_SIZE - SLIDER_HIT_H) * 0.5,
        slider_w,
        SLIDER_HIT_H,
    );
    (slider_hit, mute_rect)
}

struct Pen<'a> {
    pixmap: &'a mut Pixmap,
}

impl Pen<'_> {
    fn fill(&mut self, path: Option<Path>, ts: Transform, color: Rgba) {
        if let Some(p) = path {
            let mut paint = Paint::default();
            paint.set_color_rgba8(color.0, color.1, color.2, color.3);
            paint.anti_alias = true;
            self.pixmap.fill_path(&p, &paint, FillRule::Winding, ts, None);
        }
    }

    fn stroke(&mut self, path: Option<Path>, ts: Transform, width: f32, color: Rgba) {
        if let Some(p) = path {
            let mut paint = Paint::default();
            paint.set_color_rgba8(color.0, color.1, color.2, color.3);
            paint.anti_alias = true;
            let stroke = Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            self.pixmap.stroke_path(&p, &paint, &stroke, ts, None);
        }
    }
}

fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    pb.finish()
}

fn arc(cx: f32, cy: f32, r: f32, start_deg: f32, end_deg: f32) -> Option<Path> {
    let steps = 16;
    let start = start_deg * PI / 180.0;
    let end = end_deg * PI / 180.0;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let a = start + (end - start) * (i as f32 / steps as f32);
        let px = cx + r * a.cos();
        let py = cy + r * a.sin();
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.finish()
}
