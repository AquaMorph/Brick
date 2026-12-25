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
}
