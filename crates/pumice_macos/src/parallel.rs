//! Distributes work that finds more work.

use std::{
    num::NonZero,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use pumice_core::{Control, Error};

/// The number of threads. More threads wait for each other in the file system.
const MAX_THREADS: usize = 8;
/// The time between two checks of the cancellation and of the deadline.
const CHECK_INTERVAL: Duration = Duration::from_millis(100);
/// The number of left threads that prevents more work. Each call leaves at most
/// [`MAX_THREADS`] threads, so the user can end three calls before an answer.
const MAX_LEFT_THREADS: usize = 3 * MAX_THREADS;

/// The end of the time for some work. The work keeps the results until then.
#[derive(Debug, Default)]
pub(crate) struct Deadline {
    /// `None` means that the work has no limit.
    end: Option<Instant>,
    was_reached: AtomicBool,
}

impl Deadline {
    pub fn after(time: Duration) -> Self {
        Self {
            end: Some(Instant::now() + time),
            was_reached: AtomicBool::new(false),
        }
    }

    /// Returns whether the caller must leave out a part of the work.
    pub fn is_over(&self) -> bool {
        let is_over = self.end.is_some_and(|end| Instant::now() >= end);
        if is_over {
            self.was_reached.store(true, Ordering::Relaxed);
        }
        is_over
    }

    /// Returns whether a caller left out a part of the work.
    pub fn was_reached(&self) -> bool {
        self.was_reached.load(Ordering::Relaxed)
    }
}

/// The threads that still read something after the end of their work, such as a folder
/// whose access needs an answer of the user.
static LEFT_THREADS: LeftThreads = LeftThreads(Mutex::new(Vec::new()));

/// Threads that nobody waits for. Each of them ends after macOS answers.
struct LeftThreads(Mutex<Vec<JoinHandle<()>>>);

impl LeftThreads {
    fn add(&self, thread: JoinHandle<()>) {
        lock(&self.0).push(thread);
    }

    /// Returns the number of threads that did not end.
    fn count(&self) -> usize {
        let mut threads = lock(&self.0);
        threads.retain(|thread| !thread.is_finished());
        threads.len()
    }
}

/// The state that the threads and the caller share.
struct Queue<J, S> {
    waiting: Vec<J>,
    /// The job that each thread reads now.
    reading: Vec<Option<J>>,
    /// The result of each thread. During its work, the thread has the result itself.
    states: Vec<S>,
    /// The number of threads that change their result.
    working: usize,
    /// Whether no thread can start another job.
    has_ended: bool,
}

impl<J, S> Queue<J, S> {
    fn is_empty(&self) -> bool {
        self.waiting.is_empty() && self.working == 0 && self.reading.iter().all(Option::is_none)
    }
}

struct Shared<J, S> {
    queue: Mutex<Queue<J, S>>,
    changed: Condvar,
}

/// Ends the other threads if a job panics. They would wait forever.
struct EndOnPanic<'a, J, S> {
    shared: &'a Shared<J, S>,
    index: usize,
    is_working: bool,
}

