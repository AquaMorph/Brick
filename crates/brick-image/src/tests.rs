use super::*;

/// A picture with detail everywhere, as a photo of a set has: gradients,
/// hard edges, and noise.
pub fn picture(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let mut random = seed | 1;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height {
        for x in 0..width {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            let noise = (random % 9) as i32 - 4;
            let edge = if (x / 37 + y / 23) % 2 == 0 { 60 } else { 0 };
            let r = (x * 255 / width) as i32 + edge / 2;
            let g = (y * 255 / height) as i32 + edge;
            let b = ((x + y) % 256) as i32;
            for v in [r, g, b] {
                pixels.push((v + noise).clamp(0, 255) as u8);
            }
        }
    }
    pixels
}

/// The picture as the JPEG encoder Brick used before makes one: every
/// component at full size and no restart markers.
fn image_jpeg(width: u32, height: u32, rgb: &[u8], quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .encode(rgb, width, height, image::ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn image_decode(jpeg: &[u8]) -> image::RgbImage {
    image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
        .unwrap()
        .into_rgb8()
}

fn luma(rgb: &[u8]) -> Vec<u8> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            let (r, g, b) = (f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
            (0.299 * r + 0.587 * g + 0.114 * b).round() as u8
        })
        .collect()
}

/// Asserts a shrunk picture matches `expected`: its luma closely, and its
/// color as closely as a quarter of the chroma (4:2:0) keeps of a picture
/// with as many sharp color edges as [`picture`].
fn assert_shrunk_like(shrunk: &[u8], expected: &[u8]) {
    let luma_difference = mean_difference(&luma(shrunk), &luma(expected));
    assert!(luma_difference < 2.0, "luma {luma_difference}");
    let difference = mean_difference(shrunk, expected);
    assert!(difference < 5.5, "{difference}");
}

/// The mean difference of each channel of two RGB pictures of a size.
fn mean_difference(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let total: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    total as f64 / a.len() as f64
}

fn rgb_of(rgba: &Rgba) -> Vec<u8> {
    rgba.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect()
}

#[test]
fn decodes_as_the_decoder_brick_used_before() {
    let (width, height) = (301, 157);
    let rgb = picture(width, height, 7);
    let jpeg = image_jpeg(width, height, &rgb, 90);
    let ours = decode(&jpeg).unwrap();
    assert_eq!((ours.width, ours.height), (width, height));
    assert!(ours.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    let theirs = image_decode(&jpeg);
    let difference = mean_difference(&rgb_of(&ours), theirs.as_raw());
    assert!(difference < 0.6, "{difference}");
}

#[test]
fn encodes_what_others_decode() {
    let (width, height) = (517, 389);
    let rgb = picture(width, height, 3);
    for (channels, data) in [
        (3, rgb.clone()),
        (
            4,
            rgb.as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 9])
                .collect(),
        ),
    ] {
        let jpeg = encode(width, height, &data, channels, 95).unwrap();
        let theirs = image_decode(&jpeg);
        assert_eq!(theirs.dimensions(), (width, height));
        let difference = mean_difference(theirs.as_raw(), &rgb);
        assert!(difference < 2.5, "{difference}");
        // And this decoder reads it the same, restart markers and all.
        let ours = decode(&jpeg).unwrap();
        let difference = mean_difference(&rgb_of(&ours), theirs.as_raw());
        assert!(difference < 0.6, "{difference}");
    }
    assert!(encode(width, height, &rgb[1..], 3, 90).is_none());
    assert!(encode(0, height, &rgb, 3, 90).is_none());
}

#[test]
fn tiny_pictures_are_encoded_and_decoded() {
    for (width, height) in [(1, 1), (1, 9), (9, 1), (8, 8), (17, 3)] {
        let rgb = picture(width, height, 11);
        let jpeg = encode(width, height, &rgb, 3, 90).unwrap();
        assert_eq!(image_decode(&jpeg).dimensions(), (width, height));
        let ours = decode(&jpeg).unwrap();
        assert_eq!((ours.width, ours.height), (width, height));
    }
}

