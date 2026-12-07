//! Astatine battery icon, drawn with tiny-skia (no font needed).
//!
//! Coordinates below are in the icon's own space: the body is 22 x 12,
//! the terminal nub sits on the right, and the icon is 26 wide in total.
//! `draw_battery` scales and moves that space to wherever the bar wants it.

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

type Rgb = (u8, u8, u8);

const GOLD: Rgb = (212, 175, 55); // #D4AF37
const BLACK: Rgb = (0, 0, 0);
const RED: Rgb = (229, 75, 75);

const WIDTH: f32 = 26.0;
const HEIGHT: f32 = 12.0;
const FILL_X: f32 = 3.0;
const FILL_W: f32 = 16.0;

/// Draws the battery for `percent` ("85") and `state` ("Charging", ...) using default colors.
/// (`x`, `y`) is the icon's left edge and its vertical center.
/// Returns the icon's width in pixels, so the caller can place the text after it.
#[allow(dead_code)]
pub fn draw_battery(
    pixmap: &mut Pixmap,
    percent: &str,
    state: &str,
    x: f32,
    y: f32,
    scale: f32,
) -> f32 {
    draw_battery_colored(pixmap, percent, state, x, y, scale, GOLD, RED)
}

/// Draws the battery using custom `accent` and `danger` RGB colors.
#[allow(clippy::too_many_arguments)]
pub fn draw_battery_colored(
    pixmap: &mut Pixmap,
    percent: &str,
    state: &str,
    x: f32,
    y: f32,
    scale: f32,
    accent: Rgb,
    danger: Rgb,
) -> f32 {
    let percent = percent.trim().parse::<f32>().unwrap_or(0.0).clamp(0.0, 100.0);
    let charging = state == "Charging";
    let color = if percent <= 15.0 && !charging { danger } else { accent };

    let ts = Transform::from_row(scale, 0.0, 0.0, scale, x, y - HEIGHT / 2.0 * scale);
    let mut pen = Pen { pixmap };

    // Body outline (stroke is centered, so the outer edge is 0..22 x 0..12).
    pen.stroke(rounded_rect(1.0, 1.0, 20.0, 10.0, 3.0), ts, 2.0, color);

    // Terminal nub.
    pen.fill(poly(&[(23.0, 4.0), (25.5, 4.0), (25.5, 8.0), (23.0, 8.0)]), ts, color);

    // Fill proportional to the percent.
    if percent > 0.0 {
        let w = (FILL_W * percent / 100.0).max(1.0);
        pen.fill(
            poly(&[(FILL_X, 3.0), (FILL_X + w, 3.0), (FILL_X + w, 9.0), (FILL_X, 9.0)]),
            ts,
            color,
        );
    }

    // Lightning bolt while charging: accent with a thin black outline, like the cat's ears.
    if charging {
        let bolt = [
            (12.5, 1.5),
            (7.5, 7.0),
            (10.5, 7.0),
            (9.5, 10.5),
            (14.5, 5.0),
            (11.5, 5.0),
        ];
        pen.fill(poly(&bolt), ts, accent);
        pen.stroke(poly(&bolt), ts, 1.0, BLACK);
    }

    WIDTH * scale
}

// ---------------------------------------------------------------- drawing helpers

struct Pen<'a> {
    pixmap: &'a mut Pixmap,
}

impl Pen<'_> {
    fn fill(&mut self, path: Option<Path>, ts: Transform, color: Rgb) {
        let Some(path) = path else {
            return;
        };
        self.pixmap
            .fill_path(&path, &paint(color), FillRule::Winding, ts, None);
    }

    fn stroke(&mut self, path: Option<Path>, ts: Transform, width: f32, color: Rgb) {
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

fn paint(color: Rgb) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(color.0, color.1, color.2, 255);
    p.anti_alias = true;
    p
}

fn poly(points: &[(f32, f32)]) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    let mut pb = PathBuilder::new();
    pb.move_to(first.0, first.1);
    for p in rest {
        pb.line_to(p.0, p.1);
    }
    pb.close();
    pb.finish()
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(percent: &str, state: &str) -> bool {
        let mut pixmap = Pixmap::new(60, 30).expect("valid pixmap");
        draw_battery(&mut pixmap, percent, state, 4.0, 15.0, 1.0);
        pixmap.pixels().iter().any(|p| p.alpha() > 0)
    }

    #[test]
    fn draw_battery_renders_all_states() {
        for state in ["Charging", "Discharging", "Full", "Unknown"] {
            for percent in ["0", "10", "50", "100"] {
                assert!(drawn(percent, state), "{percent}% {state}");
            }
        }
    }

    #[test]
    fn draw_battery_survives_bad_percent() {
        assert!(drawn("abc", "Discharging"));
        assert!(drawn("250", "Full"));
    }

    #[test]
    fn draw_battery_returns_scaled_width() {
        let mut pixmap = Pixmap::new(80, 40).expect("valid pixmap");
        let w = draw_battery(&mut pixmap, "50", "Full", 0.0, 20.0, 2.0);
        assert!((w - 52.0).abs() < 1e-5);
    }
}
