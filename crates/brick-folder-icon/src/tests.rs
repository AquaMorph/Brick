use super::*;

const BLUE: [u8; 4] = [100, 150, 200, 255];
const BRICK: [u8; 4] = [0x96, 0x2a, 0x1e, 255];
const MARK: [u8; 4] = [0xde, 0xde, 0xde, 255];

/// A flat, opaque canvas `size` pixels on a side.
fn canvas(size: u32, color: [u8; 4]) -> Vec<u8> {
    color.repeat((size * size) as usize)
}

fn pixel(pixels: &[u8], size: u32, [x, y]: [u32; 2]) -> [u8; 4] {
    let at = ((y * size + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

const MIDDLE: Place = Place {
    center: [0.5, 0.5],
    height: 0.5,
};

#[test]
fn the_folder_turns_brick_red_with_a_light_gray_buddy() {
    let size = 256;
    let mut pixels = canvas(size, BLUE);
    brand(&mut pixels, size, MIDDLE);
    // Buddy's front face, left of the screen.
    assert_eq!(pixel(&pixels, size, [94, 134]), MARK);
    // Inside the screen, cut out of Buddy.
    assert_eq!(pixel(&pixels, size, [110, 140]), BRICK);
    // The corners are far from Buddy.
    assert_eq!(pixel(&pixels, size, [2, 2]), BRICK);
    assert_eq!(pixel(&pixels, size, [253, 253]), BRICK);
}

#[test]
fn shading_is_kept_relative_to_the_front() {
    let size = 64;
    let mut pixels = canvas(size, BLUE);
    // A darker band along the top, as the back of a folder.
    for at in 0..(size * 4) as usize {
        pixels[at * 4..at * 4 + 3].copy_from_slice(&[50, 75, 100]);
    }
    brand(&mut pixels, size, MIDDLE);
    let [r, g, b, _] = pixel(&pixels, size, [1, 1]);
    // Half as light as the front, so half the brick red.
    assert!(r.abs_diff(0x96 / 2) <= 1 && g.abs_diff(0x2a / 2) <= 1 && b.abs_diff(0x1e / 2) <= 1);
}

#[test]
fn white_and_gray_parts_keep_their_color() {
    let size = 64;
    let paper = [245, 245, 245, 255];
    let mut pixels = canvas(size, paper);
    brand(
        &mut pixels,
        size,
        Place {
            center: [2.0, 2.0],
            height: 0.5,
        },
    );
    assert!(pixels.as_chunks::<4>().0.iter().all(|p| *p == paper));
}

#[test]
fn transparent_pixels_stay_transparent() {
    let size = 64;
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    brand(&mut pixels, size, MIDDLE);
    assert!(pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
}

#[test]
fn buddy_is_cut_off_at_the_sides_rather_than_panicking() {
    for size in [1, 16, 32] {
        for center in [[0.0, 0.0], [1.0, 1.0], [-1.0, 2.0]] {
            let mut pixels = canvas(size, BLUE);
            brand(
                &mut pixels,
                size,
                Place {
                    center,
                    height: 0.8,
                },
            );
        }
    }
}

#[test]
fn premultiplying_and_back_keeps_the_color() {
    let mut pixels = vec![200, 100, 50, 128, 10, 20, 30, 255, 7, 8, 9, 0];
    let before = pixels.clone();
    premultiply(&mut pixels);
    assert_eq!(&pixels[..4], &[100, 50, 25, 128]);
    assert_eq!(&pixels[8..], &[0, 0, 0, 0]);
    unpremultiply(&mut pixels);
    for (after, before) in pixels[..8].iter().zip(&before[..8]) {
        assert!(after.abs_diff(*before) <= 1, "{after} from {before}");
    }
}

#[test]
fn ico_lists_each_png_with_its_size_and_place() {
    let images = vec![(16, vec![1, 2, 3]), (256, vec![4, 5])];
    let file = ico(&images);
    assert_eq!(&file[..6], &[0, 0, 1, 0, 2, 0]);
    // The first image's entry: 16 by 16, 3 bytes, after the header and
    // both entries.
    assert_eq!(&file[6..10], &[16, 16, 0, 0]);
    assert_eq!(&file[14..18], &3u32.to_le_bytes());
    assert_eq!(&file[18..22], &38u32.to_le_bytes());
    // 256 is written as 0.
    assert_eq!(&file[22..24], &[0, 0]);
    assert_eq!(&file[34..38], &41u32.to_le_bytes());
    assert_eq!(&file[38..], &[1, 2, 3, 4, 5]);
}

#[test]
fn png_is_read_back_as_drawn() {
    let size = 8;
    let pixels = canvas(size, BLUE);
    let file = png(&pixels, size).unwrap();
    let back = image::load_from_memory(&file).unwrap().to_rgba8();
    assert_eq!(back.into_raw(), pixels);
}

#[cfg(unix)]
mod linux {
    use std::path::Path;

    use super::super::linux::{file_uri, folder_art, with_icon};

    #[test]
    fn the_folder_is_opaque_in_the_middle_and_clear_in_the_corners() {
        let size = 64;
        let pixels = folder_art(size);
        assert_eq!(pixels.len(), (size * size * 4) as usize);
        let alpha = |x: u32, y: u32| pixels[((y * size + x) * 4 + 3) as usize];
        assert_eq!(alpha(32, 40), 255);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(63, 63), 0);
        // Above the front, right of the tab, is clear.
        assert_eq!(alpha(50, 4), 0);
    }

    #[test]
    fn a_new_directory_file_gets_an_entry_with_the_icon() {
        assert_eq!(
            with_icon("", "/films/A/.brick-folder.png").as_deref(),
            Some("[Desktop Entry]\nIcon=/films/A/.brick-folder.png\n")
        );
    }

    #[test]
    fn other_settings_in_the_directory_file_are_kept() {
        let before = "[Dolphin]\nViewMode=1\n\n[Desktop Entry]\nName=A\n\n[Other]\nX=1\n";
        assert_eq!(
            with_icon(before, "/A/.brick-folder.png").as_deref(),
            Some(
                "[Dolphin]\nViewMode=1\n\n[Desktop Entry]\nName=A\n\nIcon=/A/.brick-folder.png\n[Other]\nX=1\n"
            )
        );
        assert_eq!(
            with_icon("[Dolphin]\nViewMode=1", "/A/.brick-folder.png").as_deref(),
            Some("[Dolphin]\nViewMode=1\n\n[Desktop Entry]\nIcon=/A/.brick-folder.png\n")
        );
    }

    #[test]
    fn a_moved_project_has_its_icon_pointed_at_again() {
        let before = "[Desktop Entry]\nIcon=/old/A/.brick-folder.png\n";
        assert_eq!(
            with_icon(before, "/new/A/.brick-folder.png").as_deref(),
            Some("[Desktop Entry]\nIcon=/new/A/.brick-folder.png\n")
        );
        assert_eq!(with_icon(before, "/old/A/.brick-folder.png"), None);
    }

    #[test]
    fn an_icon_the_user_chose_is_kept() {
        assert_eq!(
            with_icon("[Desktop Entry]\nIcon=folder-red\n", "/A/.brick-folder.png"),
            None
        );
    }

    #[test]
    fn file_uris_escape_what_is_not_plain() {
        assert_eq!(
            file_uri(Path::new("/home/me/My Film #2/.brick-folder.png")),
            "file:///home/me/My%20Film%20%232/.brick-folder.png"
        );
        assert_eq!(file_uri(Path::new("/é")), "file:///%C3%A9");
    }
}
