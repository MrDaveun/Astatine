//! Astatine network icons, drawn with tiny-skia (no icon font needed).
//!
//! Coordinates are in the icon's own `20 x 14` space; `draw_network` scales
//! and centers vertically around `y`, returning the rendered pixel width.

use std::f32::consts::PI;

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::data::config::{Colors, Rgba};
use crate::data::network::{NetworkKind, NetworkStatus};

const MUTED_ALPHA: u8 = 170;
const DIM_ALPHA: u8 = 72;
const DARK_HALO: Rgba = (22, 22, 26, 240);

pub const ICON_WIDTH: f32 = 20.0;
const ICON_HEIGHT: f32 = 14.0;

/// Draws the vector network icon for `status` using default theme colors.
#[allow(dead_code)]
pub fn draw_network(
    pixmap: &mut Pixmap,
    status: NetworkStatus,
    elapsed: f32,
    x: f32,
    y: f32,
    scale: f32,
) -> f32 {
    draw_network_colored(pixmap, status, elapsed, x, y, scale, &Colors::default())
}

/// Draws the vector network icon for `status` using a custom [`Colors`] palette.
/// (`x`, `y`) is the icon's left edge and vertical center.
/// `elapsed` drives the subtle dot animation while `NetworkKind::Connecting`.
pub fn draw_network_colored(
    pixmap: &mut Pixmap,
    status: NetworkStatus,
    elapsed: f32,
    x: f32,
    y: f32,
    scale: f32,
    colors: &Colors,
) -> f32 {
    let ts = Transform::from_row(scale, 0.0, 0.0, scale, x, y - ICON_HEIGHT * 0.5 * scale);
    let mut pen = Pen { pixmap };
    let muted = (colors.muted.0, colors.muted.1, colors.muted.2, MUTED_ALPHA);
    let dim = (colors.muted.0, colors.muted.1, colors.muted.2, DIM_ALPHA);

    match status.kind {
        NetworkKind::Wifi { strength } => {
            draw_wifi(&mut pen, ts, strength, status.limited, colors, muted, dim);
        }
        NetworkKind::Ethernet => {
            let color = if status.limited { colors.warning } else { colors.accent };
            draw_ethernet(&mut pen, ts, color);
        }
        NetworkKind::Cellular => {
            let color = if status.limited { colors.warning } else { colors.accent };
            draw_cellular(&mut pen, ts, color);
        }
        NetworkKind::VpnOnly => {
            let color = if status.limited { colors.warning } else { colors.accent };
            draw_shield(&mut pen, ts, color, colors.vpn);
        }
        NetworkKind::Connecting => draw_connecting(&mut pen, ts, elapsed, colors.accent),
        NetworkKind::Airplane => draw_airplane(&mut pen, ts, muted),
        NetworkKind::Offline => draw_offline(&mut pen, ts, dim, colors.danger),
    }

    // Orthogonal VPN corner dot when a tunnel rides over Ethernet/Wi-Fi/Cellular.
    if status.vpn && !matches!(status.kind, NetworkKind::VpnOnly) {
        pen.fill(circle(17.5, 2.5, 2.7), ts, DARK_HALO);
        pen.fill(circle(17.5, 2.5, 1.75), ts, colors.vpn);
    }

    // Orthogonal limited-connectivity `!` badge (link up, no default route).
    if status.limited {
        pen.fill(circle(17.2, 11.2, 3.0), ts, DARK_HALO);
        pen.stroke(line(17.2, 9.2, 17.2, 11.4), ts, 1.4, colors.danger);
        pen.fill(circle(17.2, 13.0, 0.75), ts, colors.danger);
    }

    ICON_WIDTH * scale
}

fn draw_wifi(
    pen: &mut Pen<'_>,
    ts: Transform,
    strength: u8,
    limited: bool,
    colors: &Colors,
    muted: Rgba,
    dim: Rgba,
) {
    let active = if limited { colors.warning } else { colors.accent };
    let cx = 10.0;
    let cy = 12.2;

    let (dot_c, a1_c, a2_c, a3_c) = if strength >= 75 {
        (active, active, active, active)
    } else if strength >= 50 {
        (active, active, active, dim)
    } else if strength >= 25 {
        (active, active, dim, dim)
    } else if strength > 0 {
        (colors.danger, dim, dim, dim)
    } else {
        (muted, dim, dim, dim)
    };

    pen.stroke(arc(cx, cy, 9.6, -135.0, -45.0), ts, 1.85, a3_c);
    pen.stroke(arc(cx, cy, 6.4, -135.0, -45.0), ts, 1.85, a2_c);
    pen.stroke(arc(cx, cy, 3.4, -135.0, -45.0), ts, 1.85, a1_c);
    pen.fill(circle(cx, cy - 0.3, 1.25), ts, dot_c);
}

fn draw_ethernet(pen: &mut Pen<'_>, ts: Transform, color: Rgba) {
    // Minimal 3-node LAN topology icon: crisp at small pixel sizes.
    pen.fill(rect_path(7.3, 1.2, 5.4, 3.8), ts, color);
    pen.stroke(line(10.0, 5.0, 10.0, 7.6), ts, 1.6, color);
    pen.stroke(line(4.5, 7.6, 15.5, 7.6), ts, 1.6, color);
    pen.stroke(line(4.5, 7.6, 4.5, 9.4), ts, 1.6, color);
    pen.stroke(line(15.5, 7.6, 15.5, 9.4), ts, 1.6, color);
    pen.fill(rect_path(2.2, 9.2, 4.6, 3.6), ts, color);
    pen.fill(rect_path(13.2, 9.2, 4.6, 3.6), ts, color);
}

