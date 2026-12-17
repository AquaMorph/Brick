//! Instruction counts of the work that must make a capture ready in time
//! (R15), measured under Valgrind with Gungraun (B31). Counts, unlike times,
//! are the same from run to run on one machine, so CI compares them with
//! those of the commit a change is made on and fails when one grows by more
//! than 5%. Run them on Linux with Valgrind and the `gungraun-runner` of
//! the same version installed; each run is compared with the one before:
//!
//! ```sh
//! cargo bench -p brick-image --bench capture
//! ```
//!
//! The pictures are drawn here rather than read from files: a gradient with
//! noise, which a JPEG of a real scene resembles more than a flat color.
//! Each benchmark fails rather than measure work that gave up early.

#![allow(clippy::expect_used, reason = "a benchmark that cannot set up fails")]

use std::hint::black_box;

use gungraun::{
    Callgrind, EventKind, LibraryBenchmarkConfig, library_benchmark, library_benchmark_group, main,
};

/// A DSLR's capture, cut down so Valgrind measures it in seconds.
const DSLR: (u32, u32) = (3000, 2000);
/// A webcam's frame.
const WEBCAM: (u32, u32) = (1920, 1080);
/// The long edge captures are shrunk to for the program to show.
const EDGE: u32 = 1280;
const QUALITY: u8 = 90;

/// RGB pixels of a gradient with noise, the same every time.
fn picture((width, height): (u32, u32), seed: u32) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761) | 1;
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            // xorshift32
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let noise = (state & 31) as u8;
            pixels.push(((x * 255 / width) as u8).wrapping_add(noise));
            pixels.push(((y * 255 / height) as u8).wrapping_add(noise));
            pixels.push((((x + y) * 255 / (width + height)) as u8).wrapping_add(noise));
        }
    }
    pixels
}

fn jpeg(size: (u32, u32), seed: u32) -> Vec<u8> {
    brick_image::encode(size.0, size.1, &picture(size, seed), 3, QUALITY)
        .expect("the picture fits a JPEG")
}

fn dslr_jpeg() -> Vec<u8> {
    jpeg(DSLR, 1)
}

fn dslr_pixels() -> Vec<u8> {
    picture(DSLR, 1)
}

fn webcam_jpegs() -> Vec<Vec<u8>> {
    (1..=3).map(|seed| jpeg(WEBCAM, seed)).collect()
}

// Reading a capture's pixels.
#[library_benchmark]
#[bench::dslr(setup = dslr_jpeg)]
fn decode(jpeg: Vec<u8>) -> brick_image::Rgba {
    black_box(brick_image::decode(black_box(&jpeg)).expect("the JPEG decodes"))
}

// Shrinking a capture for the program to show.
#[library_benchmark]
#[bench::dslr(setup = dslr_jpeg)]
fn shrink(jpeg: Vec<u8>) -> Vec<u8> {
    black_box(brick_image::shrink(black_box(&jpeg), EDGE, QUALITY).expect("the JPEG shrinks"))
}

// Encoding a capture's pixels as a JPEG.
#[library_benchmark]
#[bench::dslr(setup = dslr_pixels)]
fn encode(pixels: Vec<u8>) -> Vec<u8> {
    black_box(
        brick_image::encode(DSLR.0, DSLR.1, black_box(&pixels), 3, QUALITY)
            .expect("the pixels encode"),
    )
}

// Averaging webcam frames into one capture, as a capture of several
// frames does, and encoding it.
#[library_benchmark]
#[bench::three_webcam_frames(setup = webcam_jpegs)]
fn average(frames: Vec<Vec<u8>>) -> Vec<u8> {
    let mut sum = brick_image::Sum::new();
    for frame in &frames {
        let added = sum.add_jpeg(black_box(frame)).expect("the frame decodes");
        assert!(added, "the frame matches the others");
    }
    black_box(sum.encode(QUALITY).expect("the average encodes"))
}

library_benchmark_group!(
    name = capture,
    benchmarks = [decode, shrink, encode, average]
);

main!(
    config = LibraryBenchmarkConfig::default()
        // The work is shared out between threads, whose turns, unlike the
        // work, differ from run to run, so it is measured on one.
        .env("RAYON_NUM_THREADS", "1")
        // A count more than 5% above the one compared with is a regression.
        .tool(Callgrind::default().soft_limits([(EventKind::Ir, 5.0)])),
    library_benchmark_groups = capture
);