#[test]
fn shrinks_as_the_decoder_brick_used_before() {
    let (width, height) = (1203, 803);
    let rgb = picture(width, height, 5);
    let jpeg = image_jpeg(width, height, &rgb, 92);
    let shrunk = shrink(&jpeg, 400, 90).unwrap();
    let ours = image_decode(&shrunk);
    assert_eq!(ours.dimensions(), (400, 267));
    let theirs = image::imageops::resize(
        &image_decode(&jpeg),
        400,
        267,
        image::imageops::FilterType::Triangle,
    );
    assert_shrunk_like(ours.as_raw(), theirs.as_raw());
}

#[test]
fn decodes_shrunk_as_the_decoder_brick_used_before() {
    let (width, height) = (1203, 803);
    let rgb = picture(width, height, 5);
    let jpeg = image_jpeg(width, height, &rgb, 92);
    let ours = decode_shrunk(&jpeg, 256).unwrap();
    assert_eq!((ours.width, ours.height), (256, 171));
    assert!(ours.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    let theirs = image::imageops::resize(
        &image_decode(&jpeg),
        256,
        171,
        image::imageops::FilterType::Triangle,
    );
    assert_shrunk_like(&rgb_of(&ours), theirs.as_raw());
}

#[test]
fn pictures_that_fit_are_decoded_at_their_size() {
    let (width, height) = (301, 157);
    let jpeg = image_jpeg(width, height, &picture(width, height, 7), 90);
    let ours = decode_shrunk(&jpeg, 1280).unwrap();
    assert_eq!((ours.width, ours.height), (width, height));
    assert_eq!(ours.pixels, decode(&jpeg).unwrap().pixels);
}

#[test]
fn shrinking_turns_the_picture_upright() {
    let (width, height) = (240, 160);
    let rgb = picture(width, height, 9);
    let plain = image_jpeg(width, height, &rgb, 95);
    for orientation in 1..=8u8 {
        let jpeg = with_orientation(&plain, orientation);
        let shrunk = image_decode(&shrink(&jpeg, 120, 95).unwrap());
        let mut expected = image::DynamicImage::ImageRgb8(image::imageops::resize(
            &image_decode(&plain),
            120,
            80,
            image::imageops::FilterType::Triangle,
        ));
        expected.apply_orientation(image::metadata::Orientation::from_exif(orientation).unwrap());
        let expected = expected.into_rgb8();
        assert_eq!(shrunk.dimensions(), expected.dimensions(), "{orientation}");
        assert_shrunk_like(shrunk.as_raw(), expected.as_raw());
    }
}

/// The JPEG with an Exif block holding `orientation` after its start.
fn with_orientation(jpeg: &[u8], orientation: u8) -> Vec<u8> {
    let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend((exif.len() as u16 + 2).to_be_bytes());
    out.extend(exif);
    out.extend(&jpeg[2..]);
    out
}

#[test]
fn shrinking_rgba_matches_shrinking_its_jpeg() {
    let (width, height) = (640, 360);
    let rgb = picture(width, height, 13);
    let rgba: Vec<u8> = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    let shrunk = image_decode(&shrink_rgba(width, height, &rgba, 320, 95).unwrap());
    assert_eq!(shrunk.dimensions(), (320, 180));
    let expected = image::imageops::resize(
        &image::RgbImage::from_raw(width, height, rgb).unwrap(),
        320,
        180,
        image::imageops::FilterType::Triangle,
    );
    assert_shrunk_like(shrunk.as_raw(), expected.as_raw());
    assert!(shrink_rgba(width, height, &rgba[4..], 320, 95).is_none());
}

#[test]
fn gray_jpegs_are_read() {
    let (width, height) = (200, 120);
    let gray: Vec<u8> = picture(width, height, 2)
        .iter()
        .step_by(3)
        .copied()
        .collect();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode(&gray, width, height, image::ExtendedColorType::L8)
        .unwrap();
    let ours = decode(&jpeg).unwrap();
    let theirs = image::load_from_memory(&jpeg).unwrap().into_luma8();
    let ours: Vec<u8> = ours
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[0])
        .collect();
    assert!(mean_difference(&ours, theirs.as_raw()) < 0.6);
    let shrunk = image::load_from_memory(&shrink(&jpeg, 100, 90).unwrap()).unwrap();
    assert_eq!((shrunk.width(), shrunk.height()), (100, 60));
}

