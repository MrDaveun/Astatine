//! Embedded-font text rendering with glyph caching via `fontdue`.

use std::collections::HashMap;

use fontdue::{Font, FontSettings, Metrics};
use tiny_skia::Pixmap;

const FONT_BYTES: &[u8] = include_bytes!("../../assets/Poppins-Regular.ttf");
const MAX_CACHE_ENTRIES: usize = 512;

struct CachedGlyph {
    metrics: Metrics,
    bitmap: Box<[u8]>,
}

/// Renders anti-aliased text onto a `tiny_skia::Pixmap` using an embedded font
/// and caches rasterized glyphs to avoid per-frame allocations.
pub struct TextRenderer {
    font: Font,
    cache: HashMap<(char, u32), CachedGlyph>,
    cap_heights: Vec<(u32, f32)>,
}

impl TextRenderer {
    /// Creates a new renderer from the embedded `Poppins-Regular.ttf` font.
    pub fn new() -> Result<Self, String> {
        let font = Font::from_bytes(FONT_BYTES, FontSettings::default())
            .map_err(|err| format!("failed to load embedded font: {err}"))?;
        Ok(Self {
            font,
            cache: HashMap::new(),
            cap_heights: Vec::with_capacity(8),
        })
    }

    /// Returns the total horizontal advance width of `text` at `size` px.
    pub fn measure(&mut self, text: &str, size: f32) -> f32 {
        let mut width = 0.0;
        for ch in text.chars() {
            width += self.glyph(ch, size).metrics.advance_width;
        }
        width
    }

    /// Computes a consistent baseline `y` that optically centers uppercase
    /// letters and digits inside a container of height `container_height`.
    pub fn centered_baseline(&mut self, container_height: f32, size: f32) -> f32 {
        let key = size_key(size);
        let cap_height = if let Some(&(_, h)) = self.cap_heights.iter().find(|&&(k, _)| k == key) {
            h
        } else {
            let h = self.glyph('H', size).metrics.height as f32;
            let resolved = if h > 0.0 {
                h
            } else {
                self.font
                    .horizontal_line_metrics(size)
                    .map(|m| m.ascent * 0.72)
                    .unwrap_or(size * 0.72)
            };
            self.cap_heights.push((key, resolved));
            resolved
        };
        (container_height + cap_height) * 0.5
    }

    /// Draws `text` starting at horizontal position `x`, optically centered
    /// vertically inside `container_height`, using RGBA `color`.
    pub fn draw_centered_y(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        container_height: f32,
        size: f32,
        color: (u8, u8, u8, u8),
    ) {
        let baseline_y = self.centered_baseline(container_height, size);
        self.draw_baseline(pixmap, text, x, baseline_y, size, color);
    }

    /// Draws `text` starting at `(x, baseline_y)` using RGBA `color`.
    pub fn draw_baseline(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        baseline_y: f32,
        size: f32,
        color: (u8, u8, u8, u8),
    ) {
        let w = pixmap.width() as i32;
        self.draw_baseline_clipped(pixmap, text, x, baseline_y, size, color, 0, w);
    }

    /// Draws `text` clipped horizontally to `[clip_left, clip_right)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_baseline_clipped(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        baseline_y: f32,
        size: f32,
        color: (u8, u8, u8, u8),
        clip_left: i32,
        clip_right: i32,
    ) {
        let pm_w = pixmap.width() as i32;
        let pm_h = pixmap.height() as i32;
        let base_y = baseline_y.round() as i32;
        let left = clip_left.max(0);
        let right = clip_right.min(pm_w);
        if left >= right || color.3 == 0 {
            return;
        }
        let mut cursor_x = x;

        for ch in text.chars() {
            let glyph = self.glyph(ch, size);
            let m = &glyph.metrics;

            if m.width > 0 && m.height > 0 {
                let gx = cursor_x.round() as i32 + m.xmin;
                let gy = base_y - m.height as i32 - m.ymin;
                blit_glyph(
                    pixmap.data_mut(),
                    pm_w,
                    pm_h,
                    left,
                    right,
                    &glyph.bitmap,
                    m.width as i32,
                    m.height as i32,
                    gx,
                    gy,
                    color,
                );
            }

            cursor_x += m.advance_width;
        }
    }

    fn glyph(&mut self, ch: char, size: f32) -> &CachedGlyph {
        let key = (ch, size_key(size));
        if self.cache.len() >= MAX_CACHE_ENTRIES && !self.cache.contains_key(&key) {
            self.cache.clear();
        }
        self.cache.entry(key).or_insert_with(|| {
            let (metrics, bitmap) = self.font.rasterize(ch, size);
            CachedGlyph {
                metrics,
                bitmap: bitmap.into_boxed_slice(),
            }
        })
    }
}

