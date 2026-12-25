//! Expandable network status & throughput details dropdown card.

use std::fmt::Write as _;

use tiny_skia::Pixmap;

use super::card::{
    draw_card_divider, draw_card_header, draw_card_shell, fill_path, layout_card, scale_alpha,
    CardSpring, CARD_PAD_X, CARD_PAD_Y, TRACK_BG,
};
use super::text::TextRenderer;
use super::window::rounded_rect;
use crate::data::config::{AnimationsConfig, Colors};
use crate::data::network::{fmt_bytes_into, NetworkDetails, NetworkKind};

const CARD_W: f32 = 248.0;
const BAR_H: f32 = 5.0;

pub struct NetworkPanel {
    spring: CardSpring,
    anchor_right_x: f32,
    card_rect: Option<(f32, f32, f32, f32, f32)>,
    details: NetworkDetails,
    prev_rx: Option<u64>,
    prev_tx: Option<u64>,
    rx_rate: u64,
    tx_rate: u64,
    colors: Colors,
    anim_cfg: AnimationsConfig,
    buf: String,
}

impl NetworkPanel {
    pub fn new() -> Self {
        Self {
            spring: CardSpring::new(),
            anchor_right_x: 1120.0,
            card_rect: None,
            details: NetworkDetails::default(),
            prev_rx: None,
            prev_tx: None,
            rx_rate: 0,
            tx_rate: 0,
            colors: Colors::default(),
            anim_cfg: AnimationsConfig::default(),
            buf: String::with_capacity(48),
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
        if !open {
            self.prev_rx = None;
            self.prev_tx = None;
            self.rx_rate = 0;
            self.tx_rate = 0;
        }
        open
    }

    pub fn close(&mut self) -> bool {
        self.prev_rx = None;
        self.prev_tx = None;
        self.rx_rate = 0;
        self.tx_rate = 0;
        self.spring.close(self.anim_cfg)
    }

    pub fn update_details(&mut self, details: NetworkDetails) {
        if let Some(prev) = self.prev_rx {
            self.rx_rate = details.rx_bytes.saturating_sub(prev);
        }
        if let Some(prev) = self.prev_tx {
            self.tx_rate = details.tx_bytes.saturating_sub(prev);
        }
        self.prev_rx = Some(details.rx_bytes);
        self.prev_tx = Some(details.tx_bytes);
        self.details = details;
    }

    pub fn card_height(&self) -> f32 {
        let signal_h = if matches!(self.details.status.kind, NetworkKind::Wifi { .. }) {
            24.0
        } else {
            0.0
        };
        36.0 + 48.0 + signal_h + 44.0 + CARD_PAD_Y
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
        if content_alpha <= 0.01 || h < 64.0 {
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
            if pt_br { "REDE" } else { "NETWORK" },
            lx,
            y,
            inner_w,
            content_alpha,
            &self.colors,
            clip_l,
            clip_r,
        );

        let status_color = if self.details.status.limited {
            self.colors.warning
        } else if matches!(self.details.status.kind, NetworkKind::Offline) {
            self.colors.danger
        } else if matches!(self.details.status.kind, NetworkKind::Airplane) {
            self.colors.muted
        } else {
            self.colors.accent
        };

        // Status & connection kind.
        let r1 = div_y + 18.0;
        text.draw_baseline_clipped(
            pixmap,
            self.details.status_label(),
            lx,
            r1,
            12.2,
            scale_alpha(status_color, content_alpha),
            clip_l,
            clip_r,
        );
        let kw = text.measure(self.details.kind_label(), 9.6);
        text.draw_baseline_clipped(
            pixmap,
            self.details.kind_label(),
            rx - kw,
            r1 - 0.5,
            9.6,
            scale_alpha(self.colors.muted, content_alpha),
            clip_l,
            clip_r,
        );

        // Interface & IPv4 row.
        let r2 = r1 + 17.0;
        let iface_label = self.details.interface.as_deref().unwrap_or("—");
        text.draw_baseline_clipped(
            pixmap,
            iface_label,
            lx,
            r2,
            9.8,
            scale_alpha(self.colors.text, content_alpha * 0.9),
            clip_l,
            clip_r,
        );
        let ip_label = self.details.ipv4.as_deref().unwrap_or("—");
        let ip_w = text.measure(ip_label, 9.6);
        text.draw_baseline_clipped(
            pixmap,
            ip_label,
            rx - ip_w,
            r2,
            9.6,
            scale_alpha(self.colors.muted, content_alpha),
            clip_l,
            clip_r,
        );

        let mut cursor_y = r2 + 10.0;
        if let NetworkKind::Wifi { strength } = self.details.status.kind {
            self.buf.clear();
            let _ = write!(self.buf, "Signal {strength}%");
            text.draw_baseline_clipped(
                pixmap,
                &self.buf,
                lx,
                cursor_y + 6.0,
                9.2,
                scale_alpha(self.colors.muted, content_alpha),
                clip_l,
                clip_r,
            );
            let bar_y_pos = cursor_y + 11.0;
            if let Some(track) = rounded_rect(lx, bar_y_pos, inner_w, BAR_H, BAR_H * 0.5) {
                fill_path(pixmap, &track, scale_alpha(TRACK_BG, content_alpha));
            }
            let fw = inner_w * (strength as f32 / 100.0).clamp(0.0, 1.0);
            if fw >= 2.0 {
                if let Some(fill) = rounded_rect(lx, bar_y_pos, fw, BAR_H, BAR_H * 0.5) {
                    fill_path(pixmap, &fill, scale_alpha(self.colors.accent, content_alpha));
                }
            }
            cursor_y += 24.0;
        }

        draw_card_divider(pixmap, lx, cursor_y, inner_w, content_alpha);

        // Live throughput row.
        let t_y = cursor_y + 17.0;
        self.buf.clear();
        self.buf.push_str("↓ ");
        fmt_bytes_into(self.rx_rate, &mut self.buf);
        self.buf.push_str("/s");
        text.draw_baseline_clipped(
            pixmap,
            &self.buf,
            lx,
            t_y,
            9.6,
            scale_alpha(self.colors.text, content_alpha),
            clip_l,
            clip_r,
        );

        self.buf.clear();
        self.buf.push_str("↑ ");
        fmt_bytes_into(self.tx_rate, &mut self.buf);
        self.buf.push_str("/s");
        let tx_w = text.measure(&self.buf, 9.6);
        text.draw_baseline_clipped(
            pixmap,
            &self.buf,
            rx - tx_w,
            t_y,
            9.6,
            scale_alpha(self.colors.text, content_alpha),
            clip_l,
            clip_r,
        );

        // Optional VPN row.
        let v_y = t_y + 16.0;
        self.buf.clear();
        if let Some(ref vpn) = self.details.vpn_interface {
            let _ = write!(self.buf, "VPN · {vpn}");
            text.draw_baseline_clipped(
                pixmap,
                &self.buf,
                lx,
                v_y,
                9.2,
                scale_alpha(self.colors.vpn, content_alpha),
                clip_l,
                clip_r,
            );
        } else {
            self.buf.push_str("Total ");
            fmt_bytes_into(self.details.rx_bytes.saturating_add(self.details.tx_bytes), &mut self.buf);
            text.draw_baseline_clipped(
                pixmap,
                &self.buf,
                lx,
                v_y,
                9.2,
                scale_alpha(self.colors.muted, content_alpha * 0.85),
                clip_l,
                clip_r,
            );
        }
    }
}

impl Default for NetworkPanel {
    fn default() -> Self {
        Self::new()
    }
}