impl<J, S> Drop for EndOnPanic<'_, J, S> {
    fn drop(&mut self) {
        if thread::panicking() {
            let mut queue = lock(&self.shared.queue);
            // The caller can have taken the list already.
            if let Some(job) = queue.reading.get_mut(self.index) {
                *job = None;
            }
            queue.working -= usize::from(self.is_working);
            queue.has_ended = true;
            self.shared.changed.notify_all();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The results of the threads, and the jobs without a result.
#[derive(Debug)]
pub(crate) struct Results<J, S> {
    pub states: Vec<S>,
    /// The jobs that did not end before the deadline.
    pub left: Vec<J>,
}

/// Performs jobs on several threads. For each job, a thread calls `read`, and then
/// `work` with the answer. `work` can add jobs to the list in its last argument.
///
/// macOS can ask the user during `read`, and no function ends the call. After a
/// cancellation or the deadline, the function therefore leaves the threads in `read`
/// alone, and their answers have no effect. It waits only for the threads in `work`.
///
/// The newest job runs first, so the list of waiting jobs stays short.
///
/// # Errors
///
/// Returns [`Error::Canceled`] after a cancellation, and [`Error::NoAnswer`] if too many
/// threads of earlier calls still wait for macOS.
pub(crate) fn run<J, W, A, S>(
    jobs: Vec<J>,
    control: &Control,
    deadline: &Deadline,
    read: impl Fn(&J, &mut W) -> A + Send + Sync + 'static,
    work: impl Fn(J, A, &mut S, &mut Vec<J>) + Send + Sync + 'static,
) -> Result<Results<J, S>, Error>
where
    J: Clone + Send + 'static,
    W: Default,
    S: Default + Send + 'static,
{
    run_with(&LEFT_THREADS, jobs, control, deadline, read, work)
}

fn run_with<J, W, A, S>(
    left_threads: &LeftThreads,
    jobs: Vec<J>,
    control: &Control,
    deadline: &Deadline,
    read: impl Fn(&J, &mut W) -> A + Send + Sync + 'static,
    work: impl Fn(J, A, &mut S, &mut Vec<J>) + Send + Sync + 'static,
) -> Result<Results<J, S>, Error>
where
    J: Clone + Send + 'static,
    W: Default,
    S: Default + Send + 'static,
{
    if control.is_canceled() {
        return Err(Error::Canceled);
    }
    if jobs.is_empty() || deadline.is_over() {
        let states = Vec::new();
        return Ok(Results { states, left: jobs });
    }
    if left_threads.count() >= MAX_LEFT_THREADS {
        return Err(Error::NoAnswer);
    }
    let count = thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(MAX_THREADS);
    let shared = Arc::new(Shared {
        queue: Mutex::new(Queue {
            waiting: jobs,
            reading: vec![None; count],
            states: (0..count).map(|_| S::default()).collect(),
            working: 0,
            has_ended: false,
        }),
        changed: Condvar::new(),
    });
    let functions = Arc::new((read, work));
    let threads: Vec<_> = (0..count)
        .map(|index| {
            let shared = Arc::clone(&shared);
            let functions = Arc::clone(&functions);
            thread::spawn(move || perform(&shared, index, &functions.0, &functions.1))
        })
        .collect();

    let mut queue = lock(&shared.queue);
    loop {
        if !queue.has_ended && (control.is_canceled() || deadline.is_over()) {
            queue.has_ended = true;
            shared.changed.notify_all();
        }
        if queue.has_ended && queue.working == 0 {
            break;
        }
        let waited = shared.changed.wait_timeout(queue, CHECK_INTERVAL);
        queue = waited.unwrap_or_else(PoisonError::into_inner).0;
    }
    let states = std::mem::take(&mut queue.states);
    let mut left = std::mem::take(&mut queue.waiting);
    let reading = std::mem::take(&mut queue.reading);
    drop(queue);
    for (thread, job) in threads.into_iter().zip(reading) {
        if let Some(job) = job {
            left.push(job);
            left_threads.add(thread);
        } else if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    }
    if control.is_canceled() {
        return Err(Error::Canceled);
    }
    Ok(Results { states, left })
}

/// Performs jobs until the queue ends.
fn perform<J: Clone, W: Default, A, S: Default>(
    shared: &Shared<J, S>,
    index: usize,
    read: &impl Fn(&J, &mut W) -> A,
    work: &impl Fn(J, A, &mut S, &mut Vec<J>),
) {
    let mut guard = EndOnPanic {
        shared,
        index,
        is_working: false,
    };
    let mut reader = W::default();
    let mut found = Vec::new();
    loop {
        let mut queue = shared
            .changed
            .wait_while(lock(&shared.queue), |queue| {
                queue.waiting.is_empty() && !queue.has_ended
            })
            .unwrap_or_else(PoisonError::into_inner);
        if queue.has_ended {
            return;
        }
        let Some(job) = queue.waiting.pop() else {
            continue;
        };
        queue.reading[index] = Some(job.clone());
        drop(queue);
        let answer = read(&job, &mut reader);

        let mut queue = lock(&shared.queue);
        // The caller has the results already, or takes them now.
        if queue.has_ended {
            return;
        }
        queue.reading[index] = None;
        queue.working += 1;
        guard.is_working = true;
        let mut state = std::mem::take(&mut queue.states[index]);
        drop(queue);
        work(job, answer, &mut state, &mut found);

        let mut queue = lock(&shared.queue);
        queue.states[index] = state;
        queue.working -= 1;
        guard.is_working = false;
        let has_news = !found.is_empty();
        queue.waiting.append(&mut found);
        queue.has_ended |= queue.is_empty();
        if has_news || queue.has_ended {
            shared.changed.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The time of an invented question of macOS.
    const QUESTION: Duration = Duration::from_secs(1);

    fn no_threads() -> LeftThreads {
        LeftThreads(Mutex::new(Vec::new()))
    }

    /// Performs work that waits for nothing.
    fn run<J: Clone + Send + 'static, S: Default + Send + 'static>(
        jobs: Vec<J>,
        control: &Control,
        work: impl Fn(J, &mut S, &mut Vec<J>) + Send + Sync + 'static,
    ) -> Result<Vec<S>, Error> {
        let work = move |job, (), state: &mut S, more: &mut Vec<J>| work(job, state, more);
        let read = |_: &J, (): &mut ()| ();
        let results = super::run(jobs, control, &Deadline::default(), read, work)?;
        assert!(results.left.is_empty());
        Ok(results.states)
    }

    /// Performs jobs from 0 to 9. macOS asks the user before it answers the job 3.
    fn ask(
        threads: &LeftThreads,
        control: &Control,
        deadline: &Deadline,
    ) -> Result<Results<u32, Vec<u32>>, Error> {
        run_with(
            threads,
            (0..10).collect(),
            control,
            deadline,
            |job: &u32, (): &mut ()| {
                if *job == 3 {
                    thread::sleep(QUESTION);
                }
            },
            |job, (), done: &mut Vec<u32>, _| done.push(job),
        )
    }

    #[test]
    fn a_deadline_ends_a_question_and_keeps_the_other_results() {
        let threads = no_threads();
        let start = Instant::now();
        let deadline = Deadline::after(QUESTION / 4);
        let results = ask(&threads, &Control::default(), &deadline).unwrap();
        assert!(start.elapsed() < QUESTION);
        assert!(deadline.was_reached());
        assert_eq!(results.left, [3]);
        let mut done = results.states.concat();
        done.sort_unstable();
        assert_eq!(done, [0, 1, 2, 4, 5, 6, 7, 8, 9]);
        // The thread ends after the answer.
        assert_eq!(threads.count(), 1);
        thread::sleep(2 * QUESTION);
        assert_eq!(threads.count(), 0);
    }

    #[test]
    fn a_cancellation_ends_a_question() {
        let threads = no_threads();
        let control = Control::default();
        let start = Instant::now();
        let late = control.clone();
        let user = thread::spawn(move || {
            thread::sleep(QUESTION / 4);
            late.cancel();
        });
        let result = ask(&threads, &control, &Deadline::default());
        assert!(matches!(result, Err(Error::Canceled)));
        assert!(start.elapsed() < QUESTION);
        user.join().unwrap();
    }

    #[test]
    fn an_answer_in_time_is_complete() {
        let threads = no_threads();
        let results = ask(&threads, &Control::default(), &Deadline::default()).unwrap();
        assert_eq!(results.states.concat().len(), 10);
        assert!(results.left.is_empty());
        assert_eq!(threads.count(), 0);
    }

    #[test]
    fn the_number_of_left_threads_has_a_limit() {
        let threads = no_threads();
        for _ in 0..MAX_LEFT_THREADS {
            threads.add(thread::spawn(|| thread::sleep(QUESTION)));
        }
        let ask = || ask(&threads, &Control::default(), &Deadline::default());
        assert!(matches!(ask(), Err(Error::NoAnswer)));
        thread::sleep(2 * QUESTION);
        assert!(ask().is_ok());
    }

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
        let own = control.clone();
        let result = run(vec![0_u32], &control, move |job, (): &mut (), more| {
            if job == 100 {
                own.cancel();
            }
            more.push(job + 1);
        });
        assert!(matches!(result, Err(Error::Canceled)));
    }

    #[test]
    fn a_deadline_remembers_the_missing_work() {
        let none = Deadline::default();
        assert!(!none.is_over());
        let late = Deadline::after(Duration::from_secs(60));
        assert!(!late.is_over() && !late.was_reached());
        let over = Deadline::after(Duration::ZERO);
        // The work can end before the first check.
        assert!(!over.was_reached());
        assert!(over.is_over() && over.was_reached());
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
            |job, (): &mut (), _| {
                assert_ne!(job, 2, "broken");
            },
        );
    }
}
