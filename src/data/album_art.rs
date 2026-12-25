//! Asynchronous MPRIS album artwork loader, cropper, and Gaussian-like box blur.
//!
//! Reads `mpris:artUrl` from the active MPRIS player without modifying `music.rs`.
//! Supports local `file://` paths directly and remote `http(s)://` URLs via a
//! non-blocking background thread (`curl` when available). Decodes PNG, JPEG,
//! and WebP in pure Rust and pre-blurs into a tiny cached RGBA surface so the
//! Wayland render loop stays fast and never blocks.

use std::fs;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

const ART_W: u32 = 64;
const ART_H: u32 = 64;
const BLUR_RADIUS: usize = 3;
const SHARP_W: u32 = 96;
const SHARP_H: u32 = 96;
const SHARP_BLUR_RADIUS: usize = 1;
const MAX_ART_BYTES: usize = 8 * 1024 * 1024;

/// Pre-cropped RGBA album artwork: a softly blurred copy for the compact pill /
/// ambient bleed, plus a crisp copy (`sharp_rgba`) for the expanded card.
#[derive(Clone, Debug)]
pub struct AlbumArt {
    pub width: u32,
    pub height: u32,
    /// Straight-alpha RGBA bytes (`width * height * 4`).
    pub rgba: Vec<u8>,
    pub sharp_width: u32,
    pub sharp_height: u32,
    /// Lightly softened higher-resolution RGBA bytes (`sharp_width * sharp_height * 4`).
    pub sharp_rgba: Vec<u8>,
}

impl AlbumArt {
    /// Converts raw RGBA pixels into both a smoothly blurred compact cover and a
    /// crisp cover for the expanded music card.
    pub fn from_rgba_blurred(src_rgba: &[u8], src_w: u32, src_h: u32) -> Option<Self> {
        let mut art = resize_and_blur(src_rgba, src_w, src_h, ART_W, ART_H, BLUR_RADIUS, 2)?;
        if let Some(sharp) =
            resize_and_blur(src_rgba, src_w, src_h, SHARP_W, SHARP_H, SHARP_BLUR_RADIUS, 1)
        {
            art.sharp_width = sharp.width;
            art.sharp_height = sharp.height;
            art.sharp_rgba = sharp.rgba;
        }
        Some(art)
    }

    /// Returns `(rgba, width, height)` for the crisp expanded cover, falling back
    /// to the blurred copy if no crisp layer is present.
    pub fn sharp_layer(&self) -> (&[u8], u32, u32) {
        if !self.sharp_rgba.is_empty() && self.sharp_width > 0 && self.sharp_height > 0 {
            (&self.sharp_rgba, self.sharp_width, self.sharp_height)
        } else {
            (&self.rgba, self.width, self.height)
        }
    }
}

/// Queries `mpris:artUrl` from the active MPRIS player, if any.
#[allow(dead_code)]
pub fn current_art_url() -> Option<String> {
    crate::data::music::current_track_and_art(true).1
}

/// Decodes PNG, JPEG, or WebP bytes into a prepared [`AlbumArt`].
pub fn decode_and_prepare(bytes: &[u8]) -> Option<AlbumArt> {
    if bytes.is_empty() || bytes.len() > MAX_ART_BYTES {
        return None;
    }
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    AlbumArt::from_rgba_blurred(img.as_raw(), w, h)
}

/// Center cover-crops, bilinearly resizes to `(dst_w, dst_h)`, and runs a
/// 2-pass separable box blur (close approximation to Gaussian blur).
pub fn blur_and_crop(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    radius: usize,
) -> Option<AlbumArt> {
    resize_and_blur(src_rgba, src_w, src_h, dst_w, dst_h, radius, 2)
}

