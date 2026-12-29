use super::align::solve;
use super::*;

/// Follows a point expected where it was.
fn follow(from: &Pyramid, to: &Pyramid, point: [f32; 2], reach: Reach) -> Option<Found> {
    super::follow(from, to, point, point, reach)
}

/// A frame of soft blobs of different shades, the same every time, with
/// everything moved `dx`, `dy` pixels of a frame 640 pixels wide.
fn scene(width: u32, height: u32, dx: f32, dy: f32) -> Vec<u8> {
    let scale = width as f32 / 640.0;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (fx, fy) = (x as f32 / scale - dx, y as f32 / scale - dy);
            let v = 128.0
                + 50.0 * (fx * 0.05).sin() * (fy * 0.07).cos()
                + 40.0 * ((fx + 2.0 * fy) * 0.023).sin()
                + 30.0 * ((fx * 0.11).cos() * (fy * 0.013).sin());
            let v = v.clamp(0.0, 255.0) as u8;
            rgba.extend_from_slice(&[v, v / 2, 255 - v, 255]);
        }
    }
    rgba
}

fn pyramid(width: u32, height: u32, dx: f32, dy: f32) -> Pyramid {
    Pyramid::from_rgba(width, height, &scene(width, height, dx, dy)).unwrap()
}

/// A gray frame 640 by 360 drawn by `shade`, given where each pixel's
/// center is.
fn drawn(shade: impl Fn(f32, f32) -> f32) -> Pyramid {
    let mut rgba = Vec::with_capacity(640 * 360 * 4);
    for y in 0..360 {
        for x in 0..640 {
            let v = shade(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 255.0) as u8;
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
    }
    Pyramid::from_rgba(640, 360, &rgba).unwrap()
}

/// A frame `width` wide, of 16 by 9, of a marked disk of `radius` at
/// `center`, its markings turned by `angle` degrees and grown by
/// `scale`, over a still marked backdrop, all measured as in a frame
/// 640 wide.
fn object(width: u32, center: [f32; 2], radius: f32, angle: f32, scale: f32) -> Pyramid {
    let height = width * 9 / 16;
    let unit = width as f32 / 640.0;
    let (sin, cos) = angle.to_radians().sin_cos();
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (fx, fy) = ((x as f32 + 0.5) / unit, (y as f32 + 0.5) / unit);
            let (dx, dy) = (fx - center[0], fy - center[1]);
            let v = if dx * dx + dy * dy < (radius * scale).powi(2) {
                let u = (cos * dx + sin * dy) / scale;
                let w = (-sin * dx + cos * dy) / scale;
                140.0
                    + 60.0 * (u * 0.31 + 0.4).sin() * (w * 0.23 + 1.1).cos()
                    + 40.0 * ((u - w) * 0.17).sin()
                    + 25.0 * (u * w * 0.011).cos()
            } else {
                110.0
                    + 45.0 * (fx * 0.09).sin() * (fy * 0.11).cos()
                    + 30.0 * ((fx + fy) * 0.07).sin()
            };
            let v = v.clamp(0.0, 255.0) as u8;
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
    }
    Pyramid::from_rgba(width, height, &rgba).unwrap()
}

/// A frame 640 wide of marked disks of `radius`, all marked alike, at
/// `centers`, over a still marked backdrop.
fn twins(centers: &[[f32; 2]], radius: f32) -> Pyramid {
    let mut rgba = Vec::with_capacity(640 * 360 * 4);
    for y in 0..360 {
        for x in 0..640 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let inside = centers
                .iter()
                .find(|c| (fx - c[0]).powi(2) + (fy - c[1]).powi(2) < radius * radius);
            let v = match inside {
                Some(c) => {
                    let (u, w) = (fx - c[0], fy - c[1]);
                    140.0 + 60.0 * (u * 0.31 + 0.4).sin() * (w * 0.23 + 1.1).cos()
                }
                None => 110.0 + 20.0 * (fx * 0.013).sin() * (fy * 0.017).cos(),
            };
            let v = v.clamp(0.0, 255.0) as u8;
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
    }
    Pyramid::from_rgba(640, 360, &rgba).unwrap()
}

/// How far, in pixels of a frame 640 wide, `found` is from `truth`,
/// measured the same way.
fn miss(found: [f32; 2], truth: [f32; 2]) -> f32 {
    (found[0] * 640.0 - truth[0]).hypot(found[1] * 360.0 - truth[1])
}

fn at(point: [f32; 2]) -> [f32; 2] {
    [point[0] / 640.0, point[1] / 360.0]
}

/// A soft dark spot of `radius` at (`x`, `y`) on a plain gray frame.
fn spot(x: f32, y: f32, radius: f32) -> impl Fn(f32, f32) -> f32 {
    move |px, py| {
        let d = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
        200.0 - 150.0 * (1.0 - ((d - radius) / 1.5).clamp(0.0, 1.0))
    }
}

