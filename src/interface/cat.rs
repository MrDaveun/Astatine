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
use crate::data::config::AnimationsConfig;

type Rgb = (u8, u8, u8);

const GOLD: Rgb = (212, 175, 55); // #D4AF37
const BLACK: Rgb = (0, 0, 0);

const EAR_LEFT: [(f32, f32); 3] = [(120.0, 94.0), (112.0, 50.0), (148.0, 78.0)];
const EAR_RIGHT: [(f32, f32); 3] = [(180.0, 94.0), (188.0, 50.0), (152.0, 78.0)];

const TRANSITION_DURATION: f32 = 0.42;

/// Tracks smooth transitions between cat [`State`] poses (zero heap allocations).
#[derive(Debug, Clone, Copy)]
pub struct CatAnimator {
    from: State,
    to: State,
    /// Normalized transition progress in `0.0..=1.0`.
    progress: f32,
}

impl CatAnimator {
    pub fn new(initial: State) -> Self {
        Self {
            from: initial,
            to: initial,
            progress: 1.0,
        }
    }

    pub fn set_target(&mut self, next: State, anim_enabled: bool) {
        if next == self.to {
            return;
        }
        if !anim_enabled {
            self.from = next;
            self.to = next;
            self.progress = 1.0;
            return;
        }
        // Start from the visually dominant pose if interrupting a transition mid-way.
        self.from = if self.progress >= 0.5 {
            self.to
        } else {
            self.from
        };
        self.to = next;
        self.progress = 0.0;
    }

    pub fn snap(&mut self) {
        self.from = self.to;
        self.progress = 1.0;
    }

    pub fn advance(&mut self, dt_secs: f32, anim_cfg: AnimationsConfig) {
        if !anim_cfg.enabled {
            self.snap();
            return;
        }
        if self.progress >= 1.0 {
            return;
        }
        let speed = anim_cfg.speed.clamp(0.25, 3.0);
        let dt = dt_secs.clamp(0.0, 0.1) * speed;
        self.progress = (self.progress + dt / TRANSITION_DURATION).min(1.0);
        if self.progress >= 1.0 {
            self.from = self.to;
        }
    }

    pub fn is_transitioning(&self) -> bool {
        self.progress < 1.0 && self.from != self.to
    }
}

/// Draws the cat for `state` at animation time `time` (seconds) using default gold.
/// (`x`, `y`) is where the cat's feet center lands on the pixmap.
#[allow(dead_code)]
pub fn draw_cat(pixmap: &mut Pixmap, state: &State, time: f32, x: f32, y: f32, scale: f32) {
    draw_cat_colored(pixmap, state, time, x, y, scale, GOLD);
}

/// Draws the cat using a custom `accent` RGB color.
#[cfg_attr(not(test), allow(dead_code))]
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
    let mut pen = Pen {
        pixmap,
        accent,
        alpha_mul: 1.0,
    };
    draw_pose(&mut pen, *state, base, time);
}