/// Every block's coefficients, decoded with the data shared out between
/// `parts` readers.
fn coefficients(jpeg: &[u8], parts: usize) -> Vec<i16> {
    let header = header::parse(jpeg).unwrap();
    let blocks = entropy::decode_in(jpeg, &header, 8, parts).unwrap();
    let mut all = Vec::new();
    for run in &blocks.runs {
        for index in run.first..run.first + run.len {
            all.extend_from_slice(run.block(index, 64));
        }
    }
    all
}

#[test]
fn data_read_in_parts_is_read_exactly_as_from_the_start() {
    let (width, height) = (1600, 1000);
    let jpeg = image_jpeg(width, height, &picture(width, height, 17), 95);
    let whole = coefficients(&jpeg, 1);
    assert_eq!(whole.len(), 200 * 125 * 3 * 64);
    for parts in [2, 3, 7, 16, 64] {
        assert!(coefficients(&jpeg, parts) == whole, "{parts} parts");
    }
}

#[test]
fn damaged_jpegs_are_refused_without_panicking() {
    let (width, height) = (300, 200);
    let jpeg = image_jpeg(width, height, &picture(width, height, 19), 90);
    assert!(readable(&jpeg));
    assert!(!readable(&jpeg[..jpeg.len() / 2]));
    assert!(decode(&jpeg[..jpeg.len() / 2]).is_none());
    assert!(shrink(&jpeg[..jpeg.len() / 3], 100, 90).is_none());
    assert!(decode(b"not a jpeg").is_none());
    assert!(decode(&[0xFF, 0xD8]).is_none());
    // Bytes changed anywhere, as a bad cable or card might: whatever is
    // made of it, nothing panics.
    let mut random = 1u32;
    for _ in 0..300 {
        let mut damaged = jpeg.clone();
        for _ in 0..4 {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            let at = random as usize % damaged.len();
            damaged[at] = (random >> 8) as u8;
        }
        let _ = decode(&damaged);
        let _ = shrink(&damaged, 64, 90);
    }
}

/// Found by fuzzing: a small picture was grown to the far larger size an
/// extra frame header before its own gave.
#[test]
fn jpegs_with_two_frame_headers_are_refused() {
    let jpeg = image_jpeg(24, 20, &picture(24, 20, 29), 90);
    let at = jpeg.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
    let mut extra = jpeg[at..at + 2 + length].to_vec();
    extra[5..9].copy_from_slice(&[0x05, 0x0E, 0x41, 0x1E]);
    let two = [&jpeg[..at], &extra, &jpeg[at..]].concat();
    assert_eq!(size(&two), Some((16670, 1294)));
    assert!(readable(&jpeg));
    assert!(!is_baseline(&two));
    assert!(!readable(&two));
    assert!(decode(&two).is_none());
    assert!(shrink(&two, 64, 80).is_none());
    assert_eq!(Sum::new().add_jpeg(&two), None);
}

#[test]
fn huffman_tables_with_too_many_codes_are_refused() {
    // Three codes of one bit, where one fits.
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC4, 0, 22, 0, 3];
    jpeg.extend([0; 15]);
    jpeg.extend([0, 1, 2, 0xFF, 0xD9]);
    assert!(!is_baseline(&jpeg));
    assert!(decode(&jpeg).is_none());
}

#[test]
fn motion_jpeg_frames_without_huffman_tables_use_the_standard_ones() {
    let (width, height) = (320, 240);
    let rgb = picture(width, height, 23);
    let jpeg = encode(width, height, &rgb, 3, 90).unwrap();
    // Take out the DHT segment, as webcams leave it out of their frames.
    let at = jpeg.windows(2).position(|w| w == [0xFF, 0xC4]).unwrap();
    let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
    let frame = [&jpeg[..at], &jpeg[at + 2 + length..]].concat();
    let ours = decode(&frame).unwrap();
    let theirs = decode(&jpeg).unwrap();
    assert_eq!(ours.pixels, theirs.pixels);
}

#[test]
fn progressive_jpegs_are_left_to_other_decoders() {
    // A frame header of a progressive JPEG, with nothing after it.
    let progressive = [
        0xFF, 0xD8, 0xFF, 0xC2, 0, 11, 8, 0, 16, 0, 16, 1, 1, 0x11, 0, 0xFF, 0xD9,
    ];
    assert_eq!(size(&progressive), Some((16, 16)));
    assert!(decode(&progressive).is_none());
}

