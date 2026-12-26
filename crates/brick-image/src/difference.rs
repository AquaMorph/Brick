//! What changed from one picture to another (AT18).

use crate::{Picture, Rgba};

/// Subtracts `reference` from `live`, channel by channel, so what is the
/// same in both is black and what changed shows in the colors of how much
/// it changed. A reference of another size is stretched over `live`. The
/// result is opaque, and black when either picture is empty.
pub fn subtract(live: Picture<'_>, reference: Picture<'_>) -> Rgba {
    let (width, height) = (live.width, live.height);
    let mut pixels = [0, 0, 0, 255].repeat(width * height);
    let difference = |pixels| Rgba {
        width: width as u32,
        height: height as u32,
        pixels,
    };
    if live.is_empty() || reference.is_empty() {
        return difference(pixels);
    }
    let columns: Vec<usize> = (0..width).map(|x| x * reference.width / width).collect();
    let rows = live.pixels.chunks_exact(width * 4);
    for (y, (row, out)) in rows.zip(pixels.chunks_exact_mut(width * 4)).enumerate() {
        let start = y * reference.height / height * reference.width * 4;
        let old_row = reference.pixels[start..start + reference.width * 4]
            .as_chunks::<4>()
            .0;
        let row = row.as_chunks::<4>().0;
        let out = out.as_chunks_mut::<4>().0;
        for ((out, pixel), &x) in out.iter_mut().zip(row).zip(&columns) {
            let old = old_row[x];
            for c in 0..3 {
                out[c] = pixel[c].abs_diff(old[c]);
            }
        }
    }
    difference(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [u8; 3] = [0; 3];

    fn rgba(width: usize, height: usize, rgb: &[[u8; 3]]) -> Rgba {
        Rgba {
            width: width as u32,
            height: height as u32,
            pixels: rgb.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect(),
        }
    }

    /// The difference's pixels, once its size and alpha are checked.
    fn subtracted(live: &Rgba, reference: &Rgba) -> Vec<[u8; 3]> {
        let difference = subtract(live.picture(), reference.picture());
        assert_eq!(
            (difference.width, difference.height),
            (live.width, live.height)
        );
        let pixels = difference.pixels.as_chunks::<4>().0;
        assert!(pixels.iter().all(|p| p[3] == 255));
        pixels.iter().map(|&[r, g, b, _]| [r, g, b]).collect()
    }

    #[test]
    fn nothing_changed_is_black() {
        let picture = rgba(2, 1, &[[10, 200, 30], [255, 0, 128]]);
        assert_eq!(subtracted(&picture, &picture), [BLACK; 2]);
    }

    #[test]
    fn changes_show_how_much_they_changed() {
        let live = rgba(2, 1, &[[100, 100, 100], [0, 50, 255]]);
        let old = rgba(2, 1, &[[100, 100, 100], [40, 20, 255]]);
        // Darker and brighter both show.
        assert_eq!(subtracted(&live, &old), [BLACK, [40, 30, 0]]);
    }

    #[test]
    fn a_reference_of_another_size_is_stretched() {
        let red = [200, 0, 0];
        let live = rgba(4, 2, &[red; 8]);
        // Left half red, right half black.
        let old = rgba(2, 1, &[red, BLACK]);
        let row = [BLACK, BLACK, red, red];
        assert_eq!(subtracted(&live, &old), [row, row].concat());
    }

    #[test]
    fn an_empty_picture_gives_black() {
        let live = rgba(2, 1, &[[1, 2, 3], [4, 5, 6]]);
        assert_eq!(subtracted(&live, &rgba(0, 0, &[])), [BLACK; 2]);
        // Too few bytes for its size.
        let short = rgba(2, 1, &[[1, 2, 3]]);
        assert_eq!(subtracted(&short, &live), [BLACK; 2]);
        assert_eq!(subtracted(&live, &short), [BLACK; 2]);
    }
}
