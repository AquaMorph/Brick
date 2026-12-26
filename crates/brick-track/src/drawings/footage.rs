//! Opt-in comparison on real footage. See the crate README for the data split.

use super::*;
use std::fs;
use std::path::Path;
use std::time::Instant;

struct Clip {
    frames: Vec<Pyramid>,
    tracks: Vec<Vec<Option<Point>>>,
}

fn kitti(path: &Path) -> Clip {
    let flow = image::open(path.join("flow.png")).unwrap().into_rgb16();
    let (w, h) = (flow.width() as f32, flow.height() as f32);
    let valid: Vec<_> = flow
        .enumerate_pixels()
        .filter(|(_, _, p)| p[2] != 0)
        .collect();
    // Sample evenly through the non-occluded pixels, independent of texture.
    let tracks = (0..64)
        .map(|i| {
            let (x, y, p) = valid[(2 * i + 1) * valid.len() / 128];
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let motion = |c: u16| (f32::from(c) - 32768.0) / 64.0;
            vec![
                Some([x / w, y / h]),
                Some([(x + motion(p[0])) / w, (y + motion(p[1])) / h]),
            ]
        })
        .collect();
    let frames = ["from.png", "to.png"]
        .map(|name| Pyramid::load(&path.join(name)).unwrap())
        .into();
    Clip { frames, tracks }
}

fn tap(path: &Path) -> Clip {
    let labels = fs::read_to_string(path.join("tracks.txt")).unwrap();
    let mut rows = labels.lines();
    let mut sizes = rows
        .next()
        .unwrap()
        .split_whitespace()
        .map(|v| v.parse::<u32>().unwrap());
    let (w, h) = (sizes.next().unwrap(), sizes.next().unwrap());
    let rgb = fs::read(path.join("frames.rgb")).unwrap();
    let frames: Vec<_> = rgb
        .chunks_exact((w * h * 3) as usize)
        .map(|p| Pyramid::from_pixels::<3>(w, h, p).unwrap())
        .collect();
    let tracks = rows
        .map(|row| {
            let coords: Vec<_> = row
                .split_whitespace()
                .map(|v| v.parse::<f32>().unwrap())
                .collect();
            assert_eq!(coords.len(), frames.len() * 2);
            coords
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| p[0].is_finite().then_some(*p))
                .collect()
        })
        .collect();
    Clip { frames, tracks }
}

#[test]
#[ignore = "needs local reference footage"]
fn reference_tracks() {
    let root = PathBuf::from(std::env::var_os("BRICK_FOOTAGE").unwrap());
    let mut paths: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut times = Vec::new();
    let (mut visible, mut correct, mut wrong, mut hidden) = (0, 0, 0, 0);
    for path in paths {
        let name = path.file_name().unwrap().to_str().unwrap();
        let Clip { frames, tracks } = if path.join("flow.png").exists() {
            kitti(&path)
        } else {
            tap(&path)
        };
        for (id, track) in tracks.iter().enumerate() {
            let Some(first) = track.iter().position(Option::is_some) else {
                continue;
            };
            let placed = track[first].unwrap();
            let mut at = At::start((first as u32, placed));
            for (i, truth) in track.iter().enumerate().skip(first + 1) {
                let key = (at.frame as usize != first).then_some((&frames[first], placed));
                let to = &frames[i];
                let start = Instant::now();
                let found = step(&frames[at.frame as usize], &at, key, to);
                let us = start.elapsed().as_micros();
                let error = found
                    .zip(*truth)
                    .map_or(f32::INFINITY, |(f, p)| to.pixels_apart(f.point, p));
                times.push(us);
                visible += usize::from(truth.is_some());
                if error < 3.0 {
                    correct += 1;
                } else if found.is_some() {
                    wrong += 1;
                    hidden += usize::from(truth.is_none());
                }
                let motion = truth.map_or(f32::NAN, |p| to.pixels_apart(placed, p));
                println!(
                    "track {name} {id} {i} {} {} {error} {motion} {us}",
                    u8::from(truth.is_some()),
                    u8::from(found.is_some())
                );
                at = at.after(i as u32, found).0;
            }
        }
    }
    times.sort_unstable();
    let n = times.len();
    assert!(n > 0 && visible > 0);
    let mean = times.iter().sum::<u128>() as f64 / n as f64;
    println!(
        "{n} steps, {correct}/{visible} visible within 3 px, {wrong} false matches ({hidden} hidden)"
    );
    println!(
        "Tracking time in μs, mean {mean:.1}, median {}, p95 {}",
        times[n / 2],
        times[n * 95 / 100]
    );
}