#[test]
fn frames_average_to_the_nearest() {
    let mut sum = Sum::new();
    assert!(sum.add(1, 1, &[0, 10, 255, 255]));
    assert!(sum.add(1, 1, &[1, 20, 255, 255]));
    assert!(sum.add(1, 1, &[1, 31, 254, 255]));
    assert!(sum.add(1, 1, &[1, 0, 0, 255]));
    assert!(!sum.add(2, 1, &[0; 8]));
    assert_eq!(sum.size(), Some((1, 1)));
    // Luma and chroma are each rounded to the nearest.
    let average = decode(&sum.encode(100).unwrap()).unwrap();
    for (got, want) in average.pixels.iter().zip([1u8, 15, 191, 255]) {
        assert!(got.abs_diff(want) <= 2, "{:?}", average.pixels);
    }
    let mut empty = Sum::new();
    assert!(empty.encode(90).is_none() && empty.size().is_none());
}

#[test]
fn large_sums_share_the_work() {
    let (width, height) = (1000, 700);
    let mut sum = Sum::new();
    for frame in 0..16u8 {
        let rgba = vec![frame * 10; width as usize * height as usize * 4];
        assert!(sum.add(width, height, &rgba));
    }
    let average = decode(&sum.encode(100).unwrap()).unwrap();
    // 0 to 150 by 10, averaging 75, and opaque.
    assert!(
        average
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [75, 75, 75, 255])
    );
}

/// The sampling of each component a JPEG's frame header gives.
fn samplings(jpeg: &[u8]) -> Vec<u8> {
    let at = jpeg.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    let count = usize::from(jpeg[at + 9]);
    (0..count).map(|c| jpeg[at + 11 + 3 * c]).collect()
}

#[test]
fn jpeg_frames_are_added_as_they_are_stored() {
    let (width, height) = (320, 200);
    let options = Options {
        quality: 90,
        sampling: Sampling::Half,
        restarts: false,
    };
    let frames: Vec<Vec<u8>> = (0..3)
        .map(|seed| encode_with(width, height, &picture(width, height, seed), 3, options).unwrap())
        .collect();
    let mut from_jpegs = Sum::new();
    let mut from_pixels = Sum::new();
    for jpeg in &frames {
        assert_eq!(from_jpegs.add_jpeg(jpeg), Some(true));
        let pixels = decode(jpeg).unwrap().pixels;
        assert!(from_pixels.add(width, height, &pixels));
    }
    let jpegs = decode(&from_jpegs.encode(100).unwrap()).unwrap().pixels;
    let pixels = decode(&from_pixels.encode(100).unwrap()).unwrap().pixels;
    let difference = mean_difference(&jpegs, &pixels);
    assert!(difference < 1.0, "{difference}");
    // The average keeps the frames' chroma as they kept it.
    let average = from_jpegs.encode(95).unwrap();
    assert_eq!(samplings(&average), [0x21, 0x11, 0x11]);
    assert_eq!(
        samplings(&from_pixels.encode(95).unwrap()),
        [0x11, 0x11, 0x11]
    );
    let shrunk = image_decode(&from_jpegs.shrink(160, 90).unwrap());
    assert_eq!(shrunk.dimensions(), (160, 100));
    // A frame of another size, or a pixel frame among JPEG frames, is not
    // added.
    let other = encode_with(
        width + 16,
        height,
        &picture(width + 16, height, 1),
        3,
        options,
    );
    assert_eq!(from_jpegs.add_jpeg(&other.unwrap()), Some(false));
    assert!(!from_jpegs.add(width, height, &pixels));
    assert_eq!(from_jpegs.add_jpeg(b"not a jpeg"), None);
}

#[test]
fn shrunk_sizes_keep_the_shape() {
    assert_eq!(shrunk_size(6720, 4480, 2048), (2048, 1365));
    assert_eq!(shrunk_size(4480, 6720, 2048), (1365, 2048));
    assert_eq!(shrunk_size(3840, 2160, 2048), (2048, 1152));
    assert_eq!(shrunk_size(10000, 1, 2048), (2048, 1));
}
