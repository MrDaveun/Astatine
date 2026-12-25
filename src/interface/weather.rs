//! Minimal vector weather icons drawn with `tiny-skia` (no icon font needed).
//!
//! Icons live in a `16 x 16` coordinate box and scale cleanly to any bar height.

use std::f32::consts::TAU;

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::data::config::{Colors, Rgba};
use crate::data::weather::WeatherCondition;

pub const ICON_WIDTH: f32 = 16.0;
const ICON_HEIGHT: f32 = 16.0;

/// Draws the vector weather icon centered vertically at `y`, starting at left edge `x`.
/// Returns the rendered pixel width.
pub fn draw_weather_icon(
    pixmap: &mut Pixmap,
    condition: WeatherCondition,
    x: f32,
    y: f32,
    scale: f32,
    colors: &Colors,
) -> f32 {
    let ts = Transform::from_row(scale, 0.0, 0.0, scale, x, y - ICON_HEIGHT * 0.5 * scale);
    let mut pen = Pen { pixmap };

    match condition {
        WeatherCondition::ClearDay => draw_sun(&mut pen, ts, 8.0, 8.0, 3.3, colors.accent),
        WeatherCondition::ClearNight => draw_moon(&mut pen, ts, 8.0, 8.0, 5.2, colors.text),
        WeatherCondition::PartlyCloudyDay => {
            draw_sun(&mut pen, ts, 10.6, 5.4, 2.2, colors.accent);
            draw_cloud(&mut pen, ts, 0.0, 2.2, colors.text);
        }
        WeatherCondition::PartlyCloudyNight => {
            draw_moon(&mut pen, ts, 11.2, 5.2, 3.0, colors.accent);
            draw_cloud(&mut pen, ts, 0.0, 2.2, colors.text);
        }
        WeatherCondition::Cloudy => draw_cloud(&mut pen, ts, 0.5, 1.0, colors.muted),
        WeatherCondition::Fog => {
            draw_cloud(&mut pen, ts, 0.5, -0.8, colors.muted);
            pen.stroke(line(2.5, 12.2, 13.5, 12.2), ts, 1.5, colors.muted);
            pen.stroke(line(4.0, 14.5, 12.0, 14.5), ts, 1.5, colors.muted);
        }
        WeatherCondition::Rain => {
            draw_cloud(&mut pen, ts, 0.5, -0.8, colors.muted);
            pen.stroke(line(5.2, 11.6, 4.1, 14.6), ts, 1.5, colors.accent);
            pen.stroke(line(8.6, 11.6, 7.5, 14.6), ts, 1.5, colors.accent);
            pen.stroke(line(12.0, 11.6, 10.9, 14.6), ts, 1.5, colors.accent);
        }
        WeatherCondition::Storm => {
            draw_cloud(&mut pen, ts, 0.5, -1.0, colors.muted);
            let mut bolt = PathBuilder::new();
            bolt.move_to(8.8, 9.6);
            bolt.line_to(6.2, 12.9);
            bolt.line_to(8.3, 12.9);
            bolt.line_to(7.0, 15.6);
            bolt.line_to(10.5, 11.9);
            bolt.line_to(8.4, 11.9);
            bolt.close();
            pen.fill(bolt.finish(), ts, colors.warning);
        }
        WeatherCondition::Snow => {
            draw_cloud(&mut pen, ts, 0.5, -0.8, colors.muted);
            for cx in [4.8_f32, 8.2, 11.6] {
                pen.fill(PathBuilder::from_circle(cx, 13.2, 1.15), ts, colors.text);
            }
        }
    }

    ICON_WIDTH * scale
}

fn draw_sun(pen: &mut Pen<'_>, ts: Transform, cx: f32, cy: f32, r: f32, color: Rgba) {
    pen.fill(PathBuilder::from_circle(cx, cy, r), ts, color);
    let inner = r + 1.6;
    let outer = r + 3.0;
    for i in 0..8 {
        let a = i as f32 * TAU / 8.0;
        let x0 = cx + a.cos() * inner;
        let y0 = cy + a.sin() * inner;
        let x1 = cx + a.cos() * outer;
        let y1 = cy + a.sin() * outer;
        pen.stroke(line(x0, y0, x1, y1), ts, 1.35, color);
    }
}

fn draw_moon(pen: &mut Pen<'_>, ts: Transform, cx: f32, cy: f32, r: f32, color: Rgba) {
    // Crisp crescent outline using two cubic arcs.
    let mut pb = PathBuilder::new();
    let top_x = cx + r * 0.25;
    let top_y = cy - r * 0.92;
    let bot_x = cx + r * 0.55;
    let bot_y = cy + r * 0.85;
    pb.move_to(top_x, top_y);
    pb.cubic_to(
        cx - r * 1.15,
        cy - r * 0.82,
        cx - r * 1.10,
        cy + r * 1.05,
        bot_x,
        bot_y,
    );
    pb.cubic_to(
        cx - r * 0.30,
        cy + r * 0.72,
        cx - r * 0.32,
        cy - r * 0.42,
        top_x,
        top_y,
    );
    pb.close();
    pen.stroke(pb.finish(), ts, 1.55, color);
}

fn draw_cloud(pen: &mut Pen<'_>, ts: Transform, dx: f32, dy: f32, color: Rgba) {
    let mut pb = PathBuilder::new();
    pb.move_to(3.8 + dx, 10.6 + dy);
    pb.line_to(11.6 + dx, 10.6 + dy);
    pb.cubic_to(13.8 + dx, 10.6 + dy, 13.8 + dx, 7.2 + dy, 11.4 + dx, 7.0 + dy);
    pb.cubic_to(11.2 + dx, 4.2 + dy, 7.2 + dx, 3.8 + dy, 6.2 + dx, 6.2 + dy);
    pb.cubic_to(3.6 + dx, 5.8 + dy, 2.0 + dx, 10.6 + dy, 3.8 + dx, 10.6 + dy);
    pb.close();
    pen.fill(pb.finish(), ts, color);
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
