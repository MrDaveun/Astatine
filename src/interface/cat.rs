//! Astatine cat: a tiny-skia port of the animated SVG (4 states).
//!
//! All coordinates below are in the SVG's own space: the cat stands on
//! y = 190 and is centered on x = 150. `draw_cat` scales and moves that
//! space to wherever the bar wants the cat.

use std::f32::consts::TAU;

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

use crate::data::cat::State;

type Rgb = (u8, u8, u8);

const GOLD: Rgb = (212, 175, 55); // #D4AF37
const BLACK: Rgb = (0, 0, 0);

const EAR_LEFT: [(f32, f32); 3] = [(120.0, 94.0), (112.0, 50.0), (148.0, 78.0)];
const EAR_RIGHT: [(f32, f32); 3] = [(180.0, 94.0), (188.0, 50.0), (152.0, 78.0)];

/// Draws the cat for `state` at animation time `time` (seconds) using default gold.
/// (`x`, `y`) is where the cat's feet center lands on the pixmap.
#[allow(dead_code)]
pub fn draw_cat(pixmap: &mut Pixmap, state: &State, time: f32, x: f32, y: f32, scale: f32) {
    draw_cat_colored(pixmap, state, time, x, y, scale, GOLD);
}

/// Draws the cat using a custom `accent` RGB color.
pub fn draw_cat_colored(
    pixmap: &mut Pixmap,
    state: &State,
    time: f32,
    x: f32,
    y: f32,
    scale: f32,
    accent: Rgb,
) {
    let base = Transform::from_row(scale, 0.0, 0.0, scale, x - 150.0 * scale, y - 190.0 * scale);
    let mut pen = Pen { pixmap, accent };
    match state {
        State::Sleeping => sleeping(&mut pen, base, time),
        State::Awake => awake(&mut pen, base, time),
        State::Walking => walking(&mut pen, base, time),
        State::Agitated => agitated(&mut pen, base, time),
    }
}

// ---------------------------------------------------------------- states

fn sleeping(pen: &mut Pen, base: Transform, t: f32) {
    // Breathing: the whole cat is squashed vertically around y = 190.
    let breathe = 1.0 + 0.04 * smooth(cycle(t, 3.2));
    let ts = base.pre_concat(Transform::from_row(
        1.0,
        0.0,
        0.0,
        breathe,
        0.0,
        190.0 * (1.0 - breathe),
    ));

    // Body.
    let mut pb = PathBuilder::new();
    pb.move_to(84.0, 190.0);
    pb.cubic_to(80.0, 154.0, 112.0, 132.0, 154.0, 132.0);
    pb.cubic_to(198.0, 132.0, 226.0, 156.0, 224.0, 190.0);
    pb.close();
    pen.fill(pb.finish(), ts, GOLD, 1.0);

    // Tail.
    pen.stroke(
        curve((222.0, 186.0), &[[246.0, 190.0, 262.0, 188.0, 272.0, 176.0]]),
        ts,
        10.0,
        GOLD,
        1.0,
    );

    // Head: two ears and a circle, each with a thin black outline.
    let ears = [
        [(90.0, 152.0), (88.0, 124.0), (116.0, 142.0)],
        [(126.0, 144.0), (140.0, 122.0), (136.0, 158.0)],
    ];
    for ear in &ears {
        pen.fill(poly(ear), ts, GOLD, 1.0);
        pen.stroke(poly(ear), ts, 3.0, BLACK, 1.0);
    }
    pen.fill(circle(112.0, 166.0, 26.0), ts, GOLD, 1.0);
    pen.stroke(circle(112.0, 166.0, 26.0), ts, 3.0, BLACK, 1.0);

    // Closed eyes.
    let mut pb = PathBuilder::new();
    pb.move_to(98.0, 168.0);
    pb.quad_to(104.0, 174.0, 110.0, 168.0);
    pb.move_to(114.0, 168.0);
    pb.quad_to(120.0, 174.0, 126.0, 168.0);
    pen.stroke(pb.finish(), ts, 3.0, BLACK, 1.0);

    // Floating "z"s: three of them, one second apart, fading in and out.
    for (i, size) in [24.0_f32, 30.0, 36.0].into_iter().enumerate() {
        let begin = i as f32;
        if t < begin {
            continue;
        }
        let p = cycle(t - begin, 3.0);
        draw_z(pen, base, 122.0 + 16.0 * p, 126.0 - 34.0 * p, size, tri(p));
    }
}

