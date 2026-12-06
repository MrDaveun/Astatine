use std::fmt::Write as _;
use std::time::{Duration, Instant};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::EventLoop,
        calloop_wayland_source::WaylandSource,
        client::{
            globals::registry_queue_init,
            protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
            Connection, QueueHandle,
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        pointer::{PointerEvent, PointerEventKind, PointerHandler, BTN_LEFT},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

use super::cat::draw_cat;
use super::island::Island;
use super::pixels::rgba_to_argb;
use super::text::TextRenderer;
use crate::data::cat::{state_cat, State};
use crate::data::clock::clock_time;
use crate::data::cpu::CpuSampler;
use crate::data::ram::ram_percent;

// ---- Bar measurements (in pixels) ----
const HEIGHT: u32 = 40;
const MARGIN_TOP: i32 = 8;
const MARGIN_SIDES: i32 = 12;
const PADDING_X: f32 = 18.0;
const METRICS_START_X: f32 = 66.0;
const METRIC_GAP: f32 = 14.0;
const LABEL_VALUE_GAP: f32 = 5.0;
const ISLAND_MARGIN_X: f32 = 16.0;
const RADIUS: f32 = 14.0;

// ---- Cat placement: (CAT_X, CAT_BASE_Y) is where the cat's feet land ----
const CAT_X: f32 = 34.0;
const CAT_BASE_Y: f32 = 29.0;
const CAT_SCALE: f32 = 0.15;

// ---- Typography ----
const CLOCK_FONT_SIZE: f32 = 15.0;
const METRIC_FONT_SIZE: f32 = 13.5;

// ---- Colors (RGBA) ----
const BACKGROUND: (u8, u8, u8, u8) = (18, 18, 18, 170);
const TEXT_LIGHT: (u8, u8, u8, u8) = (242, 242, 242, 255);
const TEXT_GOLD: (u8, u8, u8, u8) = (212, 175, 55, 255); // #D4AF37

/// Bar state. Holds everything the window needs.
struct Bar {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    pointer: Option<wl_pointer::WlPointer>,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    width: u32,
    height: u32,
    pixmap: Option<Pixmap>,
    text: TextRenderer,
    island: Island,
    exit: bool,
    configured: bool,
    start: Instant,
    last_draw: Instant,
    last_sample: Instant,
    cpu: CpuSampler,
    cat_state: State,
    clock_text: String,
    cpu_text: String,
    ram_text: String,
}

/// Builds the outline of a rectangle with rounded corners.
pub(super) fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let k = 0.552_284_8 * r; // constant that approximates a quarter circle
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Paints the rounded, translucent bar background.
fn paint_background(pixmap: &mut Pixmap) {
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let Some(path) = rounded_rect(0.0, 0.0, w, h, RADIUS) else {
        return;
    };
    let mut paint = Paint::default();
    let (r, g, b, a) = BACKGROUND;
    paint.set_color_rgba8(r, g, b, a);
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

/// Formats a percentage clamped to `0..=100` into `buf` without allocating.
fn format_percent(buf: &mut String, value: f32) {
    buf.clear();
    let pct = value.clamp(0.0, 100.0).round() as u32;
    let _ = write!(buf, "{pct}%");
}

/// Draws CPU/RAM metrics next to the cat on the left and the clock flush-right.
/// Returns the safe horizontal bounds `(min_x, max_x)` available for the center island.
fn paint_side_text(
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    clock: &str,
    cpu_val: &str,
    ram_val: &str,
) -> (f32, f32) {
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;

    // Left metrics right next to the cat: "CPU xx%  RAM xx%".
    let baseline = text.centered_baseline(h, METRIC_FONT_SIZE);
    let cpu_label_w = text.measure("CPU", METRIC_FONT_SIZE);
    let cpu_val_w = text.measure(cpu_val, METRIC_FONT_SIZE);
    let ram_label_w = text.measure("RAM", METRIC_FONT_SIZE);
    let ram_val_w = text.measure(ram_val, METRIC_FONT_SIZE);

    let cpu_label_x = METRICS_START_X;
    let cpu_val_x = cpu_label_x + cpu_label_w + LABEL_VALUE_GAP;
    let ram_label_x = cpu_val_x + cpu_val_w + METRIC_GAP;
    let ram_val_x = ram_label_x + ram_label_w + LABEL_VALUE_GAP;
    let left_end = ram_val_x + ram_val_w;

    text.draw_baseline(pixmap, "CPU", cpu_label_x, baseline, METRIC_FONT_SIZE, TEXT_GOLD);
    text.draw_baseline(pixmap, cpu_val, cpu_val_x, baseline, METRIC_FONT_SIZE, TEXT_LIGHT);
    text.draw_baseline(pixmap, "RAM", ram_label_x, baseline, METRIC_FONT_SIZE, TEXT_GOLD);
    text.draw_baseline(pixmap, ram_val, ram_val_x, baseline, METRIC_FONT_SIZE, TEXT_LIGHT);

    // Flush-right clock.
    let clock_w = text.measure(clock, CLOCK_FONT_SIZE);
    let clock_x = w - PADDING_X - clock_w;
    text.draw_centered_y(pixmap, clock, clock_x, h, CLOCK_FONT_SIZE, TEXT_LIGHT);

    (left_end + ISLAND_MARGIN_X, clock_x - ISLAND_MARGIN_X)
}

/// How often the cat needs a new frame. Calm cats redraw less (saves CPU).
fn frame_interval(state: &State) -> Duration {
    match state {
        State::Sleeping | State::Awake => Duration::from_millis(50),
        State::Walking | State::Agitated => Duration::from_millis(33),
    }
}

impl Bar {
    /// Refreshes CPU, RAM, clock, cat state, and center island (once per second).
    fn sample_metrics(&mut self) {
        let usage = self.cpu.sample();
        self.cat_state = state_cat(usage);
        format_percent(&mut self.cpu_text, usage);
        format_percent(&mut self.ram_text, ram_percent());
        self.clock_text = clock_time();
        self.island.refresh();
    }

    /// Ensures the reusable `Pixmap` matches `(width, height)` and clears it.
    fn ensure_pixmap(&mut self) -> Option<&mut Pixmap> {
        let needs_alloc = self
            .pixmap
            .as_ref()
            .is_none_or(|p| p.width() != self.width || p.height() != self.height);
        if needs_alloc {
            self.pixmap = Pixmap::new(self.width, self.height);
        }
        let pixmap = self.pixmap.as_mut()?;
        pixmap.data_mut().fill(0);
        Some(pixmap)
    }

    /// Draws one frame and sends it to the compositor.
    fn draw(&mut self) {
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 {
            return;
        }
        let elapsed = self.start.elapsed().as_secs_f32();
        if self.ensure_pixmap().is_none() {
            return;
        }
        let Some(pixmap) = self.pixmap.as_mut() else {
            return;
        };
        paint_background(pixmap);
        draw_cat(pixmap, &self.cat_state, elapsed, CAT_X, CAT_BASE_Y, CAT_SCALE);
        let (island_min_x, island_max_x) = paint_side_text(
            pixmap,
            &mut self.text,
            &self.clock_text,
            &self.cpu_text,
            &self.ram_text,
        );
        self.island.draw(
            pixmap,
            &mut self.text,
            w as f32,
            h as f32,
            island_min_x,
            island_max_x,
        );

        let stride = w as i32 * 4;
        let (buffer, canvas) = match self.pool.create_buffer(
            w as i32,
            h as i32,
            stride,
            wl_shm::Format::Argb8888,
        ) {
            Ok(pair) => pair,
            Err(err) => {
                eprintln!("astatine: failed to allocate Wayland buffer: {err}");
                return;
            }
        };
        rgba_to_argb(pixmap.data(), canvas);

        let surface = self.layer.wl_surface();
        surface.damage_buffer(0, 0, w as i32, h as i32);
        if let Err(err) = buffer.attach_to(surface) {
            eprintln!("astatine: failed to attach Wayland buffer: {err}");
            return;
        }
        self.layer.commit();
    }

    /// Called after every wake-up of the event loop: samples system metrics
    /// once per second and redraws when the next frame is due.
    fn tick(&mut self) {
        if !self.configured {
            return;
        }
        if self.last_sample.elapsed() >= Duration::from_secs(1) {
            self.last_sample = Instant::now();
            self.sample_metrics();
        }
        if self.last_draw.elapsed() >= frame_interval(&self.cat_state) {
            self.last_draw = Instant::now();
            self.draw();
        }
    }

    /// How long the event loop may sleep before the next frame is due.
    fn timeout(&self) -> Duration {
        if !self.configured {
            return Duration::from_millis(100);
        }
        let next_frame = frame_interval(&self.cat_state).saturating_sub(self.last_draw.elapsed());
        let next_sample = Duration::from_secs(1).saturating_sub(self.last_sample.elapsed());
        next_frame.min(next_sample)
    }
}

/// Interface entry point: creates the window and runs the event loop.
pub fn run() -> Result<(), String> {
    let text = TextRenderer::new()?;

    let conn = Connection::connect_to_env()
        .map_err(|err| format!("could not connect to Wayland display: {err}"))?;
    let (globals, queue) = registry_queue_init::<Bar>(&conn)
        .map_err(|err| format!("failed to query Wayland globals: {err}"))?;
    let qh = queue.handle();

    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|err| format!("wl_compositor not available: {err}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|err| {
        format!("zwlr_layer_shell_v1 not supported by this compositor: {err}")
    })?;
    let shm = Shm::bind(&globals, &qh).map_err(|err| format!("wl_shm not available: {err}"))?;

    let surface = compositor.create_surface(&qh);
    let layer =
        layer_shell.create_layer_surface(&qh, surface, Layer::Top, Some("astatine"), None);

    // Stuck to the top and stretched across; width 0 = "use the screen's".
    layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
    layer.set_size(0, HEIGHT);
    // Margin order: top, right, bottom, left.
    layer.set_margin(MARGIN_TOP, MARGIN_SIDES, 0, MARGIN_SIDES);
    // Reserve space so windows don't end up under the bar.
    layer.set_exclusive_zone(HEIGHT as i32 + MARGIN_TOP);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.commit();

    let pool = SlotPool::new(1920 * HEIGHT as usize * 4, &shm)
        .map_err(|err| format!("failed to create shared memory pool: {err}"))?;

    let now = Instant::now();
    let mut cpu_text = String::with_capacity(8);
    let mut ram_text = String::with_capacity(8);
    format_percent(&mut cpu_text, 0.0);
    format_percent(&mut ram_text, ram_percent());

    let mut island = Island::new();
    island.refresh();

    let mut bar = Bar {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        pointer: None,
        shm,
        pool,
        layer,
        width: 1920,
        height: HEIGHT,
        pixmap: None,
        text,
        island,
        exit: false,
        configured: false,
        start: now,
        last_draw: now,
        last_sample: now,
        cpu: CpuSampler::new(),
        cat_state: State::Sleeping,
        clock_text: clock_time(),
        cpu_text,
        ram_text,
    };

    // Event loop: Wayland events plus our own wake-ups for animation.
    let mut event_loop: EventLoop<Bar> = EventLoop::try_new()
        .map_err(|err| format!("failed to create event loop: {err}"))?;
    WaylandSource::new(conn, queue)
        .insert(event_loop.handle())
        .map_err(|err| format!("failed to register Wayland source: {err}"))?;

    while !bar.exit {
        let timeout = bar.timeout();
        event_loop
            .dispatch(timeout, &mut bar)
            .map_err(|err| format!("event loop error: {err}"))?;
        bar.tick();
    }

    Ok(())
}

// ---- Wayland handlers ----

impl LayerShellHandler for Bar {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        // The compositor tells us the final size; 0 means "any".
        let (w, h) = configure.new_size;
        if w > 0 {
            self.width = w;
        }
        if h > 0 {
            self.height = h;
        }
        self.configured = true;
        self.last_draw = Instant::now();
        self.draw();
    }
}

