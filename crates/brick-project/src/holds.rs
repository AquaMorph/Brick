//! A frame and its holds as one run of a take's frames (AT10, AT22), and
//! where the capture point (AT13) goes as runs change.

use std::ops::Range;

/// The timeline positions of the frame at `index` and its holds, the frames
/// right beside it that repeat its image (AT10, AT22). The capture point
/// (AT13) splits them, so live view is never inside them.
pub fn run_at(frames: &[u32], index: usize, point: usize) -> Range<usize> {
    let Some(&number) = frames.get(index) else {
        return index..index;
    };
    let (low, high) = if index < point {
        (0, point.min(frames.len()))
    } else {
        (point, frames.len())
    };
    let start = frames[low..index]
        .iter()
        .rposition(|&n| n != number)
        .map_or(low, |i| low + i + 1);
    let end = frames[index..high]
        .iter()
        .position(|&n| n != number)
        .map_or(high, |i| index + i);
    start..end
}

/// The gap a move into `gap` uses: a gap between a frame and its holds is
/// taken as the gap after them (AT22).
pub fn run_edge(frames: &[u32], gap: usize, point: usize) -> usize {
    if gap == 0 || gap >= frames.len() || gap == point || frames[gap - 1] != frames[gap] {
        gap
    } else {
        run_at(frames, gap, point).end
    }
}

/// Makes the frame and holds at `run` `len` frames long by adding or
/// removing holds at their end (AT10). The frame itself always stays.
pub fn resize_run(frames: &mut Vec<u32>, run: Range<usize>, len: usize) {
    let Some(&number) = frames.get(run.start) else {
        return;
    };
    let len = len.max(1);
    let end = run.end.min(frames.len());
    if len < run.len() {
        frames.drain(run.start + len..end);
    } else {
        frames.splice(end..end, std::iter::repeat_n(number, len - run.len()));
    }
}

/// Where the capture point (AT13) is after the frames at `run` are made
/// `len` frames long. The capture point is never inside them (`run_at`).
pub fn point_after_resize(point: usize, run: Range<usize>, len: usize) -> usize {
    if point >= run.end {
        point + len - run.len()
    } else {
        point
    }
}

/// Where the capture point (AT13) is after the frames at `run` move into
/// `gap`. Moved into the capture point, they go on the side of it they came
/// from.
pub fn point_after_move(point: usize, run: Range<usize>, gap: usize) -> usize {
    let n = run.len();
    let before = point >= run.end;
    let left = if before { point - n } else { point };
    let at = if gap >= run.end { gap - n } else { gap };
    if left > at || (left == at && before) {
        left + n
    } else {
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_are_linked_to_their_frame() {
        let frames = [1, 2, 2, 2, 3, 3];
        assert_eq!(run_at(&frames, 0, 6), 0..1);
        assert_eq!(run_at(&frames, 1, 6), 1..4);
        assert_eq!(run_at(&frames, 3, 6), 1..4);
        assert_eq!(run_at(&frames, 5, 6), 4..6);
        // The capture point splits them.
        assert_eq!(run_at(&frames, 1, 2), 1..2);
        assert_eq!(run_at(&frames, 3, 2), 2..4);
        // A move into the gap between holds goes after them.
        assert_eq!(run_edge(&frames, 2, 6), 4);
        assert_eq!(run_edge(&frames, 1, 6), 1);
        assert_eq!(run_edge(&frames, 2, 2), 2);
    }

    #[test]
    fn holds_grow_and_shrink_at_their_end() {
        let mut frames = vec![1, 2, 3];
        resize_run(&mut frames, 1..2, 4);
        assert_eq!(frames, [1, 2, 2, 2, 2, 3]);
        resize_run(&mut frames, 1..5, 2);
        assert_eq!(frames, [1, 2, 2, 3]);
        // The frame itself always stays.
        resize_run(&mut frames, 1..3, 0);
        assert_eq!(frames, [1, 2, 3]);
        // A frame that is not there is not held.
        resize_run(&mut frames, 9..10, 2);
        assert_eq!(frames, [1, 2, 3]);
    }

    #[test]
    fn capture_point_follows_resized_and_moved_holds() {
        // Frames before the capture point push it along.
        assert_eq!(point_after_resize(5, 1..3, 4), 7);
        assert_eq!(point_after_resize(3, 1..3, 1), 2);
        // Frames after it leave it where it is.
        assert_eq!(point_after_resize(1, 1..3, 4), 1);
        // [a a b | c] moving a's to the end: [b | c a a]
        assert_eq!(point_after_move(3, 0..2, 4), 1);
        // [a | b b c] moving b's to the start: [b b a | c]
        assert_eq!(point_after_move(1, 1..3, 0), 3);
        // Moved into the capture point, they stay on their side of it.
        assert_eq!(point_after_move(3, 0..2, 3), 3);
        assert_eq!(point_after_move(1, 1..3, 1), 1);
        // Moves on one side of it leave it alone.
        assert_eq!(point_after_move(4, 0..1, 3), 4);
    }
}