fn size_key(size: f32) -> u32 {
    (size.max(0.0) * 100.0).round() as u32
}

/// Alpha-blends a grayscale coverage bitmap onto a premultiplied RGBA8 buffer.
#[allow(clippy::too_many_arguments)]
fn blit_glyph(
    dst: &mut [u8],
    dst_w: i32,
    dst_h: i32,
    clip_left: i32,
    clip_right: i32,
    bitmap: &[u8],
    gw: i32,
    gh: i32,
    gx: i32,
    gy: i32,
    color: (u8, u8, u8, u8),
) {
    let (cr, cg, cb, ca) = (
        color.0 as u32,
        color.1 as u32,
        color.2 as u32,
        color.3 as u32,
    );
    if ca == 0 {
        return;
    }

    let x_start = 0.max(clip_left - gx);
    let y_start = 0.max(-gy);
    let x_end = gw.min(clip_right - gx);
    let y_end = gh.min(dst_h - gy);

    for row in y_start..y_end {
        let dy = (gy + row) as usize;
        let src_row = (row * gw) as usize;
        let dst_row = dy * dst_w as usize;

        for col in x_start..x_end {
            let cov = bitmap[src_row + col as usize] as u32;
            if cov == 0 {
                continue;
            }
            let sa = if ca == 255 {
                cov
            } else {
                (cov * ca + 127) / 255
            };
            if sa == 0 {
                continue;
            }

            let sr = (cr * sa + 127) / 255;
            let sg = (cg * sa + 127) / 255;
            let sb = (cb * sa + 127) / 255;
            let inv = 255 - sa;

            let idx = (dst_row + (gx + col) as usize) * 4;
            dst[idx] = (sr + (dst[idx] as u32 * inv + 127) / 255).min(255) as u8;
            dst[idx + 1] = (sg + (dst[idx + 1] as u32 * inv + 127) / 255).min(255) as u8;
            dst[idx + 2] = (sb + (dst[idx + 2] as u32 * inv + 127) / 255).min(255) as u8;
            dst[idx + 3] = (sa + (dst[idx + 3] as u32 * inv + 127) / 255).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_embedded_font_and_measures_text() {
        let mut renderer = TextRenderer::new().expect("embedded font should load");
        assert_eq!(renderer.measure("", 14.0), 0.0);

        let short = renderer.measure("12", 14.0);
        let long = renderer.measure("12:34", 14.0);
        assert!(short > 0.0);
        assert!(long > short);
    }

    #[test]
    fn caches_rasterized_glyphs() {
        let mut renderer = TextRenderer::new().expect("embedded font should load");
        renderer.measure("AAA", 14.0);
        let after_first = renderer.cache.len();
        assert_eq!(after_first, 1);

        renderer.measure("AAA", 14.0);
        assert_eq!(renderer.cache.len(), after_first);
    }

    #[test]
    fn draws_visible_pixels_and_clips_out_of_bounds() {
        let mut renderer = TextRenderer::new().expect("embedded font should load");
        let mut pixmap = Pixmap::new(120, 40).expect("valid pixmap");

        renderer.draw_centered_y(&mut pixmap, "12:34", 20.0, 40.0, 15.0, (255, 255, 255, 255));
        assert!(pixmap.pixels().iter().any(|p| p.alpha() > 0));

        // Drawing outside the pixmap bounds must clip cleanly without panicking.
        renderer.draw_centered_y(&mut pixmap, "CLIP", -20.0, 40.0, 15.0, (255, 255, 255, 255));
        renderer.draw_centered_y(&mut pixmap, "CLIP", 110.0, 40.0, 15.0, (255, 255, 255, 255));
    }
}