/// Draws the cat with smooth animated transitions between states.
pub fn draw_cat_animated(
    pixmap: &mut Pixmap,
    anim: &CatAnimator,
    time: f32,
    x: f32,
    y: f32,
    scale: f32,
    accent: Rgb,
) {
    let base = Transform::from_row(scale, 0.0, 0.0, scale, x - 150.0 * scale, y - 190.0 * scale);
    let mut pen = Pen {
        pixmap,
        accent,
        alpha_mul: 1.0,
    };

    if !anim.is_transitioning() {
        draw_pose(&mut pen, anim.to, base, time);
        return;
    }

    let p = ease_in_out_cubic(anim.progress);

    // Pure geometric morph between Awake and Agitated (shared sitting silhouette).
    match (anim.from, anim.to) {
        (State::Awake, State::Agitated) => {
            sitting_morph(&mut pen, base, time, p);
            return;
        }
        (State::Agitated, State::Awake) => {
            sitting_morph(&mut pen, base, time, 1.0 - p);
            return;
        }
        _ => {}
    }

    // Articulated squash-and-stretch hop handoff between distinct silhouettes.
    let raw_p = anim.progress;
    let hop = (raw_p * std::f32::consts::PI).sin();

    // Directional nudge so moving poses feel physically propelled.
    let dir_x = match (anim.from, anim.to) {
        (State::Sleeping, State::Walking) | (State::Awake, State::Walking) => 8.0,
        (State::Walking, State::Sleeping) | (State::Walking, State::Awake) => -6.0,
        _ => 0.0,
    };

    // Outgoing pose crouches, hops upward, and fades cleanly before midpoint.
    let out_alpha = (1.0 - (raw_p / 0.50)).clamp(0.0, 1.0);
    if out_alpha > 0.02 {
        let sx = lerp(1.0, 1.08, hop * 0.8) * lerp(1.0, 0.88, p);
        let sy = lerp(1.0, 0.84, (raw_p / 0.35).clamp(0.0, 1.0)) * lerp(1.0, 1.06, p);
        let dy = -16.0 * hop;
        let dx = dir_x * p;
        let ts = base.pre_concat(pivot_transform(150.0, 190.0, sx, sy, dx, dy));
        pen.alpha_mul = out_alpha;
        draw_pose(&mut pen, anim.from, ts, time);
    }

    // Incoming pose descends with a subtle elastic landing bounce.
    let in_t = ((raw_p - 0.28) / 0.72).clamp(0.0, 1.0);
    if in_t > 0.01 {
        let settle = ease_out_back(in_t);
        let sx = lerp(0.90, 1.0, settle);
        let sy = lerp(1.10, 1.0, settle) - 0.08 * (1.0 - in_t) * hop;
        let dy = -18.0 * (1.0 - ease_out_quint(in_t));
        let dx = -dir_x * (1.0 - ease_out_quint(in_t));
        let ts = base.pre_concat(pivot_transform(150.0, 190.0, sx, sy, dx, dy));
        pen.alpha_mul = (in_t / 0.55).clamp(0.0, 1.0);
        draw_pose(&mut pen, anim.to, ts, time);
    }
}

fn draw_pose(pen: &mut Pen, state: State, base: Transform, t: f32) {
    match state {
        State::Sleeping => sleeping(pen, base, t),
        State::Awake => sitting_morph(pen, base, t, 0.0),
        State::Walking => walking(pen, base, t),
        State::Agitated => sitting_morph(pen, base, t, 1.0),
    }
}

// ---------------------------------------------------------------- states

