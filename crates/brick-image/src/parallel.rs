//! Sharing work out between the cores.

use rayon::prelude::*;

/// All captures, previews and thumbnails share the same workers. Split
/// image bands for this pool even when several frames decode at once.
pub fn threads() -> usize {
    rayon::current_num_threads()
}

/// Indexed parallel iterators collect in input order without a shared
/// output lock or a sort. Borrowed image planes stay scoped to this call.
/// Alone, one thread is this one: handed to a pool of one, the work would
/// only change threads, and the benchmarks (B31) count what this one does.
pub fn map<T: Send, R: Send>(items: Vec<T>, job: impl Fn(T) -> R + Sync) -> Vec<R> {
    if items.len() <= 1 || threads() == 1 {
        return items.into_iter().map(job).collect();
    }
    items.into_par_iter().map(&job).collect()
}

pub fn each<T: Send>(items: Vec<T>, job: impl Fn(T) + Sync) {
    if items.len() <= 1 || threads() == 1 {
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

    /// The benchmarks count only what the calling thread does (B31).
    #[test]
    fn one_thread_does_the_work_where_it_is_asked_for() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .use_current_thread()
            .build()
            .unwrap();
        pool.install(|| {
            let here = std::thread::current().id();
            let ran = map(vec![(); 8], |()| std::thread::current().id());
            assert!(ran.iter().all(|id| *id == here));
            each(vec![(); 8], |()| {
                assert_eq!(std::thread::current().id(), here);
            });
        });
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
