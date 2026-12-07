//! Large buffers kept from one picture for the next.
//!
//! Memory fresh from the operating system is cleared a page at a time the
//! first time it is written, which for the tens of megabytes a large
//! picture takes to decode costs about as long as decoding it (R15). The
//! buffers a picture needs along the way are kept for the next one
//! instead, which is the same size when it comes from the same camera.

use std::sync::Mutex;

/// The most buffers kept of one kind: as many as a picture is read in
/// parts on a machine with many cores, with room to spare.
const MAX_KEPT: usize = 512;

/// The most bytes kept of one kind: what the largest picture a capture is
/// made of needs along the way, a 4K webcam's frame decoded whole.
const MAX_BYTES: usize = 64 << 20;

/// Buffers of one kind kept for later.
pub struct Pool<T> {
    kept: Mutex<Vec<Vec<T>>>,
}

/// Buffers of bytes, such as planes of samples.
pub static BYTES: Pool<u8> = Pool::new();

/// Buffers of a block's coefficients.
pub static COEFFICIENTS: Pool<i16> = Pool::new();

impl<T> Pool<T> {
    const fn new() -> Self {
        Self {
            kept: Mutex::new(Vec::new()),
        }
    }

    /// An empty buffer that holds at least `capacity` values without
    /// growing: the smallest kept one that does, or a new one.
    pub fn take(&self, capacity: usize) -> Vec<T> {
        if let Ok(mut kept) = self.kept.lock() {
            let fits = kept
                .iter()
                .enumerate()
                .filter(|(_, buffer)| buffer.capacity() >= capacity)
                .min_by_key(|(_, buffer)| buffer.capacity())
                .map(|(index, _)| index);
            if let Some(index) = fits {
                let mut buffer = kept.swap_remove(index);
                buffer.clear();
                return buffer;
            }
        }
        Vec::with_capacity(capacity)
    }

    /// A buffer of `len` copies of `value`, kept or new.
    pub fn filled(&self, len: usize, value: T) -> Vec<T>
    where
        T: Clone,
    {
        let mut buffer = self.take(len);
        buffer.resize(len, value);
        buffer
    }

    /// Keeps `buffer` for later. The smallest buffers are let go first
    /// when too many are kept, as the largest cost the most to make again.
    pub fn give(&self, buffer: Vec<T>) {
        if buffer.capacity() == 0 {
            return;
        }
        let Ok(mut kept) = self.kept.lock() else {
            return;
        };
        kept.push(buffer);
        let size = std::mem::size_of::<T>().max(1);
        let mut bytes: usize = kept.iter().map(|b| b.capacity() * size).sum();
        while kept.len() > MAX_KEPT || bytes > MAX_BYTES {
            let smallest = kept
                .iter()
                .enumerate()
                .min_by_key(|(_, buffer)| buffer.capacity())
                .map(|(index, _)| index);
            let Some(smallest) = smallest else { break };
            bytes -= kept.swap_remove(smallest).capacity() * size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffers_are_kept_and_given_again() {
        let pool = Pool::<u32>::new();
        let mut buffer = pool.take(1000);
        buffer.extend(0..1000);
        let at = buffer.as_ptr();
        pool.give(buffer);
        // The kept buffer is given again, empty.
        let again = pool.take(500);
        assert_eq!(again.as_ptr(), at);
        assert!(again.is_empty() && again.capacity() >= 1000);
        // One too small for what is asked is not.
        pool.give(again);
        assert!(pool.take(5000).capacity() >= 5000);
        assert_eq!(pool.filled(3, 7), [7, 7, 7]);
    }

    #[test]
    fn the_smallest_are_let_go_first() {
        let pool = Pool::<u8>::new();
        for _ in 0..MAX_KEPT + 10 {
            pool.give(Vec::with_capacity(16));
        }
        pool.give(Vec::with_capacity(1 << 20));
        let kept = pool.kept.lock().unwrap();
        assert_eq!(kept.len(), MAX_KEPT);
        assert!(kept.iter().any(|b| b.capacity() >= 1 << 20));
    }
}