#[test]
fn four_equations_are_solved_or_said_to_have_no_answer() {
    let matrix = [
        [2.0, 1.0, 0.0, 0.0],
        [1.0, 3.0, 1.0, 0.0],
        [0.0, 1.0, 4.0, 1.0],
        [0.0, 0.0, 1.0, 5.0],
    ];
    let solution = solve(matrix, [4.0, 10.0, 18.0, 23.0]).unwrap();
    for (found, wanted) in solution.iter().zip([1.0, 2.0, 3.0, 4.0]) {
        assert!((found - wanted).abs() < 1e-9, "{solution:?}");
    }
    // One equation twice over: no one answer.
    let repeated = [
        [1.0, 2.0, 3.0, 4.0],
        [2.0, 4.0, 6.0, 8.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    assert_eq!(solve(repeated, [1.0, 2.0, 3.0, 4.0]), None);
    // Nor where an unknown counts for next to nothing, which would
    // only give a wild guess at it.
    let mut faint = [[0.0; 4]; 4];
    for (i, row) in faint.iter_mut().enumerate() {
        row[i] = if i == 1 { 1e-12 } else { 1.0 };
    }
    assert_eq!(solve(faint, [1.0; 4]), None);
}

#[test]
fn finds_a_point_that_moved() {
    let from = pyramid(640, 360, 0.0, 0.0);
    for (dx, dy) in [(0.0, 0.0), (3.0, -2.0), (25.0, 10.0), (-60.0, 35.0)] {
        let to = pyramid(640, 360, dx, dy);
        let point = [0.5, 0.5];
        let found = follow(&from, &to, point, Reach::Near).expect("the patch has detail");
        assert!(found.sure(), "{dx},{dy}: {found:?}");
        let moved = [
            (found.point[0] - point[0]) * 640.0,
            (found.point[1] - point[1]) * 360.0,
        ];
        assert!((moved[0] - dx).abs() < 0.2, "{dx},{dy}: {moved:?}");
        assert!((moved[1] - dy).abs() < 0.2, "{dx},{dy}: {moved:?}");
    }
}

#[test]
fn a_point_between_pixels_stays_between_them() {
    // Where the point is within its pixel is kept, not rounded away.
    let from = pyramid(640, 360, 0.0, 0.0);
    let to = pyramid(640, 360, 7.0, 4.0);
    for point in [[0.5004, 0.5011], [0.4207, 0.6123], [0.6019, 0.3958]] {
        let found = follow(&from, &to, point, Reach::Near).unwrap();
        let moved = [
            (found.point[0] - point[0]) * 640.0,
            (found.point[1] - point[1]) * 360.0,
        ];
        assert!((moved[0] - 7.0).abs() < 0.1, "{point:?}: {moved:?}");
        assert!((moved[1] - 4.0).abs() < 0.1, "{point:?}: {moved:?}");
    }
}

#[test]
fn a_long_chain_of_small_moves_does_not_drift() {
    // A move of a fraction of a pixel at each frame, as a slow push in
    // or a puppet eased into a pose has.
    let (step_x, step_y) = (0.37, -0.21);
    let frames: Vec<Pyramid> = (0..40)
        .map(|i| pyramid(640, 360, i as f32 * step_x, i as f32 * step_y))
        .collect();
    let start = [0.45, 0.55];
    let mut at = start;
    for pair in frames.windows(2) {
        let found = follow(&pair[0], &pair[1], at, Reach::Near).unwrap();
        assert!(found.sure(), "{found:?}");
        at = found.point;
    }
    let moved = [(at[0] - start[0]) * 640.0, (at[1] - start[1]) * 360.0];
    let expected = [39.0 * step_x, 39.0 * step_y];
    assert!((moved[0] - expected[0]).abs() < 0.3, "{moved:?}");
    assert!((moved[1] - expected[1]).abs() < 0.3, "{moved:?}");
}

#[test]
fn frames_of_other_sizes_line_up() {
    // A live view frame at twice the size of the frame it follows from.
    let from = pyramid(640, 360, 0.0, 0.0);
    let to = pyramid(1280, 720, 20.0, 10.0);
    let found = follow(&from, &to, [0.4, 0.6], Reach::Near).unwrap();
    assert!(found.sure());
    assert!((found.point[0] - (0.4 + 20.0 / 640.0)).abs() < 0.002);
    assert!((found.point[1] - (0.6 + 10.0 / 360.0)).abs() < 0.002);
}

#[test]
fn plain_patches_and_edges_are_not_followed() {
    let gray = vec![90u8; 320 * 240 * 4];
    let plain = Pyramid::from_rgba(320, 240, &gray).unwrap();
    assert_eq!(follow(&plain, &plain, [0.5, 0.5], Reach::Near), None);
    let busy = pyramid(640, 360, 0.0, 0.0);
    assert_eq!(follow(&busy, &busy, [0.0, 0.0], Reach::Near), None);
}

#[test]
fn something_else_is_not_sure() {
    let from = pyramid(640, 360, 0.0, 0.0);
    let rgba: Vec<u8> = (0..640 * 360 * 4)
        .map(|i: u32| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let noise = Pyramid::from_rgba(640, 360, &rgba).unwrap();
    let found = follow(&from, &noise, [0.5, 0.5], Reach::Near);
    assert!(found.is_none_or(|f| !f.sure()), "{found:?}");
}

#[test]
fn a_plain_spot_is_followed_by_the_detail_around_it() {
    // Plain for the smallest patch, with a mark a little way off that a
    // larger one takes in.
    let from = drawn(spot(332.0, 180.0, 3.0));
    let to = drawn(spot(341.0, 175.0, 3.0));
    let point = [320.5 / 640.0, 180.5 / 360.0];
    assert_eq!(quality(&from, point), Quality::Good);
    let found = follow(&from, &to, point, Reach::Near).unwrap();
    assert!(found.sure(), "{found:?}");
    let moved = [
        (found.point[0] - point[0]) * 640.0,
        (found.point[1] - point[1]) * 360.0,
    ];
    assert!((moved[0] - 9.0).abs() < 0.3, "{moved:?}");
    assert!((moved[1] + 5.0).abs() < 0.3, "{moved:?}");
    // Nothing at all within reach of the largest patch.
    assert_eq!(quality(&from, [0.2, 0.5]), Quality::Plain);
    assert_eq!(follow(&from, &to, [0.2, 0.5], Reach::Near), None);
}

#[test]
fn an_edge_alone_is_weak_and_a_corner_good() {
    // Dark on the left, light on the right.
    let edge = drawn(|x, _| if x < 320.0 { 60.0 } else { 190.0 });
    assert_eq!(quality(&edge, [0.5, 0.5]), Quality::Weak);
    // Dark only in the top left quarter.
    let corner = drawn(|x, y| if x < 320.0 && y < 180.0 { 60.0 } else { 190.0 });
    assert_eq!(quality(&corner, [0.5, 0.5]), Quality::Good);
    // Soft shading only.
    let soft = pyramid(640, 360, 0.0, 0.0);
    assert_eq!(quality(&soft, [0.5, 0.5]), Quality::Weak);
    assert_eq!(quality(&soft, [0.005, 0.5]), Quality::Plain);
}

/// Fine marks that cancel out at half the size leave that copy plain where
/// the smallest, which sees farther, is not. It is passed over.
#[test]
fn a_copy_too_plain_to_match_is_passed_over() {
    let frame = |dx: f32, dy: f32| {
        drawn(move |x, y| {
            let (u, w) = (x - 320.0 - dx, y - 180.0 - dy);
            if u.abs() > 20.0 || w.abs() > 20.0 {
                return 128.0 + 50.0 * (u * 0.11).sin() * (w * 0.13).cos();
            }
            // Each block of two by two pixels averages to the same gray.
            let block = ((u / 2.0).floor() * 1.7).sin() * ((w / 2.0).floor() * 2.3).cos();
            let sign = if (u.floor() + w.floor()) % 2.0 == 0.0 {
                1.0
            } else {
                -1.0
            };
            128.0 + 90.0 * block * sign
        })
    };
    let (from, to) = (frame(0.0, 0.0), frame(12.0, 8.0));
    let template = Template::take(&from, at([320.0, 180.0])).unwrap();
    assert_eq!(
        template.levels.each_ref().map(Option::is_some),
        [true, false, true]
    );
    let found = follow(&from, &to, at([320.0, 180.0]), Reach::Near).unwrap();
    assert!(miss(found.point, [332.0, 188.0]) < 0.5, "{found:?}");
}

#[test]
fn a_far_reach_finds_a_point_that_jumped() {
    let from = pyramid(640, 360, 0.0, 0.0);
    let to = pyramid(640, 360, 150.0, -40.0);
    let point = [0.3, 0.6];
    let near = follow(&from, &to, point, Reach::Near);
    assert!(
        near.is_none_or(|f| !f.sure() || f.point != point),
        "{near:?}"
    );
    let far = follow(&from, &to, point, Reach::Far).unwrap();
    assert!(far.sure(), "{far:?}");
    assert!(
        (far.point[0] - (0.3 + 150.0 / 640.0)).abs() < 0.001,
        "{far:?}"
    );
    assert!(
        (far.point[1] - (0.6 - 40.0 / 360.0)).abs() < 0.001,
        "{far:?}"
    );
}

#[test]
fn refining_holds_a_point_to_the_frame_it_was_placed_on() {
    let key = pyramid(640, 360, 0.0, 0.0);
    let to = pyramid(640, 360, 12.0, 5.0);
    let point = [0.5, 0.5];
    let truth = [0.5 + 12.0 / 640.0, 0.5 + 5.0 / 360.0];
    // Followed to a little off where it is.
    let near = [truth[0] + 2.4 / 640.0, truth[1] - 1.7 / 360.0];
    let refined = hold(&key, point, &to, near, Turned::NOT).unwrap();
    assert!(refined.sure(), "{refined:?}");
    assert!(to.pixels_apart(refined.point, truth) < 0.15, "{refined:?}");
}

#[test]
fn a_small_object_over_a_busy_backdrop_is_followed() {
    // About as wide as the smallest copy's patch reaches, which takes in
    // mostly the backdrop that stays where it is.
    let center = [320.0, 180.0];
    let moved = [332.0, 185.0];
    let from = object(640, center, 13.0, 0.0, 1.0);
    let to = object(640, moved, 13.0, 0.0, 1.0);
    let found = follow(&from, &to, at(center), Reach::Near).unwrap();
    assert!(found.sure(), "{found:?}");
    assert!(miss(found.point, moved) < 0.3, "{found:?}");
}

#[test]
fn a_tiny_object_is_placed_by_the_detail_the_camera_gave() {
    // Too small even for the full copy's patch, in frames twice as wide
    // as it.
    let center = [320.0, 180.0];
    let moved = [331.0, 186.0];
    let from = object(1280, center, 7.0, 0.0, 1.0);
    let to = object(1280, moved, 7.0, 0.0, 1.0);
    let found = follow(&from, &to, at(center), Reach::Near).unwrap();
    assert!(found.sure(), "{found:?}");
    assert!(miss(found.point, moved) < 0.3, "{found:?}");
    // At the full copy's width alone it is lost, rather than mistaken.
    let (from, to) = (
        object(640, center, 7.0, 0.0, 1.0),
        object(640, moved, 7.0, 0.0, 1.0),
    );
    let found = follow(&from, &to, at(center), Reach::Near);
    assert!(
        found.is_none_or(|f| !f.sure() || miss(f.point, moved) < 0.5),
        "{found:?}"
    );
}

#[test]
fn a_point_on_an_object_that_turned_or_grew_is_found() {
    let center = [320.0, 180.0];
    let moved = [326.0, 177.0];
    // A point on the object a little way off its middle.
    let point = [center[0] + 20.0, center[1] - 6.0];
    let from = object(640, center, 45.0, 0.0, 1.0);
    for (turn, growth) in [
        (25.0f32, 1.0f32),
        (-40.0, 1.0),
        (0.0, 1.25),
        (0.0, 0.8),
        (-22.0, 1.15),
    ] {
        let to = object(640, moved, 45.0, turn, growth);
        // Where the point went: turned and grown about the middle.
        let (sin, cos) = turn.to_radians().sin_cos();
        let (dx, dy) = (point[0] - center[0], point[1] - center[1]);
        let truth = [
            moved[0] + growth * (cos * dx - sin * dy),
            moved[1] + growth * (sin * dx + cos * dy),
        ];
        let found = follow(&from, &to, at(point), Reach::Near).unwrap();
        assert!(found.sure(), "{turn} {growth}: {found:?}");
        assert!(miss(found.point, truth) < 1.0, "{turn} {growth}: {found:?}");
    }
}

#[test]
fn of_two_things_alike_the_nearer_is_taken() {
    // Two puppets alike, side by side, both moved a little.
    let from = twins(&[[260.0, 180.0], [340.0, 180.0]], 25.0);
    let to = twins(&[[267.0, 183.0], [347.0, 183.0]], 25.0);
    let point = [345.0, 176.0];
    let found = follow(&from, &to, at(point), Reach::Near).unwrap();
    assert!(found.sure(), "{found:?}");
    assert!(miss(found.point, [352.0, 179.0]) < 0.3, "{found:?}");
}

#[test]
fn a_repeated_pattern_is_not_sure() {
    // Studs every 16 pixels, moved by more than a third of that.
    let studs = |dx: f32| {
        drawn(move |x, y| {
            let (u, w) = ((x - dx).rem_euclid(16.0) - 8.0, y.rem_euclid(16.0) - 8.0);
            if u * u + w * w < 25.0 { 180.0 } else { 90.0 }
        })
    };
    for dx in [6.0, 9.0] {
        let found = follow(&studs(0.0), &studs(dx), [0.5, 0.5], Reach::Near);
        assert!(found.is_none_or(|f| !f.sure()), "{dx}: {found:?}");
    }
}

#[test]
fn a_point_expected_farther_on_is_found_there() {
    // Moved farther than a point is looked for around where it was, as
    // fast as it moved the frame before.
    let center = [200.0, 180.0];
    let moved = [320.0, 186.0];
    let from = object(640, center, 40.0, 0.0, 1.0);
    let to = object(640, moved, 40.0, 0.0, 1.0);
    let expected = at([center[0] + 112.0, center[1]]);
    let found = super::follow(&from, &to, at(center), expected, Reach::Near).unwrap();
    assert!(found.sure(), "{found:?}");
    assert!(miss(found.point, moved) < 0.3, "{found:?}");
    // Without that, it is lost rather than mistaken.
    let found = follow(&from, &to, at(center), Reach::Near);
    assert!(
        found.is_none_or(|f| !f.sure() || miss(f.point, moved) < 0.5),
        "{found:?}"
    );
    // Expected farther on, but stopped where it was: found there.
    let still = object(640, center, 40.0, 0.0, 1.0);
    let found = super::follow(&from, &still, at(center), expected, Reach::Near).unwrap();
    assert!(found.sure(), "{found:?}");
    assert!(miss(found.point, center) < 0.3, "{found:?}");
}

/// Markings that do not repeat, as printed or painted ones seldom do:
/// shades at random on a grid five pixels apart, blended between, at
/// `u`, `w`.
fn speckle(u: f32, w: f32) -> f32 {
    let shade = |i: i32, j: i32| {
        let h = (i.wrapping_mul(73_856_093) ^ j.wrapping_mul(19_349_663)) as u32;
        (h.wrapping_mul(2_654_435_761) >> 24) as f32
    };
    let (x, y) = (u / 5.0 + 100.0, w / 5.0 + 100.0);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let top = shade(i, j) * (1.0 - fx) + shade(i + 1, j) * fx;
    let bottom = shade(i, j + 1) * (1.0 - fx) + shade(i + 1, j + 1) * fx;
    60.0 + 0.55 * (top * (1.0 - fy) + bottom * fy)
}

#[test]
fn a_point_partly_hidden_is_carried_by_the_detail_still_seen() {
    let center = [320.0, 180.0];
    let moved = [326.0, 183.0];
    let point = [center[0] + 6.0, center[1] - 2.0];
    let frame = |at: [f32; 2], card: bool| {
        drawn(move |x, y| {
            let (u, w) = (x - at[0], y - at[1]);
            // A plain card over half the patch around the point.
            if card && x > at[0] + 7.0 && (y - at[1]).abs() < 60.0 {
                128.0
            } else if u * u + w * w < 60.0 * 60.0 {
                speckle(u, w)
            } else {
                110.0 + 45.0 * (x * 0.09).sin() * (y * 0.11).cos()
            }
        })
    };
    let (from, to) = (frame(center, false), frame(moved, true));
    // By the picture around it alone, it is not found clearly.
    let alone = follow_one(&from, &to, at(point), at(point), Reach::Near, Effort::Full);
    assert!(
        alone.is_none_or(|f| !f.sure() || f.score < TRUSTED_SCORE),
        "{alone:?}"
    );
    let truth = [point[0] + 6.0, point[1] + 3.0];
    for found in [
        follow(&from, &to, at(point), Reach::Near),
        follow_closely(&from, &to, at(point), at(point)),
    ] {
        let found = found.unwrap();
        assert!(found.sure(), "{found:?}");
        assert!(miss(found.point, truth) < 0.5, "{found:?}");
    }
}

#[test]
fn spots_do_not_carry_a_point_far_from_where_it_was_expected() {
    // Hidden entirely, with something like it a little way off.
    let center = [320.0, 180.0];
    let point = [center[0] + 6.0, center[1] - 2.0];
    let from = drawn(move |x, y| {
        let (u, w) = (x - center[0], y - center[1]);
        if u * u + w * w < 60.0 * 60.0 {
            speckle(u, w)
        } else {
            110.0
        }
    });
    let to = drawn(move |x, y| {
        // The same markings, 20 pixels down, where it is not expected.
        let (u, w) = (x - center[0], y - center[1] - 20.0);
        if (x - point[0]).abs() < 25.0 && (y - point[1]).abs() < 25.0 {
            128.0
        } else if u * u + w * w < 60.0 * 60.0 {
            speckle(u, w)
        } else {
            110.0
        }
    });
    let found = follow(&from, &to, at(point), Reach::Near);
    assert!(found.is_none_or(|f| !f.sure()), "{found:?}");
}

#[test]
fn a_point_on_an_object_that_keeps_turning_does_not_drift() {
    // Turned by 5 degrees and grown a hair at each frame, by nearly a right
    // angle in all, so it looks nothing like it did where it was picked
    // unless the turn is kept count of.
    let center = [300.0, 180.0];
    let off = [18.0, -7.0];
    let frame = |i: usize| object(640, center, 45.0, 5.0 * i as f32, 1.004f32.powi(i as i32));
    let truth = |i: usize| {
        let (sin, cos) = (5.0 * i as f32).to_radians().sin_cos();
        let grown = 1.004f32.powi(i as i32);
        [
            center[0] + grown * (cos * off[0] - sin * off[1]),
            center[1] + grown * (sin * off[0] + cos * off[1]),
        ]
    };
    let key = frame(0);
    let (mut from, mut point, mut turned) = (key.clone(), at(truth(0)), Turned::NOT);
    for i in 1..=17 {
        let to = frame(i);
        let found = follow(&from, &to, point, Reach::Near).unwrap();
        assert!(found.sure(), "{i}: {found:?}");
        let held = hold(
            &key,
            at(truth(0)),
            &to,
            found.point,
            turned.then(found.turned),
        );
        let held = held.unwrap();
        assert!(held.score > 0.95, "{i}: {held:?}");
        assert!(miss(held.point, truth(i)) < 0.2, "{i}: {held:?}");
        (from, point, turned) = (to, held.point, held.turned);
    }
    assert!((turned.turn - 85.0).abs() < 1.0, "{turned:?}");
    assert!(
        (turned.growth - 1.004f32.powi(17)).abs() < 0.02,
        "{turned:?}"
    );
}

#[test]
fn a_place_a_little_wrong_in_every_way_is_not_sure() {
    let found = Found {
        point: [0.5, 0.5],
        turned: Turned::NOT,
        score: 0.85,
        round_trip: 0.0,
        unique: true,
        strayed: 0.0,
        evidence: Evidence::Direct,
    };
    assert!(found.sure());
    // Any one of them alone may still be the point.
    let turned = Turned {
        turn: 15.0,
        growth: 1.1,
    };
    assert!(Found { turned, ..found }.sure());
    let round_trip = 0.4;
    assert!(
        Found {
            round_trip,
            ..found
        }
        .sure()
    );
    let strayed = 40.0;
    assert!(Found { strayed, ..found }.sure());
    let all = Found {
        turned,
        round_trip,
        strayed,
        ..found
    };
    assert!(!all.sure(), "{}", all.doubt());
}

#[test]
fn turns_add_up_and_undo() {
    let turned = Turned {
        turn: 170.0,
        growth: 1.25,
    };
    let on = turned.then(Turned {
        turn: 20.0,
        growth: 0.8,
    });
    assert!((on.turn + 170.0).abs() < 0.001 && (on.growth - 1.0).abs() < 0.001);
    let undone = turned.then(turned.back());
    assert!(undone.turn.abs() < 0.001 && (undone.growth - 1.0).abs() < 0.001);
}

#[test]
fn a_plain_or_nearly_plain_frame_is_quick_to_give_up_on() {
    let textured = pyramid(640, 360, 0.0, 0.0);
    let plain = drawn(|_, _| 200.0);
    // A shade or so apart everywhere, as a wall is to a camera.
    let faint = drawn(|x, y| 200.0 + 1.5 * (x * 1.9).sin() * (y * 2.3).cos());
    let began = std::time::Instant::now();
    for to in [&plain, &faint] {
        let found = follow(&textured, to, [0.4, 0.5], Reach::Far);
        assert!(!found.is_some_and(|f| f.sure()), "{found:?}");
    }
    // It once took longer than this for each place alike among thousands.
    assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
}

#[test]
fn places_not_alike_at_all_are_not_looked_at_closer() {
    let textured = pyramid(640, 360, 0.0, 0.0);
    let plain = drawn(|_, _| 200.0);
    let patch = Patch::take(&textured.levels[0], 200, 180, 10).unwrap();
    let places = peaks(&patch, [0.0, 0.0], &plain.levels[0], [0.4, 0.5], 100);
    assert!(places.is_empty(), "{} places", places.len());
}

#[test]
fn slivers_and_sizes_too_large_to_be_true_are_not_frames() {
    // Made as wide as others, it would be far too tall.
    assert!(Pyramid::from_rgba(1, 100, &[90; 400]).is_none());
    // More pixels than can be counted.
    assert!(Pyramid::from_rgba(u32::MAX, u32::MAX, &[90; 400]).is_none());
    assert!(Pyramid::from_rgba(0, 10, &[]).is_none());
    // Upright and square ones are.
    assert!(Pyramid::from_rgba(90, 160, &[90; 90 * 160 * 4]).is_some());
}

#[test]
fn of_two_things_alike_as_near_neither_is_taken_wherever_they_fall() {
    // Moved by parts of a pixel, one may line up with the pixels of the
    // small copies and the other not, which says nothing of which it is.
    let from = twins(&[[320.0, 180.0]], 24.0);
    for part in [0.0, 0.5, 1.0, 1.5, 2.0, 2.5] {
        let to = twins(&[[270.0, 180.0], [370.0 + part, 180.0]], 24.0);
        let found = follow(&from, &to, at([320.0, 180.0]), Reach::Near);
        assert!(!found.is_some_and(|f| f.sure()), "{part}: {found:?}");
    }
}

#[test]
fn a_return_to_either_of_two_twins_is_not_sure() {
    // Only one puppet is visible now. Matching back from it gives two
    // equally plausible answers, even if one lands on the original point.
    let from = twins(&[[270.0, 180.0], [370.0, 180.0]], 25.0);
    let to = twins(&[[320.0, 180.0]], 25.0);
    for x in [270.0, 370.0] {
        let found = follow(&from, &to, at([x, 180.0]), Reach::Near);
        assert!(!found.is_some_and(|f| f.sure()), "{x}: {found:?}");
    }
}

#[test]
fn a_tilting_surface_stays_under_the_point() {
    // As the face of a prop tilts, one direction stretches and the other
    // shrinks. The point is deliberately between pixel centers.
    let point = [315.86, 173.14];
    let from = drawn(speckle);
    for (c, d) in [(0.15f32, 0.08f32), (-0.13, 0.12), (0.05, -0.18)] {
        let moved = [point[0] + 13.2, point[1] - 5.4];
        let to = drawn(|x, y| {
            let (dx, dy) = (x - moved[0], y - moved[1]);
            let det = 1.0 - c * c - d * d;
            speckle(
                point[0] + ((1.0 - c) * dx - d * dy) / det,
                point[1] + ((1.0 + c) * dy - d * dx) / det,
            )
        });
        let found = follow(&from, &to, at(point), Reach::Near).unwrap();
        assert!(found.sure(), "{c},{d} {found:?}");
        assert!(miss(found.point, moved) < 0.25, "{c},{d} {found:?}");
    }
}

#[test]
fn a_faint_copy_of_a_mark_is_less_convincing_than_a_change_in_light() {
    let point = at([320.5, 180.5]);
    let from = drawn(speckle);
    let picture = |gain: f32, light: f32| drawn(|x, y| light + gain * speckle(x - 12.0, y + 5.0));
    let lit = follow(&from, &picture(1.0, 25.0), point, Reach::Near).unwrap();
    assert!(lit.sure(), "{lit:?}");
    assert!(miss(lit.point, [332.5, 175.5]) < 0.2, "{lit:?}");
    let faint = follow(&from, &picture(0.15, 110.0), point, Reach::Near);
    assert!(!faint.is_some_and(|f| f.sure()), "{faint:?}");
}

#[test]
fn follows_a_surface_approaching_at_an_angle() {
    // One side comes closer faster, so turning and growing uniformly is
    // insufficient to describe the move.
    let point = [287.3, 165.8];
    let moved = [331.2, 182.6];
    let from = drawn(speckle);
    let to = drawn(|x, y| {
        let v = (y - moved[1]) / 1.43;
        let u = (x - moved[0] - 0.38 * v) / 1.19;
        speckle(point[0] + u, point[1] + v)
    });
    let found = follow(&from, &to, at(point), Reach::Near).unwrap();
    assert!(found.sure(), "{found:?}");
    assert!(miss(found.point, moved) < 0.5, "{found:?}");
}

#[test]
fn follows_a_stretching_surface_past_a_narrow_obstruction() {
    // The strip hides part of the patch but leaves the point in view.
    let point = [287.3, 165.8];
    let moved = [point[0] + 51.9, 185.8];
    let from = drawn(speckle);
    let to = drawn(|x, y| {
        if (x - moved[0] - 3.0).abs() < 2.0 {
            return 210.0;
        }
        let v = (y - moved[1]) / 1.25;
        let u = (x - moved[0] - 0.3 * v) / 1.19;
        speckle(point[0] + u, point[1] + v)
    });
    let found = follow(&from, &to, at(point), Reach::Near).unwrap();
    assert!(found.sure(), "{found:?}");
    assert!(miss(found.point, moved) < 0.5, "{found:?}");
}

#[test]
fn follows_a_sheared_surface_with_only_one_side_clear() {
    // The edge of the image cuts off part of the source patch. A
    // narrow post then obscures some of the markings on the other side.
    let point = [7.5, 165.8];
    let moved = [point[0] + 51.9, 185.8];
    let from = drawn(speckle);
    for slope in [-0.65, 0.35] {
        let to = drawn(|x, y| {
            if (x - moved[0] - 8.0).abs() < 2.0 {
                return 210.0;
            }
            let v = (y - moved[1]) / 1.15;
            let u = (x - moved[0] - slope * v) / 1.19;
            speckle(point[0] + u, point[1] + v)
        });
        let found = follow(&from, &to, at(point), Reach::Near).unwrap();
        assert!(found.sure(), "{found:?}");
        assert!(miss(found.point, moved) < 0.5, "{found:?}");
    }
}

#[test]
fn motion_near_the_edge_preserves_the_point_offset() {
    // This point has no room for an ordinary centered template.
    let from = drawn(speckle);
    let to = drawn(|x, y| speckle(x - 23.4, y + 7.3));
    let point = [4.2, 161.7];
    let found = follow(&from, &to, at(point), Reach::Near).unwrap();
    assert!(found.sure(), "{found:?}");
    assert!(miss(found.point, [27.6, 154.4]) < 0.5, "{found:?}");
}

#[test]
fn lighting_changes_do_not_resolve_ambiguous_matches() {
    let studs = |shift: f32| {
        drawn(|x, y| {
            let u = (x - shift).rem_euclid(16.0) - 8.0;
            let v = y.rem_euclid(16.0) - 8.0;
            if u * u + v * v < 25.6 { 180.0 } else { 90.0 }
        })
    };
    for (from, to) in [
        (
            twins(&[[320.0, 180.0]], 25.0),
            twins(&[[270.0, 180.0], [370.0, 180.0]], 25.0),
        ),
        (studs(0.0), studs(8.0)),
    ] {
        for (gain, light) in [(1.0, 20.0), (0.7, 0.0)] {
            let mut changed = to.clone();
            for level in &mut changed.levels {
                for pixel in &mut level.pixels {
                    *pixel = *pixel * gain + light;
                }
            }
            let found = follow(&from, &changed, [0.5, 0.5], Reach::Near);
            assert!(!found.is_some_and(|f| f.sure()), "{found:?}");
        }
    }
}

#[test]
fn a_change_in_light_does_not_identify_which_twin_remained() {
    let from = twins(&[[270.0, 180.0], [370.0, 180.0]], 25.0);
    for (gain, light) in [(0.8, 0.0), (1.0, 35.0), (1.0, -35.0)] {
        let mut to = twins(&[[320.0, 180.0]], 25.0);
        for level in &mut to.levels {
            for v in &mut level.pixels {
                *v = *v * gain + light;
            }
        }
        for x in [270.0, 370.0] {
            let found = follow(&from, &to, at([x, 180.0]), Reach::Near);
            assert!(
                !found.is_some_and(|f| f.sure()),
                "{gain} {light} {x} {found:?}"
            );
        }
    }
}

#[test]
fn ambiguity_is_preserved_at_the_frame_border() {
    let studs = |shift: f32| {
        drawn(|x, y| {
            let u = (x - shift).rem_euclid(20.0) - 10.0;
            let v = y.rem_euclid(20.0) - 10.0;
            if u * u + v * v < 40.0 { 180.0 } else { 90.0 }
        })
    };
    for (from, to, point) in [
        (studs(0.0), studs(10.0), [320.0, 4.0]),
        (
            twins(&[[8.0, 150.0], [8.0, 210.0]], 25.0),
            twins(&[[8.0, 180.0]], 25.0),
            [5.0, 150.0],
        ),
    ] {
        let found = follow(&from, &to, at(point), Reach::Near);
        assert!(!found.is_some_and(|f| f.sure()), "{found:?}");
    }
}

#[test]
fn a_live_view_ball_is_found_again_after_capture() {
    // Same smooth markings as the drawing viewer's live capture test.
    // A similar patch on the ball must not tie the exact match.

    fn ball(at: [f32; 2]) -> Pyramid {
        drawn(move |fx, fy| {
            let (dx, dy) = (fx - at[0], fy - at[1]);
            if fx > 560.0 && fy > 290.0 {
                128.0
            } else if dx * dx + dy * dy < 45.0 * 45.0 {
                140.0
                    + 60.0 * (dx * 0.31).sin() * (dy * 0.23).cos()
                    + 40.0 * ((dx - dy) * 0.17).sin()
            } else {
                110.0
                    + 45.0 * (fx * 0.043).sin() * (fy * 0.061).cos()
                    + 30.0 * ((fx + fy) * 0.029).sin()
            }
        })
    }

    let start = [200.0, 180.0];
    let moved = [221.0, 189.0];
    let (from, to) = (ball(start), ball(moved));
    for reach in [Reach::Near, Reach::Far] {
        let found = follow(&from, &to, at(start), reach).unwrap();
        assert!(
            found.sure() && miss(found.point, moved) < 0.5,
            "{reach:?} {found:?}"
        );
    }
}

/// The shade of a tabletop at `u`, `w` on it, with marks here and there but
/// none around the point at (500, 100).
fn marked(u: f32, w: f32) -> f32 {
    let (i, j) = ((u / 18.0).floor() as i32, (w / 18.0).floor() as i32);
    let h = (i.wrapping_mul(73_856_093) ^ j.wrapping_mul(19_349_663)) as u32;
    let h = h.wrapping_mul(2_654_435_761);
    let part = |shift: u32| ((h >> shift) & 255) as f32 / 255.0;
    let (x, y) = (
        (i as f32 + 0.3 + 0.4 * part(8)) * 18.0,
        (j as f32 + 0.3 + 0.4 * part(16)) * 18.0,
    );
    if (x - 500.0).hypot(y - 100.0) < 22.0 {
        return 120.0;
    }
    let far = (u - x).hypot(w - y);
    120.0 + (part(24) - 0.5) * 150.0 * (1.0 - (far - 3.0) / 2.0).clamp(0.0, 1.0)
}

/// The same for a tabletop with a grain all over but around the point.
fn grainy(u: f32, w: f32) -> f32 {
    let far = (u - 500.0).hypot(w - 100.0);
    120.0 + (speckle(u, w) - 120.0) * ((far - 22.0) / 6.0).clamp(0.0, 1.0)
}

/// A tabletop at an angle, from `along` farther off, and where in the
/// picture the plain point on it is.
fn over_tabletop(tabletop: fn(f32, f32) -> f32, along: f32) -> (Pyramid, [f32; 2]) {
    let picture = drawn(|x, y| {
        // How far down the picture from where the tabletop ends.
        let down = y + 120.0;
        let w = 108_000.0 / down;
        let u = (x - 320.0) * w / 300.0;
        tabletop(u + 500.0, w - along)
    });
    let y = 108_000.0 / (100.0 + along) - 120.0;
    (picture, [320.0, y])
}

#[test]
fn a_plain_place_on_a_tabletop_goes_with_the_surface() {
    // The camera comes closer, so the tabletop stretches more the nearer
    // it is.
    let (from, point) = over_tabletop(grainy, 300.0);
    let (to, moved) = over_tabletop(grainy, 200.0);
    let alone = follow(&from, &to, at(point), Reach::Near);
    assert!(!alone.is_some_and(|f| f.sure()), "{alone:?}");
    let found = follow_closely(&from, &to, at(point), at(point)).unwrap();
    assert!(found.sure(), "{found:?}");
    assert!(miss(found.point, moved) < 0.5, "{moved:?} {found:?}");
}

#[test]
fn a_plain_place_among_marks_all_alike_is_not_mistaken() {
    // Coming this much closer, any mark may be any other.
    let (from, point) = over_tabletop(marked, 300.0);
    let (to, moved) = over_tabletop(marked, 200.0);
    if let Some(found) = follow_closely(&from, &to, at(point), at(point)) {
        let right = miss(found.point, moved) < 3.0;
        assert!(right || !found.sure(), "{moved:?} {found:?}");
    }
}

#[test]
fn a_point_that_moves_on_is_followed_without_the_surface() {
    let frame = |dx: f32| drawn(move |x, y| speckle(x - dx, y));
    let point = [320.0, 180.0];
    let to = frame(12.0);
    let near = at([331.0, 180.0]);
    let found = follow_closely(&frame(0.0), &to, at(point), near).unwrap();
    assert!(
        found.sure() && miss(found.point, [332.0, 180.0]) < 0.5,
        "{found:?}"
    );
    assert!(to.scenes.lock().unwrap().is_empty());
}

#[test]
fn a_surface_that_repeats_is_not_sure() {
    // Studs again, which every patch of the surface fits as well elsewhere.
    let studs = |dx: f32| {
        drawn(move |x, y| {
            let (u, w) = ((x - dx).rem_euclid(16.0) - 8.0, y.rem_euclid(16.0) - 8.0);
            if u * u + w * w < 25.0 { 180.0 } else { 90.0 }
        })
    };
    for dx in [6.0, 9.0] {
        let found = follow_closely(&studs(0.0), &studs(dx), [0.5, 0.5], [0.5, 0.5]);
        assert!(found.is_none_or(|f| !f.sure()), "{dx}: {found:?}");
    }
}

#[test]
fn a_point_covered_up_is_not_followed_by_the_surface() {
    // A plain card, and one with marks of its own, over the point and all
    // the surface near it.
    let from = drawn(speckle);
    let point = [320.0, 180.0];
    for marked in [false, true] {
        let to = drawn(|x, y| {
            if (x - 320.0).abs() > 70.0 || (y - 180.0).abs() > 70.0 {
                speckle(x - 4.0, y)
            } else if marked {
                speckle(y + 900.0, x - 700.0)
            } else {
                200.0
            }
        });
        let found = follow_closely(&from, &to, at(point), at(point));
        assert!(!found.is_some_and(|f| f.sure()), "{marked}: {found:?}");
        assert!(anchor(&from, at(point), &to, at(point), 15.0).is_none());
    }
}

#[test]
fn a_point_that_drifted_is_brought_back_by_the_surface() {
    let point = [320.0, 180.0];
    let moved = [350.0, 172.0];
    let key = drawn(speckle);
    let to = drawn(|x, y| {
        speckle(
            point[0] + (x - moved[0]) / 1.2,
            point[1] + (y - moved[1]) / 1.1,
        )
    });
    let drifted = at([moved[0] + 6.0, moved[1] - 5.0]);
    let found = anchor(&key, at(point), &to, drifted, 15.0).unwrap();
    assert!(miss(found.point, moved) < 1.0, "{found:?}");
    // Too far from where it was followed to, the two are at odds.
    assert!(anchor(&key, at(point), &to, drifted, 5.0).is_none());
}

#[test]
fn how_the_picture_moved_is_worked_out_once_for_two_frames() {
    let frame = |dx: f32| drawn(move |x, y| speckle(x - dx, y));
    let (a, b, to) = (frame(0.0), frame(3.0), frame(6.0));
    let first = to.scene_from(&a);
    assert!(!Arc::ptr_eq(&first, &to.scene_from(&b)));
    assert!(Arc::ptr_eq(&first, &to.scene_from(&a)));
    assert!(Arc::ptr_eq(&first, &to.clone().scene_from(&a)));
    for _ in 0..KEPT_SCENES {
        to.scene_from(&frame(1.0));
    }
    assert_eq!(to.scenes.lock().unwrap().len(), KEPT_SCENES);
}