impl SeatHandler for Bar {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            match self.seat_state.get_pointer(qh, &seat) {
                Ok(pointer) => self.pointer = Some(pointer),
                Err(err) => eprintln!("astatine: failed to bind Wayland pointer: {err}"),
            }
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer {
            if let Some(pointer) = self.pointer.take() {
                pointer.release();
            }
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for Bar {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        let mut needs_redraw = false;
        for event in events {
            if &event.surface != self.layer.wl_surface() {
                continue;
            }
            let (x, y) = (event.position.0 as f32, event.position.1 as f32);
            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    if self.island.set_hover(Some((x, y))) {
                        needs_redraw = true;
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if self.island.set_hover(None) {
                        needs_redraw = true;
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    if self.island.click(x, y) {
                        needs_redraw = true;
                    }
                }
                _ => {}
            }
        }
        if needs_redraw && self.configured {
            self.last_draw = Instant::now();
            self.draw();
        }
    }
}

impl CompositorHandler for Bar {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Bar {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Bar {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_compositor!(Bar);
delegate_output!(Bar);
delegate_seat!(Bar);
delegate_pointer!(Bar);
delegate_shm!(Bar);
delegate_layer!(Bar);
delegate_registry!(Bar);

impl ProvidesRegistryState for Bar {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_rect_builds_expected_bounds() {
        let path = rounded_rect(0.0, 0.0, 100.0, 40.0, RADIUS).expect("valid path");
        let bounds = path.bounds();
        assert_eq!(bounds.left(), 0.0);
        assert_eq!(bounds.top(), 0.0);
        assert_eq!(bounds.right(), 100.0);
        assert_eq!(bounds.bottom(), 40.0);
    }