fn awake(pen: &mut Pen, base: Transform, t: f32) {
    sitting_body(pen, base);
    pen.fill(poly(&EAR_LEFT), base, GOLD, 1.0);
    pen.fill(poly(&EAR_RIGHT), base, GOLD, 1.0);

    // Blink once every 4 seconds.
    let ry = keys(cycle(t, 4.0), &[(0.0, 7.0), (0.94, 7.0), (0.97, 0.6), (1.0, 7.0)]);
    pen.fill(ellipse(138.0, 106.0, 4.0, ry), base, BLACK, 1.0);
    pen.fill(ellipse(162.0, 106.0, 4.0, ry), base, BLACK, 1.0);

    // Slow tail sway.
    let angle = -6.0 + 12.0 * smooth(cycle(t, 3.0));
    let ts = base.pre_concat(rotate_at(angle, 190.0, 186.0));
    pen.stroke(
        curve(
            (190.0, 186.0),
            &[
                [230.0, 188.0, 244.0, 206.0, 240.0, 232.0],
                [237.0, 252.0, 220.0, 256.0, 216.0, 244.0],
            ],
        ),
        ts,
        12.0,
        GOLD,
        1.0,
    );
}

fn walking(pen: &mut Pen, base: Transform, t: f32) {
    // Little bounce while walking.
    let bob = -2.0 * tri(cycle(t, 0.45));
    let ts = base.pre_concat(Transform::from_translate(0.0, bob));

    // Tail.
    let angle = -8.0 + 16.0 * tri(cycle(t, 1.8));
    pen.stroke(
        curve((100.0, 134.0), &[[76.0, 132.0, 64.0, 112.0, 70.0, 92.0]]),
        ts.pre_concat(rotate_at(angle, 100.0, 134.0)),
        10.0,
        GOLD,
        1.0,
    );

    // Legs: two pairs, half a step apart.
    for (x, offset) in [(108.0_f32, 0.0_f32), (192.0, 0.0), (124.0, 0.45), (176.0, 0.45)] {
        let a = -22.0 + 44.0 * tri(cycle(t + offset, 0.9));
        pen.stroke(
            line(x, 156.0, x, 190.0),
            ts.pre_concat(rotate_at(a, x, 156.0)),
            11.0,
            GOLD,
            1.0,
        );
    }

    // Body, neck, head, ears and eye.
    pen.fill(ellipse(150.0, 140.0, 54.0, 26.0), ts, GOLD, 1.0);
    pen.stroke(line(190.0, 136.0, 206.0, 118.0), ts, 26.0, GOLD, 1.0);
    pen.fill(circle(208.0, 116.0, 22.0), ts, GOLD, 1.0);
    pen.fill(poly(&[(192.0, 102.0), (194.0, 76.0), (208.0, 96.0)]), ts, GOLD, 1.0);
    pen.fill(poly(&[(210.0, 96.0), (226.0, 76.0), (226.0, 104.0)]), ts, GOLD, 1.0);
    pen.fill(circle(216.0, 112.0, 3.5), ts, BLACK, 1.0);
}

