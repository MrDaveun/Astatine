pub fn rgba_to_argb(src: &[u8], dst: &mut [u8]) {
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        d[0] = s[2]; // blue
        d[1] = s[1]; // green
        d[2] = s[0]; // red
        d[3] = s[3]; // alpha
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_rgba_pixels_to_argb_bytes() {
        let src = [10, 20, 30, 255, 1, 2, 3, 128];
        let mut dst = [0u8; 8];
        rgba_to_argb(&src, &mut dst);
        assert_eq!(dst, [30, 20, 10, 255, 3, 2, 1, 128]);
    }

    #[test]
    fn ignores_incomplete_trailing_bytes() {
        let src = [10, 20, 30, 40, 99, 88];
        let mut dst = [7u8; 6];
        rgba_to_argb(&src, &mut dst);
        assert_eq!(dst, [30, 20, 10, 40, 7, 7]);
    }
}