    #[test]
    fn paint_background_fills_center_and_rounds_corners() {
        let mut pixmap = Pixmap::new(100, 40).expect("valid pixmap");
        paint_background(&mut pixmap);

        let corner = pixmap.pixel(0, 0).expect("corner pixel");
        assert_eq!(corner.alpha(), 0);

        let center = pixmap.pixel(50, 20).expect("center pixel");
        assert_eq!(center.alpha(), BACKGROUND.3);
        assert!(center.red() > 0 && center.red() <= BACKGROUND.0);
    }

    #[test]
    fn frame_interval_matches_cat_activity() {
        assert_eq!(frame_interval(&State::Sleeping), Duration::from_millis(50));
        assert_eq!(frame_interval(&State::Awake), Duration::from_millis(50));
        assert_eq!(frame_interval(&State::Walking), Duration::from_millis(33));
        assert_eq!(frame_interval(&State::Agitated), Duration::from_millis(33));
    }

    #[test]
    fn format_percent_clamps_and_rounds() {
        let mut buf = String::new();
        format_percent(&mut buf, -5.0);
        assert_eq!(buf, "0%");
        format_percent(&mut buf, 42.6);
        assert_eq!(buf, "43%");
        format_percent(&mut buf, 120.0);
        assert_eq!(buf, "100%");
    }

    #[test]
    fn paint_side_text_places_metrics_left_and_clock_right() {
        let mut renderer = TextRenderer::new().expect("embedded font");
        let mut pixmap = Pixmap::new(1000, HEIGHT).expect("valid pixmap");
        let (min_x, max_x) = paint_side_text(&mut pixmap, &mut renderer, "12:34", "24%", "61%");

        let has_left_metrics = (66..250)
            .any(|x| (0..HEIGHT).any(|y| pixmap.pixel(x, y).is_some_and(|p| p.alpha() > 0)));
        let has_right_clock = (910..990)
            .any(|x| (0..HEIGHT).any(|y| pixmap.pixel(x, y).is_some_and(|p| p.alpha() > 0)));
        let center_empty = (350..650)
            .all(|x| (0..HEIGHT).all(|y| pixmap.pixel(x, y).is_none_or(|p| p.alpha() == 0)));

        assert!(has_left_metrics, "expected CPU/RAM pixels next to the cat on the left");
        assert!(has_right_clock, "expected clock pixels flush-right");
        assert!(center_empty, "expected center reserved for the island");
        assert!(min_x > 140.0 && max_x < 960.0 && max_x > min_x);
    }
}
