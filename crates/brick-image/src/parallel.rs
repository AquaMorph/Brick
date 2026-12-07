//! Sharing work out between the cores.

use std::num::NonZeroUsize;
use std::sync::Mutex;
use std::thread;

/// How many threads work is shared out between: one for each core.
pub fn threads() -> usize {
    thread::available_parallelism().map_or(1, NonZeroUsize::get)
}

/// `job` done to each of `items`, the results in the order of the items.
/// The items are shared out between a thread for each core, each taking the
/// next item once it is done with one, so a slow item or a slow core holds
/// up only its own thread.
pub fn map<T: Send, R: Send>(items: Vec<T>, job: impl Fn(T) -> R + Sync) -> Vec<R> {
    let count = items.len();
    let workers = threads().min(count);
    if workers <= 1 {
        return items.into_iter().map(job).collect();
    }
    let queue = Mutex::new(items.into_iter().enumerate());
    let done = Mutex::new(Vec::with_capacity(count));
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    // A thread that panicked poisons the queue, and the
                    // scope panics once every thread has stopped.
                    let Some((index, item)) = queue.lock().ok().and_then(|mut q| q.next()) else {
                        break;
                    };
                    let result = job(item);
                    if let Ok(mut done) = done.lock() {
                        done.push((index, result));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

/// [`map`] for jobs with nothing to return.
pub fn each<T: Send>(items: Vec<T>, job: impl Fn(T) + Sync) {
    map(items, job);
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
            chunk.iter_mut().for_each(|v| *v += 1);
        });
        assert!(data.iter().all(|v| *v == 2));
    }
}
