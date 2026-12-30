//! Distributes work that finds more work.

use std::{
    num::NonZero,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    thread,
};

use pumice_core::{Control, Error};

/// The number of threads. More threads wait for each other in the file system.
const MAX_THREADS: usize = 8;

/// The jobs that wait, and the number of jobs that are not complete.
struct Queue<J> {
    waiting: Vec<J>,
    open: usize,
}

/// Ends the other threads if a job panics. They would wait forever.
struct EndOnPanic<'a, J> {
    queue: &'a Mutex<Queue<J>>,
    changed: &'a Condvar,
}

impl<J> Drop for EndOnPanic<'_, J> {
    fn drop(&mut self) {
        if thread::panicking() {
            let mut queue = lock(self.queue);
            queue.waiting.clear();
            queue.open = 0;
            self.changed.notify_all();
        }
    }
}

fn lock<J>(queue: &Mutex<Queue<J>>) -> MutexGuard<'_, Queue<J>> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Calls the function for each job on several threads. The function can add jobs
/// to the list in its last argument. Returns the result of each thread.
///
/// The newest job runs first, so the list of waiting jobs stays short.
pub(crate) fn run<J: Send, S: Default + Send>(
    jobs: Vec<J>,
    control: &Control,
    work: impl Fn(J, &mut S, &mut Vec<J>) + Sync,
) -> Result<Vec<S>, Error> {
    let threads = thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(MAX_THREADS);
    let queue = Mutex::new(Queue {
        open: jobs.len(),
        waiting: jobs,
    });
    let changed = Condvar::new();
    let worker = || {
        let _guard = EndOnPanic {
            queue: &queue,
            changed: &changed,
        };
        let mut state = S::default();
        let mut found = Vec::new();
        loop {
            let job = {
                let mut queue = changed
                    .wait_while(lock(&queue), |queue| {
                        queue.waiting.is_empty() && queue.open > 0
                    })
                    .unwrap_or_else(PoisonError::into_inner);
                match queue.waiting.pop() {
                    Some(job) => job,
                    None => return state,
                }
            };
            if !control.is_canceled() {
                work(job, &mut state, &mut found);
            }
            let mut queue = lock(&queue);
            queue.open += found.len();
            queue.open -= 1;
            let has_news = !found.is_empty() || queue.open == 0;
            queue.waiting.append(&mut found);
            if has_news {
                changed.notify_all();
            }
        }
    };
    let states = thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        threads
            .into_iter()
            .map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    if control.is_canceled() {
        return Err(Error::Canceled);
    }
    Ok(states)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_job_runs_once() {
        let sums: Vec<u64> = run(vec![1000_u64], &Control::default(), |job, sum, more| {
            *sum += 1;
            if job > 1 {
                more.extend([job / 2, job - job / 2]);
            }
        })
        .unwrap();
        // A tree with 1000 leaves has 999 inner nodes.
        assert_eq!(sums.iter().sum::<u64>(), 1999);
    }

    #[test]
    fn a_cancellation_ends_endless_work() {
        let control = Control::default();
        let result = run(vec![0_u32], &control, |job, _: &mut (), more| {
            if job == 100 {
                control.cancel();
            }
            more.push(job + 1);
        });
        assert!(matches!(result, Err(Error::Canceled)));
    }

    #[test]
    fn no_job_is_no_work() {
        let sums: Vec<u8> = run(Vec::<u8>::new(), &Control::default(), |_, _, _| {}).unwrap();
        assert!(sums.iter().all(|sum| *sum == 0));
    }

    #[test]
    #[should_panic(expected = "broken")]
    fn a_panic_does_not_block() {
        let _ = run(
            vec![0, 1, 2, 3],
            &Control::default(),
            |job, _: &mut (), _| {
                assert_ne!(job, 2, "broken");
            },
        );
    }
}