fn sleeping(pen: &mut Pen, base: Transform, t: f32) {
    // Normalized scale so the curled cat matches the visual weight of sitting/walking poses.
    let pose = base.pre_concat(pivot_transform(150.0, 190.0, 1.26, 1.26, -10.0, 0.0));

    // Breathing: gentle vertical expansion anchored on the ground.
    let breathe = 1.0 + 0.045 * smooth(cycle(t, 3.2));
    let ts = pose.pre_concat(Transform::from_row(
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

    // Tucked curled tail (stays comfortably inside the bar's left cat zone).
    pen.stroke(
        curve((220.0, 186.0), &[[238.0, 190.0, 249.0, 186.0, 255.0, 174.0]]),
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

    // Floating "z"s: three of them rising cleanly above the sleeping head.
    for (i, size) in [20.0_f32, 25.0, 30.0].into_iter().enumerate() {
        let begin = i as f32;
        if t < begin {
            continue;
        }
        let p = cycle(t - begin, 3.0);
        draw_z(pen, base, 108.0 + 16.0 * p, 102.0 - 40.0 * p, size, tri(p));
    }
}

/// Shared sitting pose that smoothly morphs between `Awake` (`ag = 0.0`) and `Agitated` (`ag = 1.0`).
fn sitting_morph(pen: &mut Pen, base: Transform, t: f32, ag: f32) {
    // Alarm marks above the head (tighter vertical placement to stay cleanly inside the bar).
    if ag > 0.01 {
        let p = tri(cycle(t, 0.4));
        pen.stroke(line(150.0, 28.0, 150.0, 42.0), base, 4.0, GOLD, (1.0 - p) * ag);
        pen.stroke(line(124.0, 34.0, 132.0, 45.0), base, 4.0, GOLD, p * ag);
        pen.stroke(line(176.0, 34.0, 168.0, 45.0), base, 4.0, GOLD, p * ag);
    }

    // Sideways tremble ramps in smoothly with agitation.
    let jitter = keys(
        cycle(t, 0.14),
        &[(0.0, 0.0), (1.0 / 3.0, 1.5), (2.0 / 3.0, -1.5), (1.0, 0.0)],
    ) * ag;
    let ts = base.pre_concat(Transform::from_translate(jitter, 0.0));

    sitting_body(pen, ts);

    // Ears twitch more actively as agitation increases.
    let left_twitch = keys(cycle(t, 0.5), &[(0.0, 0.0), (0.1, -10.0), (0.2, 0.0), (1.0, 0.0)]) * ag;
    let right_twitch =
        keys(cycle(t + 0.25, 0.5), &[(0.0, 0.0), (0.1, 10.0), (0.2, 0.0), (1.0, 0.0)]) * ag;
    pen.fill(
        poly(&EAR_LEFT),
        ts.pre_concat(rotate_at(left_twitch, 134.0, 86.0)),
        GOLD,
        1.0,
    );
    pen.fill(
        poly(&EAR_RIGHT),
        ts.pre_concat(rotate_at(right_twitch, 166.0, 86.0)),
        GOLD,
        1.0,
    );

    // Eyes widen from calm blinking ovals to alert wide eyes.
    let blink_ry = keys(cycle(t, 4.0), &[(0.0, 7.0), (0.94, 7.0), (0.97, 0.6), (1.0, 7.0)]);
    let eye_rx = lerp(4.0, 5.5, ag);
    let eye_ry = lerp(blink_ry, 9.0, ag);
    pen.fill(ellipse(138.0, 106.0, eye_rx, eye_ry), ts, BLACK, 1.0);
    pen.fill(ellipse(162.0, 106.0, eye_rx, eye_ry), ts, BLACK, 1.0);

    // Tail morphs smoothly from a calm curled resting arc (no bar-bottom clipping)
    // to a raised, fast-wagging alert tail.
    let calm_angle = -5.0 + 10.0 * smooth(cycle(t, 3.0));
    let alert_angle = -24.0 + 24.0 * smooth(cycle(t, 0.55));
    let angle = lerp(calm_angle, alert_angle, ag);
    let tail = curve(
        (190.0, lerp(185.0, 186.0, ag)),
        &[
            [
                lerp(220.0, 218.0, ag),
                lerp(188.0, 186.0, ag),
                lerp(240.0, 238.0, ag),
                lerp(182.0, 174.0, ag),
                lerp(246.0, 250.0, ag),
                lerp(162.0, 152.0, ag),
            ],
            [
                lerp(250.0, 258.0, ag),
                lerp(148.0, 138.0, ag),
                lerp(242.0, 260.0, ag),
                lerp(138.0, 128.0, ag),
                lerp(232.0, 262.0, ag),
                lerp(144.0, 118.0, ag),
            ],
        ],
    );
    pen.stroke(
        tail,
        ts.pre_concat(rotate_at(angle, 190.0, 185.0)),
        12.0,
        GOLD,
        1.0,
    );
}

fn walking(pen: &mut Pen, base: Transform, t: f32) {
    // Normalized scale & centering so walking cat matches Awake's height and head size.
    let bob = -2.2 * tri(cycle(t, 0.45));
    let ts = base.pre_concat(pivot_transform(150.0, 190.0, 1.14, 1.14, -6.0, bob));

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

    // Body, neck, enlarged matching head, ears, and eye.
    pen.fill(ellipse(150.0, 140.0, 54.0, 27.0), ts, GOLD, 1.0);
    pen.stroke(line(190.0, 134.0, 206.0, 114.0), ts, 27.0, GOLD, 1.0);
    pen.fill(circle(208.0, 112.0, 25.5), ts, GOLD, 1.0);
    pen.fill(poly(&[(192.0, 98.0), (194.0, 72.0), (208.0, 92.0)]), ts, GOLD, 1.0);
    pen.fill(poly(&[(210.0, 92.0), (226.0, 72.0), (228.0, 100.0)]), ts, GOLD, 1.0);
    pen.fill(circle(216.0, 108.0, 3.8), ts, BLACK, 1.0);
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
    alpha_mul: f32,
}

impl Pen<'_> {
    fn resolve(&self, color: Rgb) -> Rgb {
        if color == GOLD { self.accent } else { color }
    }

    fn fill(&mut self, path: Option<Path>, ts: Transform, color: Rgb, alpha: f32) {
        let Some(path) = path else {
            return;
        };
        let a = alpha * self.alpha_mul;
        if a <= 0.005 {
            return;
        }
        let color = self.resolve(color);
        self.pixmap
            .fill_path(&path, &paint(color, a), FillRule::Winding, ts, None);
    }

    fn stroke(&mut self, path: Option<Path>, ts: Transform, width: f32, color: Rgb, alpha: f32) {
        let Some(path) = path else {
            return;
        };
        let a = alpha * self.alpha_mul;
        if a <= 0.005 {
            return;
        }
        let color = self.resolve(color);
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint(color, a), &stroke, ts, None);
    }
}

fn pivot_transform(px: f32, py: f32, sx: f32, sy: f32, dx: f32, dy: f32) -> Transform {
    Transform::from_row(
        sx,
        0.0,
        0.0,
        sy,
        px * (1.0 - sx) + dx,
        py * (1.0 - sy) + dy,
    )
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
    }
}

