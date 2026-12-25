//! Minimal vector keyboard icon drawn with `tiny-skia` (no icon font needed).

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Pixmap, Stroke, Transform,
};

use super::window::rounded_rect;
use crate::data::config::Rgba;

pub const ICON_WIDTH: f32 = 16.0;
const ICON_HEIGHT: f32 = 11.0;

/// Draws a compact keyboard icon starting at `x`, vertically centered at `y`.
/// Returns the rendered pixel width.
pub fn draw_keyboard_icon(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    scale: f32,
    color: Rgba,
) -> f32 {
    let ts = Transform::from_row(scale, 0.0, 0.0, scale, x, y - ICON_HEIGHT * 0.5 * scale);
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.0, color.1, color.2, color.3);
    paint.anti_alias = true;

    let stroke = Stroke {
        width: 1.35,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    if let Some(body) = rounded_rect(0.8, 0.8, 14.4, 9.4, 2.0) {
        pixmap.stroke_path(&body, &paint, &stroke, ts, None);
    }

    // Two top rows of keys.
    for row_y in [3.2_f32, 5.6] {
        for kx in [3.2_f32, 6.0, 8.8, 11.6] {
            if let Some(key) = rounded_rect(kx, row_y, 1.5, 1.3, 0.35) {
                pixmap.fill_path(&key, &paint, FillRule::Winding, ts, None);
            }
        }
    }

    // Spacebar row.
    if let Some(space) = rounded_rect(4.2, 7.8, 7.6, 1.15, 0.4) {
        pixmap.fill_path(&space, &paint, FillRule::Winding, ts, None);
    }

    ICON_WIDTH * scale
}