fn agitated(pen: &mut Pen, base: Transform, t: f32) {
    // Alarm marks above the head, blinking.
    let p = tri(cycle(t, 0.4));
    pen.stroke(line(150.0, 20.0, 150.0, 36.0), base, 4.0, GOLD, 1.0 - p);
    pen.stroke(line(124.0, 28.0, 132.0, 40.0), base, 4.0, GOLD, p);
    pen.stroke(line(176.0, 28.0, 168.0, 40.0), base, 4.0, GOLD, p);

    // The whole cat trembles sideways.
    let jitter = keys(
        cycle(t, 0.14),
        &[(0.0, 0.0), (1.0 / 3.0, 1.5), (2.0 / 3.0, -1.5), (1.0, 0.0)],
    );
    let ts = base.pre_concat(Transform::from_translate(jitter, 0.0));

    sitting_body(pen, ts);

    // Ears twitch, one half a cycle after the other.
    let left = keys(cycle(t, 0.5), &[(0.0, 0.0), (0.1, -10.0), (0.2, 0.0), (1.0, 0.0)]);
    let right = keys(cycle(t + 0.25, 0.5), &[(0.0, 0.0), (0.1, 10.0), (0.2, 0.0), (1.0, 0.0)]);
    pen.fill(poly(&EAR_LEFT), ts.pre_concat(rotate_at(left, 134.0, 86.0)), GOLD, 1.0);
    pen.fill(poly(&EAR_RIGHT), ts.pre_concat(rotate_at(right, 166.0, 86.0)), GOLD, 1.0);

    // Wide open eyes.
    pen.fill(ellipse(138.0, 106.0, 5.5, 9.0), ts, BLACK, 1.0);
    pen.fill(ellipse(162.0, 106.0, 5.5, 9.0), ts, BLACK, 1.0);

    // Fast, raised tail.
    let angle = -28.0 + 28.0 * smooth(cycle(t, 0.55));
    pen.stroke(
        curve(
            (190.0, 186.0),
            &[
                [220.0, 188.0, 240.0, 178.0, 254.0, 158.0],
                [262.0, 146.0, 266.0, 138.0, 270.0, 126.0],
            ],
        ),
        ts.pre_concat(rotate_at(angle, 190.0, 186.0)),
        12.0,
        GOLD,
        1.0,
    );
}

/// Body and head shared by the sitting poses (Awake and Agitated).
fn sitting_body(pen: &mut Pen, ts: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(108.0, 190.0);
    pb.cubic_to(106.0, 158.0, 120.0, 130.0, 150.0, 126.0);
    pb.cubic_to(180.0, 130.0, 194.0, 158.0, 192.0, 190.0);
    pb.close();
    pen.fill(pb.finish(), ts, GOLD, 1.0);
    pen.fill(ellipse(150.0, 104.0, 34.0, 30.0), ts, GOLD, 1.0);
}

/// A small "z" drawn with strokes (no font needed). (x, y) is the baseline center.
fn draw_z(pen: &mut Pen, ts: Transform, x: f32, y: f32, size: f32, alpha: f32) {
    let half_width = size * 0.25;
    let height = size * 0.55;
    let mut pb = PathBuilder::new();
    pb.move_to(x - half_width, y - height);
    pb.line_to(x + half_width, y - height);
    pb.line_to(x - half_width, y);
    pb.line_to(x + half_width, y);
    pen.stroke(pb.finish(), ts, size * 0.1, GOLD, alpha);
}

// ---------------------------------------------------------------- drawing helpers

struct Pen<'a> {
    pixmap: &'a mut Pixmap,
    accent: Rgb,
}

impl Pen<'_> {
    fn resolve(&self, color: Rgb) -> Rgb {
        if color == GOLD { self.accent } else { color }
    }

    fn fill(&mut self, path: Option<Path>, ts: Transform, color: Rgb, alpha: f32) {
        let Some(path) = path else {
            return;
        };
        let color = self.resolve(color);
        self.pixmap
            .fill_path(&path, &paint(color, alpha), FillRule::Winding, ts, None);
    }

    fn stroke(&mut self, path: Option<Path>, ts: Transform, width: f32, color: Rgb, alpha: f32) {
        let Some(path) = path else {
            return;
        };
        let color = self.resolve(color);
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint(color, alpha), &stroke, ts, None);
    }
}