fn ease_out_quint(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv * inv * inv
}

fn ease_out_back(t: f32) -> f32 {
    let c1 = 1.70158_f32;
    let c3 = c1 + 1.0;
    let x = t.clamp(0.0, 1.0) - 1.0;
    1.0 + c3 * x * x * x + c1 * x * x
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

    #[test]
    fn cat_animator_transitions_smoothly_and_settles() {
        let anim_cfg = AnimationsConfig::default();
        let mut anim = CatAnimator::new(State::Sleeping);
        assert!(!anim.is_transitioning());

        anim.set_target(State::Walking, true);
        assert!(anim.is_transitioning());

        let mut pixmap = Pixmap::new(300, 300).expect("valid pixmap");
        draw_cat_animated(&mut pixmap, &anim, 1.2, 150.0, 190.0, 1.0, GOLD);
        assert!(pixmap.pixels().iter().any(|p| p.alpha() > 0));

        for _ in 0..20 {
            anim.advance(0.03, anim_cfg);
        }
        assert!(!anim.is_transitioning());

        // Awake -> Agitated morphs continuously without error.
        anim.set_target(State::Awake, true);
        anim.snap();
        anim.set_target(State::Agitated, true);
        anim.advance(0.2, anim_cfg);
        assert!(anim.is_transitioning());
        let mut morph_pm = Pixmap::new(300, 300).expect("valid pixmap");
        draw_cat_animated(&mut morph_pm, &anim, 1.5, 150.0, 190.0, 1.0, GOLD);
        assert!(morph_pm.pixels().iter().any(|p| p.alpha() > 0));
    }

    #[test]
    fn cat_states_fit_inside_bar_zone() {
        let mut anim = CatAnimator::new(State::Sleeping);
        for state in [State::Sleeping, State::Awake, State::Walking, State::Agitated] {
            anim.set_target(state, false);
            let mut pixmap = Pixmap::new(50, 34).expect("valid pixmap");
            draw_cat_animated(&mut pixmap, &anim, 2.2, 26.0, 26.5, 0.13, GOLD);
            let mut max_x = 0u32;
            let mut min_y = 34u32;
            let mut max_y = 0u32;
            for y in 0..34 {
                for x in 0..50 {
                    if pixmap.pixel(x, y).is_some_and(|p| p.alpha() > 0) {
                        max_x = max_x.max(x);
                        min_y = min_y.min(y);
                        max_y = max_y.max(y);
                    }
                }
            }
            assert!(max_x < 46, "{state:?} extends too close to metrics pill (max_x={max_x})");
            assert!(min_y >= 2, "{state:?} clips top edge (min_y={min_y})");
            assert!(max_y <= 31, "{state:?} clips bottom edge (max_y={max_y})");
        }
    }
}