fn resize_and_blur(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    radius: usize,
    passes: usize,
) -> Option<AlbumArt> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return None;
    }
    let expected = (src_w as usize).checked_mul(src_h as usize)?.checked_mul(4)?;
    if src_rgba.len() < expected {
        return None;
    }

    // Center crop matching the target aspect ratio.
    let src_aspect = src_w as f32 / src_h as f32;
    let dst_aspect = dst_w as f32 / dst_h as f32;
    let (crop_x, crop_y, crop_w, crop_h) = if src_aspect > dst_aspect {
        let cw = src_h as f32 * dst_aspect;
        ((src_w as f32 - cw) * 0.5, 0.0, cw, src_h as f32)
    } else {
        let ch = src_w as f32 / dst_aspect;
        (0.0, (src_h as f32 - ch) * 0.5, src_w as f32, ch)
    };

    let w = dst_w as usize;
    let h = dst_h as usize;
    let mut buf = vec![0u8; w * h * 4];

    for dy in 0..h {
        let v = (dy as f32 + 0.5) / h as f32;
        let sy = (crop_y + v * crop_h - 0.5).clamp(0.0, (src_h - 1) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(src_h as usize - 1);
        let fy = sy - y0 as f32;

        for dx in 0..w {
            let u = (dx as f32 + 0.5) / w as f32;
            let sx = (crop_x + u * crop_w - 0.5).clamp(0.0, (src_w - 1) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(src_w as usize - 1);
            let fx = sx - x0 as f32;

            let i00 = (y0 * src_w as usize + x0) * 4;
            let i10 = (y0 * src_w as usize + x1) * 4;
            let i01 = (y1 * src_w as usize + x0) * 4;
            let i11 = (y1 * src_w as usize + x1) * 4;
            let out = (dy * w + dx) * 4;

            for c in 0..3 {
                let top = src_rgba[i00 + c] as f32 * (1.0 - fx) + src_rgba[i10 + c] as f32 * fx;
                let bot = src_rgba[i01 + c] as f32 * (1.0 - fx) + src_rgba[i11 + c] as f32 * fx;
                let val = top * (1.0 - fy) + bot * fy;
                buf[out + c] = val.round().clamp(0.0, 255.0) as u8;
            }
            buf[out + 3] = 255;
        }
    }

    if radius > 0 && passes > 0 {
        let mut scratch = vec![0u8; buf.len()];
        for _ in 0..passes {
            box_blur_h(&buf, &mut scratch, w, h, radius);
            box_blur_v(&scratch, &mut buf, w, h, radius);
        }
    }

    Some(AlbumArt {
        width: dst_w,
        height: dst_h,
        rgba: buf,
        sharp_width: 0,
        sharp_height: 0,
        sharp_rgba: Vec::new(),
    })
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    let w_max = w as isize - 1;
    let r_i = r as isize;
    for y in 0..h {
        let row = y * w * 4;
        let mut sr = 0u32;
        let mut sg = 0u32;
        let mut sb = 0u32;
        for k in -r_i..=r_i {
            let sx = k.clamp(0, w_max) as usize;
            let idx = row + sx * 4;
            sr += src[idx] as u32;
            sg += src[idx + 1] as u32;
            sb += src[idx + 2] as u32;
        }
        for x in 0..w {
            let out = row + x * 4;
            dst[out] = (sr / win) as u8;
            dst[out + 1] = (sg / win) as u8;
            dst[out + 2] = (sb / win) as u8;
            dst[out + 3] = 255;

            let rem_x = (x as isize - r_i).clamp(0, w_max) as usize;
            let add_x = (x as isize + r_i + 1).clamp(0, w_max) as usize;
            let ri = row + rem_x * 4;
            let ai = row + add_x * 4;
            sr = sr + src[ai] as u32 - src[ri] as u32;
            sg = sg + src[ai + 1] as u32 - src[ri + 1] as u32;
            sb = sb + src[ai + 2] as u32 - src[ri + 2] as u32;
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    let h_max = h as isize - 1;
    let r_i = r as isize;
    for x in 0..w {
        let mut sr = 0u32;
        let mut sg = 0u32;
        let mut sb = 0u32;
        for k in -r_i..=r_i {
            let sy = k.clamp(0, h_max) as usize;
            let idx = (sy * w + x) * 4;
            sr += src[idx] as u32;
            sg += src[idx + 1] as u32;
            sb += src[idx + 2] as u32;
        }
        for y in 0..h {
            let out = (y * w + x) * 4;
            dst[out] = (sr / win) as u8;
            dst[out + 1] = (sg / win) as u8;
            dst[out + 2] = (sb / win) as u8;
            dst[out + 3] = 255;

            let rem_y = (y as isize - r_i).clamp(0, h_max) as usize;
            let add_y = (y as isize + r_i + 1).clamp(0, h_max) as usize;
            let ri = (rem_y * w + x) * 4;
            let ai = (add_y * w + x) * 4;
            sr = sr + src[ai] as u32 - src[ri] as u32;
            sg = sg + src[ai + 1] as u32 - src[ri + 1] as u32;
            sb = sb + src[ai + 2] as u32 - src[ri + 2] as u32;
        }
    }
}

fn fetch_bytes(url: &str) -> Option<Vec<u8>> {
    if let Some(rest) = url.strip_prefix("file://") {
        let decoded = percent_decode(rest);
        let meta = fs::metadata(&decoded).ok()?;
        if meta.len() as usize > MAX_ART_BYTES {
            return None;
        }
        return fs::read(decoded).ok();
    }
    if url.starts_with("https://") || url.starts_with("http://") {
        let out = Command::new("curl")
            .args([
                "-fsSL",
                "--proto",
                "=http,https",
                "--proto-redir",
                "=http,https",
                "--max-time",
                "4",
                "--max-filesize",
                "8388608",
                "--",
                url,
            ])
            .output()
            .ok()?;
        if out.status.success() && out.stdout.len() <= MAX_ART_BYTES {
            return Some(out.stdout);
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Non-blocking artwork loader that deduplicates requests by URL.
pub struct ArtLoader {
    requested_url: Option<String>,
    pending: Option<Receiver<(String, Option<AlbumArt>)>>,
}

impl ArtLoader {
    pub fn new() -> Self {
        Self {
            requested_url: None,
            pending: None,
        }
    }

    /// Requests artwork for `url`. Returns `true` if `url` became `None` (caller should clear art).
    pub fn request(&mut self, url: Option<String>) -> bool {
        if url == self.requested_url {
            return false;
        }
        self.requested_url = url.clone();
        self.pending = None;

        let Some(target) = url else {
            return true;
        };

        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let _ = thread::Builder::new()
            .name("astatine-art".to_string())
            .spawn(move || {
                let art = fetch_bytes(&target).and_then(|b| decode_and_prepare(&b));
                let _ = tx.send((target, art));
            });
        false
    }

    /// Checks whether a background load finished without blocking.
    /// Returns `Some(art)` when a fresh result matches the latest requested URL.
    pub fn poll(&mut self) -> Option<Option<AlbumArt>> {
        let rx = self.pending.as_ref()?;
        match rx.try_recv() {
            Ok((url, art)) => {
                self.pending = None;
                if self.requested_url.as_deref() == Some(url.as_str()) {
                    Some(art)
                } else {
                    None
                }
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                None
            }
        }
    }
}

impl Default for ArtLoader {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decodes_file_paths() {
        assert_eq!(
            percent_decode("/home/user/My%20Music/cover%231.jpg"),
            "/home/user/My Music/cover#1.jpg"
        );
    }

    #[test]
    fn blur_and_crop_smooths_sharp_edge() {
        // Left half bright red, right half bright blue.
        let (sw, sh) = (16, 16);
        let mut src = vec![0u8; sw * sh * 4];
        for y in 0..sh {
            for x in 0..sw {
                let i = (y * sw + x) * 4;
                if x < sw / 2 {
                    src[i] = 240;
                    src[i + 2] = 20;
                } else {
                    src[i] = 20;
                    src[i + 2] = 240;
                }
                src[i + 3] = 255;
            }
        }
        let art = blur_and_crop(&src, sw as u32, sh as u32, 32, 8, 3).expect("valid art");
        assert_eq!(art.width, 32);
        assert_eq!(art.height, 8);
        // Middle pixel should blend both red and blue channels.
        let mid = (4 * 32 + 16) * 4;
        assert!(art.rgba[mid] > 60 && art.rgba[mid + 2] > 60);
    }

    #[test]
    fn decode_and_prepare_decodes_valid_png() {
        let mut pm = tiny_skia::Pixmap::new(12, 12).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(180, 90, 220, 255));
        let png_bytes = pm.encode_png().unwrap();
        let art = decode_and_prepare(&png_bytes).expect("decoded png");
        assert_eq!(art.width, ART_W);
        assert_eq!(art.height, ART_H);
        assert_eq!(art.sharp_width, SHARP_W);
        assert_eq!(art.sharp_height, SHARP_H);
        assert!(art.rgba[0] > 150 && art.rgba[2] > 180);
        assert!(art.sharp_rgba[0] > 150 && art.sharp_rgba[2] > 180);
    }

    #[test]
    fn sharp_layer_preserves_stronger_edge_contrast() {
        let (sw, sh) = (96usize, 96usize);
        let mut src = vec![0u8; sw * sh * 4];
        for y in 0..sh {
            for x in 0..sw {
                let i = (y * sw + x) * 4;
                let val = if x < sw / 2 { 255 } else { 0 };
                src[i] = val;
                src[i + 1] = val;
                src[i + 2] = val;
                src[i + 3] = 255;
            }
        }
        let art = AlbumArt::from_rgba_blurred(&src, sw as u32, sh as u32).expect("art");
        let (sharp, w, h) = art.sharp_layer();
        assert_eq!((w, h), (SHARP_W, SHARP_H));
        // Sample 4 pixels left of center: sharp copy stays bright white while blurred fades into mid-gray.
        let s_idx = ((h as usize / 2) * w as usize + (w as usize / 2 - 4)) * 4;
        let b_idx = ((art.height as usize / 2) * art.width as usize + (art.width as usize / 2 - 3)) * 4;
        assert!(sharp[s_idx] > art.rgba[b_idx], "expected sharp cover to retain crisper contrast");
    }
}