fn paint(color: Rgb, alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    p.set_color_rgba8(color.0, color.1, color.2, a);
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

fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    pb.finish()
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Path> {
    PathBuilder::from_oval(Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0)?)
}

fn circle(cx: f32, cy: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(cx, cy, r)
}

/// An open path made of cubic segments: [c1x, c1y, c2x, c2y, x, y].
fn curve(start: (f32, f32), segments: &[[f32; 6]]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(start.0, start.1);
    for s in segments {
        pb.cubic_to(s[0], s[1], s[2], s[3], s[4], s[5]);
    }
    pb.finish()
}

/// Rotation by `deg` degrees around (cx, cy).
fn rotate_at(deg: f32, cx: f32, cy: f32) -> Transform {
    let (s, c) = deg.to_radians().sin_cos();
    Transform::from_row(c, s, -s, c, cx - c * cx + s * cy, cy - s * cx - c * cy)
}

// ---------------------------------------------------------------- animation helpers

/// Position inside a repeating cycle, from 0.0 to 1.0.
fn cycle(t: f32, period: f32) -> f32 {
    (t / period).rem_euclid(1.0)
}

/// 0 -> 1 -> 0 in a straight line over one cycle.
fn tri(p: f32) -> f32 {
    if p < 0.5 {
        p * 2.0
    } else {
        2.0 - p * 2.0
    }
}

/// 0 -> 1 -> 0 with soft ends (ease in and out) over one cycle.
fn smooth(p: f32) -> f32 {
    0.5 - 0.5 * (p * TAU).cos()
}

/// Linear keyframes: `keys` are (time 0..1, value) pairs sorted by time.
fn keys(p: f32, keys: &[(f32, f32)]) -> f32 {
    if p <= keys[0].0 {
        return keys[0].1;
    }
    for pair in keys.windows(2) {
        let (t0, v0) = pair[0];
        let (t1, v1) = pair[1];
        if p <= t1 {
            return v0 + (v1 - v0) * (p - t0) / (t1 - t0);
        }
    }
    keys[keys.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_wraps_into_unit_interval() {
        assert!((cycle(0.0, 2.0) - 0.0).abs() < 1e-6);
        assert!((cycle(1.0, 2.0) - 0.5).abs() < 1e-6);
        assert!((cycle(2.0, 2.0) - 0.0).abs() < 1e-6);
        assert!((cycle(-0.5, 2.0) - 0.75).abs() < 1e-6);
    }

    #[test]
    fn tri_peaks_at_midpoint() {
        assert!((tri(0.0) - 0.0).abs() < 1e-6);
        assert!((tri(0.25) - 0.5).abs() < 1e-6);
        assert!((tri(0.5) - 1.0).abs() < 1e-6);
        assert!((tri(0.75) - 0.5).abs() < 1e-6);
        assert!((tri(1.0) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn smooth_eases_between_zero_and_one() {
        assert!(smooth(0.0).abs() < 1e-6);
        assert!((smooth(0.5) - 1.0).abs() < 1e-6);
        assert!(smooth(1.0).abs() < 1e-6);
    }

    #[test]
    fn keys_interpolates_and_clamps() {
        let track = [(0.2, 10.0), (0.6, 30.0), (0.8, 20.0)];
        assert_eq!(keys(0.0, &track), 10.0);
        assert!((keys(0.4, &track) - 20.0).abs() < 1e-5);
        assert!((keys(0.7, &track) - 25.0).abs() < 1e-5);
        assert_eq!(keys(1.0, &track), 20.0);
    }

    #[test]
    fn draw_cat_renders_all_states() {
        for state in [State::Sleeping, State::Awake, State::Walking, State::Agitated] {
            let mut pixmap = Pixmap::new(300, 300).expect("valid pixmap");
            draw_cat(&mut pixmap, &state, 2.5, 150.0, 190.0, 1.0);
            let drawn = pixmap.pixels().iter().any(|p| p.alpha() > 0);
            assert!(drawn, "expected visible pixels for state {state:?}");
        }
    }
}
