//! Sharing work out between the cores.

use rayon::prelude::*;

/// All captures, previews and thumbnails share the same workers. Split
/// image bands for this pool even when several frames decode at once.
pub fn threads() -> usize {
    rayon::current_num_threads()
}

/// Indexed parallel iterators collect in input order without a shared
/// output lock or a sort. Borrowed image planes stay scoped to this call.
pub fn map<T: Send, R: Send>(items: Vec<T>, job: impl Fn(T) -> R + Sync) -> Vec<R> {
    if items.len() <= 1 {
        return items.into_iter().map(job).collect();
    }
    items.into_par_iter().map(&job).collect()
}

pub fn each<T: Send>(items: Vec<T>, job: impl Fn(T) + Sync) {
    if items.len() <= 1 {
        items.into_iter().for_each(job);
    } else {
        items.into_par_iter().for_each(&job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_keep_the_order_of_the_items() {
        let items: Vec<u32> = (0..100).collect();
        let squares = map(items, |n| n * n);
        assert_eq!(squares, (0..100).map(|n| n * n).collect::<Vec<_>>());
        assert!(map(Vec::<u32>::new(), |n| n).is_empty());
    }

    #[test]
    fn slices_are_changed_in_place() {
        let mut data = vec![1u8; 1000];
        each(data.chunks_mut(7).collect(), |chunk| {
            for v in chunk.iter_mut() {
                *v += 1;
            }
        });
        assert!(data.iter().all(|v| *v == 2));
    }
}