fn draw_cellular(pen: &mut Pen<'_>, ts: Transform, color: Rgba) {
    // 4 ascending signal bars.
    let bars = [(3.4, 10.2), (7.6, 8.0), (11.8, 5.4), (16.0, 2.4)];
    for (bx, top_y) in bars {
        pen.stroke(line(bx, 12.2, bx, top_y), ts, 2.2, color);
    }
}

fn draw_shield(pen: &mut Pen<'_>, ts: Transform, color: Rgba, badge: Rgba) {
    let mut pb = PathBuilder::new();
    pb.move_to(10.0, 1.2);
    pb.line_to(15.8, 3.6);
    pb.line_to(15.2, 8.4);
    pb.quad_to(14.5, 11.4, 10.0, 13.1);
    pb.quad_to(5.5, 11.4, 4.8, 8.4);
    pb.line_to(4.2, 3.6);
    pb.close();
    pen.stroke(pb.finish(), ts, 1.7, color);
    pen.fill(circle(10.0, 7.1, 1.7), ts, badge);
}

fn draw_connecting(pen: &mut Pen<'_>, ts: Transform, elapsed: f32, accent: Rgba) {
    let phase = (elapsed * 3.0).rem_euclid(3.0);
    for (i, cx) in [4.5_f32, 10.0, 15.5].into_iter().enumerate() {
        let dist = ((phase - i as f32).abs()).min(3.0 - (phase - i as f32).abs());
        let boost = (1.0 - dist).clamp(0.0, 1.0);
        let alpha = (95.0 + 160.0 * boost).round() as u8;
        let color = (accent.0, accent.1, accent.2, alpha);
        pen.fill(circle(cx, 7.0, 1.65 + 0.35 * boost), ts, color);
    }
}

fn draw_airplane(pen: &mut Pen<'_>, ts: Transform, muted: Rgba) {
    // Clean minimalist top-down airplane pointing up-right.
    pen.stroke(line(3.8, 11.0, 15.8, 3.0), ts, 1.9, muted);
    pen.stroke(line(5.2, 4.4, 12.6, 12.0), ts, 1.8, muted);
    pen.stroke(line(3.2, 8.8, 6.2, 12.2), ts, 1.4, muted);
}

fn draw_offline(pen: &mut Pen<'_>, ts: Transform, dim: Rgba, danger: Rgba) {
    let cx = 10.0;
    let cy = 12.2;
    pen.stroke(arc(cx, cy, 9.6, -135.0, -45.0), ts, 1.8, dim);
    pen.stroke(arc(cx, cy, 6.4, -135.0, -45.0), ts, 1.8, dim);
    pen.stroke(arc(cx, cy, 3.4, -135.0, -45.0), ts, 1.8, dim);
    pen.fill(circle(cx, cy - 0.3, 1.15), ts, dim);

    // Diagonal slash with subtle dark halo so it stays crisp over the arcs.
    pen.stroke(line(3.0, 12.2, 17.0, 1.8), ts, 3.3, DARK_HALO);
    pen.stroke(line(3.0, 12.2, 17.0, 1.8), ts, 1.85, danger);
}

// ---- drawing helpers ----

struct Pen<'a> {
    pixmap: &'a mut Pixmap,
}

impl Pen<'_> {
    fn fill(&mut self, path: Option<Path>, ts: Transform, color: Rgba) {
        let Some(path) = path else {
            return;
        };
        self.pixmap
            .fill_path(&path, &paint(color), FillRule::Winding, ts, None);
    }

    fn stroke(&mut self, path: Option<Path>, ts: Transform, width: f32, color: Rgba) {
        let Some(path) = path else {
            return;
        };
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint(color), &stroke, ts, None);
    }
}

fn paint(color: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(color.0, color.1, color.2, color.3);
    p.anti_alias = true;
    p
}

fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    pb.finish()
}

fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    pb.line_to(x + w, y + h);
    pb.line_to(x, y + h);
    pb.close();
    pb.finish()
}

fn circle(cx: f32, cy: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(cx, cy, r)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(status: NetworkStatus) -> bool {
        let mut pm = Pixmap::new(48, 32).expect("valid pixmap");
        draw_network(&mut pm, status, 0.4, 4.0, 16.0, 1.0);
        pm.pixels().iter().any(|p| p.alpha() > 0)
    }

    #[test]
    fn draws_all_network_kinds_and_overlays() {
        let kinds = [
            NetworkKind::Ethernet,
            NetworkKind::Wifi { strength: 95 },
            NetworkKind::Wifi { strength: 60 },
            NetworkKind::Wifi { strength: 35 },
            NetworkKind::Wifi { strength: 10 },
            NetworkKind::Wifi { strength: 0 },
            NetworkKind::Cellular,
            NetworkKind::VpnOnly,
            NetworkKind::Connecting,
            NetworkKind::Airplane,
            NetworkKind::Offline,
        ];
        for kind in kinds {
            for limited in [false, true] {
                for vpn in [false, true] {
                    let st = NetworkStatus { kind, limited, vpn };
                    assert!(rendered(st), "failed to draw {st:?}");
                }
            }
        }
    }

    #[test]
    fn returns_scaled_width() {
        let mut pm = Pixmap::new(64, 32).expect("valid pixmap");
        let w = draw_network(&mut pm, NetworkStatus::default(), 0.0, 16.0, 16.0, 0.85);
        assert!((w - ICON_WIDTH * 0.85).abs() < 1e-5);
    }
}
