//! Sweeps that callers share: one runs at a time, and a caller is answered
//! by the first sweep that starts after it asked.
//!
//! A caller who asks while a sweep runs waits for it to end and is answered
//! by the next, which starts then and serves everyone who asked meanwhile.
//! So a burst of asks runs at most two sweeps, the one running and one more,
//! and nobody is answered with state read before they asked.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

pub struct Sweeps<T> {
    state: Mutex<State<T>>,
    /// Signalled each time a sweep ends, or is abandoned by a panic.
    ended: Condvar,
}

struct State<T> {
    running: bool,
    /// How many sweeps have started; the running one is the last of them.
    started: u64,
    /// The number of the sweep whose outcome `last` is.
    finished: u64,
    last: Option<T>,
    /// How many callers are waiting for a sweep to end.
    waiting: usize,
}

impl<T> Default for Sweeps<T> {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                running: false,
                started: 0,
                finished: 0,
                last: None,
                waiting: 0,
            }),
            ended: Condvar::new(),
        }
    }
}

impl<T: Clone> Sweeps<T> {
    /// The outcome of a sweep that started after this call: `sweep` itself,
    /// run here when no sweep is running, or the one another caller runs
    /// once the sweep running now has ended.
    pub fn run(&self, sweep: impl FnOnce() -> T) -> T {
        let mut state = self.lock();
        let needed = state.started + 1;
        loop {
            if state.finished >= needed
                && let Some(last) = &state.last
            {
                return last.clone();
            }
            if !state.running {
                break;
            }
            state.waiting += 1;
            state = self
                .ended
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
            state.waiting -= 1;
        }
        state.running = true;
        state.started += 1;
        let number = state.started;
        drop(state);
        // Lets the next caller run a sweep when this one panics.
        let running = Running(self);
        let outcome = sweep();
        std::mem::forget(running);
        let mut state = self.lock();
        state.running = false;
        state.finished = number;
        state.last = Some(outcome.clone());
        drop(state);
        self.ended.notify_all();
        outcome
    }

    /// How many callers are waiting for a sweep to end.
    #[cfg(test)]
    fn waiting(&self) -> usize {
        self.lock().waiting
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A sweep in progress: dropped without finishing, it is abandoned.
struct Running<'a, T: Clone>(&'a Sweeps<T>);

impl<T: Clone> Drop for Running<'_, T> {
    fn drop(&mut self) {
        self.0.lock().running = false;
        self.0.ended.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};

    use super::Sweeps;
    use crate::testkit::PATIENCE;

    /// Sweeps that each answer their own number, counted, the first held
    /// until the test lets it go.
    struct World {
        sweeps: Arc<Sweeps<u64>>,
        count: Arc<AtomicU64>,
        started: (mpsc::Sender<()>, mpsc::Receiver<()>),
        release: mpsc::Sender<()>,
        held: Arc<Mutex<mpsc::Receiver<()>>>,
    }

    impl World {
        fn new() -> Self {
            let (release, held) = mpsc::channel();
            Self {
                sweeps: Arc::default(),
                count: Arc::default(),
                started: mpsc::channel(),
                release,
                held: Arc::new(Mutex::new(held)),
            }
        }

        /// A caller on its own thread, answered with a sweep's number.
        fn ask(&self) -> std::thread::JoinHandle<u64> {
            let sweeps = Arc::clone(&self.sweeps);
            let count = Arc::clone(&self.count);
            let started = self.started.0.clone();
            let held = Arc::clone(&self.held);
            std::thread::spawn(move || {
                sweeps.run(|| {
                    let number = count.fetch_add(1, Ordering::SeqCst) + 1;
                    if number == 1 {
                        started.send(()).unwrap();
                        held.lock()
                            .unwrap()
                            .recv_timeout(PATIENCE)
                            .expect("the test lets the first sweep go");
                    }
                    number
                })
            })
        }

        /// Waits until `callers` wait on the sweep running now.
        fn until_waiting(&self, callers: usize) {
            let deadline = Instant::now() + PATIENCE;
            while self.sweeps.waiting() < callers {
                assert!(
                    Instant::now() < deadline,
                    "{callers} callers did not wait within {PATIENCE:?}"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn a_burst_of_asks_runs_one_sweep_at_a_time_and_one_more_after_it() {
        let world = World::new();
        let first = world.ask();
        world
            .started
            .1
            .recv_timeout(PATIENCE)
            .expect("the first sweep started");
        let burst: Vec<_> = (0..5).map(|_| world.ask()).collect();
        world.until_waiting(5);
        world.release.send(()).unwrap();

        assert_eq!(first.join().unwrap(), 1);
        // Every caller who asked while the first ran is answered by the
        // second, which started after they asked.
        let answers: Vec<u64> = burst
            .into_iter()
            .map(|caller| caller.join().unwrap())
            .collect();
        assert_eq!(answers, vec![2; 5]);
        assert_eq!(world.count.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn an_ask_after_a_sweep_ended_runs_a_new_one() {
        let sweeps = Sweeps::default();
        assert_eq!(sweeps.run(|| 1), 1);
        assert_eq!(sweeps.run(|| 2), 2);
    }

    #[test]
    fn a_sweep_that_panics_leaves_the_next_ask_to_run_one() {
        let sweeps = Arc::new(Sweeps::default());
        let panicked = {
            let sweeps = Arc::clone(&sweeps);
            std::thread::spawn(move || sweeps.run(|| -> u64 { panic!("the sweep failed") })).join()
        };
        assert!(panicked.is_err());
        assert_eq!(sweeps.run(|| 7), 7);
    }
}
