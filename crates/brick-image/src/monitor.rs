//! Display-only analysis on opaque RGBA previews. The originals stay untouched.

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Aids {
    /// Minimum absolute luma Laplacian and the highlight color.
    pub peaking: Option<(u16, [u8; 3])>,
    /// Warn when any channel reaches this value.
    pub zebra: Option<u8>,
}

/// Turn a copy of the preview into a transparent overlay, so the viewer
/// can keep displaying the newest live image while a mask is computed.
pub fn mark(pixels: &mut [u8], width: usize, aids: Aids) {
    if width == 0 || !pixels.len().is_multiple_of(4) {
        return;
    }
    let luma: Vec<i16> = if aids.peaking.is_some() {
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                ((54 * u16::from(p[0]) + 183 * u16::from(p[1]) + 19 * u16::from(p[2])) >> 8) as i16
            })
            .collect()
    } else {
        Vec::new()
    };
    for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        if aids
            .zebra
            .is_some_and(|limit| pixel[..3].iter().any(|&v| v >= limit))
            && (x + y) % 12 < 5
        {
            *pixel = [0, 0, 0, 255];
            continue;
        } else if let Some((threshold, color)) = aids.peaking
            && x > 0
            && x + 1 < width
            && y > 0
            && i + width < luma.len()
        {
            let edge = 4 * luma[i] - luma[i - 1] - luma[i + 1] - luma[i - width] - luma[i + width];
            if edge.unsigned_abs() >= threshold {
                pixel[..3].copy_from_slice(&color);
                pixel[3] = 255;
                continue;
            }
        }
        *pixel = [0; 4];
    }
}

/// Absolute channel differences at corresponding normalized coordinates.
pub fn difference(pixels: &mut [u8], [w, h]: [usize; 2], reference: &[u8], [rw, rh]: [usize; 2]) {
    let valid = |w: usize, h: usize, n: usize| {
        w > 0 && h > 0 && w.checked_mul(h).and_then(|n| n.checked_mul(4)) == Some(n)
    };
    if !valid(w, h, pixels.len()) || !valid(rw, rh, reference.len()) {
        return;
    }
    if [w, h] == [rw, rh] {
        difference_same_size(pixels, reference);
        return;
    }
    for (i, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let j = ((i / w * rh / h) * rw + (i % w) * rw / w) * 4;
        for c in 0..3 {
            p[c] = p[c].abs_diff(reference[j + c]);
        }
    }
}

/// Compare 16 pixels at a time. Keeping the RGB math separate from restoring
/// alpha lets the compiler vectorize the byte-wise minimum and maximum.
fn difference_same_size(pixels: &mut [u8], reference: &[u8]) {
    let (blocks, tail) = pixels.as_chunks_mut::<64>();
    let (references, reference_tail) = reference.as_chunks::<64>();
    for (a, b) in blocks.iter_mut().zip(references) {
        let mut out = [0u8; 64];
        for i in 0..64 {
            out[i] = a[i].max(b[i]).wrapping_sub(a[i].min(b[i]));
        }
        for i in (3..64).step_by(4) {
            out[i] = a[i];
        }
        *a = out;
    }
    for (a, b) in tail
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(reference_tail.as_chunks::<4>().0)
    {
        for c in 0..3 {
            a[c] = a[c].abs_diff(b[c]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_areas_and_borders_are_not_edges() {
        let mut pixels = [50, 50, 50, 255].repeat(25);
        pixels[12 * 4..12 * 4 + 3].fill(150);
        let aids = Aids {
            peaking: Some((200, [0, 255, 0])),
            zebra: None,
        };
        mark(&mut pixels, 5, aids);
        assert_eq!(&pixels[48..52], &[0, 255, 0, 255]);
        assert_eq!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] == 0)
                .count(),
            24
        );
    }

    #[test]
    fn stripes_include_single_channel_clipping_at_threshold() {
        let mut pixels = [240, 2, 1, 255].repeat(12);
        pixels[0] = 239;
        mark(
            &mut pixels,
            12,
            Aids {
                peaking: None,
                zebra: Some(240),
            },
        );
        assert_eq!(pixels[3], 0);
        assert_eq!(&pixels[4..8], &[0, 0, 0, 255]);
        assert_eq!(pixels[27], 0);
    }

    #[test]
    fn difference_matches_scalar_rgb_across_block_boundaries() {
        for width in [1, 15, 16, 17, 31, 32, 33] {
            let mut pixels: Vec<_> = (0..width * 4).map(|i| (i * 71) as u8).collect();
            let reference: Vec<_> = (0..width * 4).map(|i| 255 - (i * 37) as u8).collect();
            let mut expected = pixels.clone();
            for (i, value) in expected.iter_mut().enumerate() {
                if i % 4 != 3 {
                    *value = value.abs_diff(reference[i]);
                }
            }
            difference(&mut pixels, [width, 1], &reference, [width, 1]);
            assert_eq!(pixels, expected, "width {width}");
        }
    }

    #[test]
    fn difference_scales_reference_and_preserves_alpha() {
        let mut pixels = [10, 30, 80, 255].repeat(4);
        difference(
            &mut pixels,
            [2, 2],
            &[20, 10, 80, 255, 10, 30, 80, 255],
            [1, 2],
        );
        assert_eq!(&pixels[..4], &[10, 20, 0, 255]);
        assert_eq!(&pixels[12..], &[0, 0, 0, 255]);
    }
}
