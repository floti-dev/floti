//! A key kept in this OS's store (the Keychain, the Secret Service), opened
//! the first time a value is sealed or unsealed, off the caller's thread,
//! with a bound on how long a caller waits for it.
//!
//! Reading the key can wait on the user for as long as they take: a Keychain
//! prompt to allow, a keyring to unlock. It can wait for ever: macOS has been
//! seen to start the prompt's process without ever drawing it. No such read
//! can be cancelled, so each runs on a thread of its own that nothing joins.
//! A caller waits for it at most the opener's bound, then fails with
//! [`SealError::Waiting`], and the read goes on: a later use finds the key
//! once the user has answered, and every use meanwhile waits on the same
//! read rather than starting another. A host stopping does not wait on that
//! thread, and the thread holds no lock anything else waits on.
//!
//! A read that fails leaves the error for [`SecretSeal::standing`] to say,
//! and the next use reads again: a prompt denied or closed asks again, and a
//! keyring that starts later is found then.
//!
//! The standing says the store is waiting on the user only once a caller has
//! waited out its patience: a read the store answers at once is never shown
//! as waiting. Whoever watches the standing is told then, and when the read
//! ends, one at a time, each reading the standing as it is by its turn, so
//! the last thing told is always where the read ended.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::{KeySeal, SealError, SealStanding, SecretSeal, StandingMoved};

/// How long a seal or an unseal waits for a key being read before it says
/// the store is waiting on the user. Under the host's five seconds for work
/// still running as it stops, so a stop never waits past it on a read.
pub const KEY_PATIENCE: Duration = Duration::from_secs(4);

/// What reads the key, or makes and stores it: blocking, for as long as the
/// OS's store takes.
type OpenKey = dyn Fn() -> Result<KeySeal, SealError> + Send + Sync;

pub struct KeyOpener {
    shared: Arc<Shared>,
    open: Arc<OpenKey>,
    /// What [`SealError::Waiting`] says: what the user should look for.
    waiting: String,
    /// How long a caller waits for a read.
    patience: Duration,
}

struct Shared {
    state: Mutex<State>,
    /// Notified when a read ends.
    ended: Condvar,
    moved: Mutex<Option<StandingMoved>>,
    /// Held while the watcher is told, so tellings never overlap.
    telling: Mutex<()>,
}

enum State {
    Unasked,
    /// A read is going. `waited`: a caller has waited out its patience on
    /// it, so the store is waiting on the user.
    Opening {
        waited: bool,
    },
    Open(Arc<KeySeal>),
    Failed(SealError),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// Tells whoever watches the standing, after any telling still going.
    /// Never called with `state` held: what it is told reads the standing.
    fn tell(&self) {
        let _turn = lock(&self.telling);
        let moved = lock(&self.moved).clone();
        if let Some(moved) = moved {
            moved();
        }
    }
}

impl KeyOpener {
    /// An opener that reads the key with `open` the first time it is
    /// needed, and has callers wait at most `patience` for it, then fail
    /// saying `waiting`. Making it reads nothing.
    pub fn new(
        open: impl Fn() -> Result<KeySeal, SealError> + Send + Sync + 'static,
        waiting: impl Into<String>,
        patience: Duration,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::Unasked),
                ended: Condvar::new(),
                moved: Mutex::new(None),
                telling: Mutex::new(()),
            }),
            open: Arc::new(open),
            waiting: waiting.into(),
            patience,
        }
    }

    /// The key: at once when it was read, or after a read this call starts
    /// or one already going, for at most the opener's patience.
    pub fn key(&self) -> Result<Arc<KeySeal>, SealError> {
        let mut state = lock(&self.shared.state);
        match &*state {
            State::Open(key) => return Ok(Arc::clone(key)),
            State::Opening { .. } => {}
            State::Unasked | State::Failed(_) => {
                if self.start() {
                    *state = State::Opening { waited: false };
                } else {
                    *state = State::Failed(SealError::Unavailable);
                    drop(state);
                    self.shared.tell();
                    return Err(SealError::Unavailable);
                }
            }
        }
        let (mut state, _) = self
            .shared
            .ended
            .wait_timeout_while(state, self.patience, |state| {
                matches!(state, State::Opening { .. })
            })
            .unwrap_or_else(PoisonError::into_inner);
        match &mut *state {
            State::Open(key) => Ok(Arc::clone(key)),
            State::Failed(err) => Err(err.clone()),
            State::Opening { waited } => {
                let first = !*waited;
                *waited = true;
                drop(state);
                if first {
                    self.shared.tell();
                }
                Err(SealError::Waiting(self.waiting.clone()))
            }
            State::Unasked => Err(SealError::Waiting(self.waiting.clone())),
        }
    }

    /// Starts a read on a thread of its own, which nothing joins. Answers
    /// whether it started.
    fn start(&self) -> bool {
        let shared = Arc::clone(&self.shared);
        let open = Arc::clone(&self.open);
        std::thread::Builder::new()
            .name("floti secret store key".into())
            .spawn(move || {
                let read = open();
                *lock(&shared.state) = match read {
                    Ok(key) => State::Open(Arc::new(key)),
                    Err(err) => State::Failed(err),
                };
                shared.ended.notify_all();
                shared.tell();
            })
            .is_ok()
    }
}

impl SecretSeal for KeyOpener {
    fn standing(&self) -> SealStanding {
        match &*lock(&self.shared.state) {
            State::Unasked | State::Opening { waited: false } => SealStanding::Unasked,
            State::Opening { waited: true } => SealStanding::Waiting(self.waiting.clone()),
            State::Open(_) => SealStanding::Ready,
            State::Failed(SealError::Unavailable) => SealStanding::Unavailable,
            State::Failed(
                SealError::Refused(why) | SealError::Failed(why) | SealError::Waiting(why),
            ) => SealStanding::Refused(why.clone()),
        }
    }

    fn when_standing_moves(&self, moved: StandingMoved) {
        *lock(&self.shared.moved) = Some(moved);
    }

    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, SealError> {
        self.key()?.seal(plain)
    }

    fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>, SealError> {
        self.key()?.unseal(sealed)
    }
}

impl std::fmt::Debug for KeyOpener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyOpener")
            .field("standing", &self.standing())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc;

    use super::*;

    /// As long as a test waits on an event before it fails.
    const PATIENCE: Duration = Duration::from_secs(30);
    const WAITING: &str = "Floti is waiting for keychain permission.";

    /// What a test's store does when it is read.
    enum Answer {
        Key,
        Refuse,
        /// Wait until the test sends on the gate, then give the key.
        Gate,
    }

    /// An opener over a fake store that answers each read with the next of
    /// `answers`, counting reads and saying when each starts.
    struct Fake {
        opener: KeyOpener,
        reads: Arc<AtomicUsize>,
        started: mpsc::Receiver<()>,
        gate: mpsc::SyncSender<()>,
        moved: mpsc::Receiver<()>,
    }

    fn fake(answers: Vec<Answer>, patience: Duration) -> Fake {
        let key = KeySeal::random_key().unwrap();
        let reads = Arc::new(AtomicUsize::new(0));
        let (started_tx, started) = mpsc::channel();
        let (gate, gate_rx) = mpsc::sync_channel(0);
        let gate_rx = Mutex::new(gate_rx);
        let answers = Mutex::new(answers.into_iter());
        let counting = Arc::clone(&reads);
        let opener = KeyOpener::new(
            move || {
                counting.fetch_add(1, Ordering::SeqCst);
                let _ = started_tx.send(());
                match lock(&answers).next().expect("a read the test planned") {
                    Answer::Key => Ok(KeySeal::new(&key)),
                    Answer::Refuse => Err(SealError::Refused("the prompt was denied".into())),
                    Answer::Gate => {
                        lock(&gate_rx).recv().expect("the test opens the gate");
                        Ok(KeySeal::new(&key))
                    }
                }
            },
            WAITING,
            patience,
        );
        let (moved_tx, moved) = mpsc::channel();
        opener.when_standing_moves(Arc::new(move || {
            let _ = moved_tx.send(());
        }));
        Fake {
            opener,
            reads,
            started,
            gate,
            moved,
        }
    }

    impl Fake {
        /// The standing once it has moved again. A standing only moves on
        /// while a test holds the gate, so what it reads is what it moved to.
        fn next_move(&self) -> SealStanding {
            self.moved
                .recv_timeout(PATIENCE)
                .expect("the standing moved");
            self.opener.standing()
        }
    }

    #[test]
    fn making_an_opener_reads_nothing_until_a_value_is_sealed() {
        let fake = fake(vec![Answer::Key], PATIENCE);
        assert_eq!(fake.opener.standing(), SealStanding::Unasked);
        assert_eq!(fake.reads.load(Ordering::SeqCst), 0);

        let sealed = fake.opener.seal(b"value").unwrap();
        assert_eq!(fake.opener.unseal(&sealed).unwrap(), b"value");
        assert_eq!(fake.opener.standing(), SealStanding::Ready);
        assert_eq!(fake.reads.load(Ordering::SeqCst), 1, "read once, then kept");
        // A read answered within the caller's patience is never shown as
        // waiting: the watcher is told once, of its end.
        assert_eq!(fake.next_move(), SealStanding::Ready);
        assert!(fake.moved.try_recv().is_err(), "told only of the end");
    }

    #[test]
    fn a_reads_end_is_told_last_even_when_a_callers_wait_is_told_late() {
        let key = KeySeal::random_key().unwrap();
        let (gate, gate_rx) = mpsc::sync_channel::<()>(0);
        let gate_rx = Mutex::new(gate_rx);
        let opener = Arc::new(KeyOpener::new(
            move || {
                lock(&gate_rx).recv().expect("the test opens the gate");
                Ok(KeySeal::new(&key))
            },
            WAITING,
            Duration::ZERO,
        ));
        // The first telling (the caller's wait) reads the standing, then is
        // held until the read has ended, as a slow subscriber would be.
        let (told_tx, told) = mpsc::channel();
        let (holding_tx, holding) = mpsc::channel();
        let (release, release_rx) = mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);
        let first = AtomicBool::new(true);
        let watched = Arc::downgrade(&opener);
        opener.when_standing_moves(Arc::new(move || {
            let Some(opener) = watched.upgrade() else {
                return;
            };
            let standing = opener.standing();
            if first.swap(false, Ordering::SeqCst) {
                holding_tx.send(()).unwrap();
                lock(&release_rx).recv().unwrap();
            }
            told_tx.send(standing).unwrap();
        }));

        let caller = {
            let opener = Arc::clone(&opener);
            std::thread::spawn(move || opener.seal(b"value"))
        };
        holding.recv_timeout(PATIENCE).unwrap();
        gate.send(()).unwrap();
        let deadline = std::time::Instant::now() + PATIENCE;
        while opener.standing() != SealStanding::Ready {
            assert!(std::time::Instant::now() < deadline, "the read never ended");
            std::thread::yield_now();
        }
        release.send(()).unwrap();

        assert_eq!(
            caller.join().unwrap(),
            Err(SealError::Waiting(WAITING.into()))
        );
        assert_eq!(
            told.recv_timeout(PATIENCE).unwrap(),
            SealStanding::Waiting(WAITING.into())
        );
        assert_eq!(told.recv_timeout(PATIENCE).unwrap(), SealStanding::Ready);
    }

    #[test]
    fn a_read_that_never_ends_answers_waiting_within_the_bound_and_is_not_read_again() {
        // No patience at all: the caller is answered at once, whatever the
        // read does.
        let fake = fake(vec![Answer::Gate], Duration::ZERO);
        assert_eq!(
            fake.opener.seal(b"value"),
            Err(SealError::Waiting(WAITING.into()))
        );
        fake.started.recv_timeout(PATIENCE).unwrap();
        assert_eq!(
            fake.opener.standing(),
            SealStanding::Waiting(WAITING.into())
        );
        assert_eq!(
            fake.opener.unseal(b"anything"),
            Err(SealError::Waiting(WAITING.into()))
        );
        assert_eq!(fake.reads.load(Ordering::SeqCst), 1, "one read at a time");
        assert_eq!(fake.next_move(), SealStanding::Waiting(WAITING.into()));

        // The user answers: the read ends, the standing moves on its own,
        // and the next use has the key.
        fake.gate.send(()).unwrap();
        assert_eq!(fake.next_move(), SealStanding::Ready);
        let sealed = fake.opener.seal(b"value").unwrap();
        assert_eq!(fake.opener.unseal(&sealed).unwrap(), b"value");
        assert_eq!(fake.reads.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_caller_waiting_on_a_read_has_the_key_as_soon_as_it_ends() {
        let fake = fake(vec![Answer::Gate], PATIENCE);
        let started = fake.started;
        let gate = fake.gate;
        let answering = std::thread::spawn(move || {
            started.recv_timeout(PATIENCE).unwrap();
            gate.send(()).unwrap();
        });
        assert!(fake.opener.seal(b"value").is_ok());
        answering.join().unwrap();
        assert_eq!(fake.opener.standing(), SealStanding::Ready);
    }

    #[test]
    fn a_refused_read_says_why_and_the_next_use_asks_again() {
        let fake = fake(vec![Answer::Refuse, Answer::Key], PATIENCE);
        assert_eq!(
            fake.opener.seal(b"value"),
            Err(SealError::Refused("the prompt was denied".into()))
        );
        assert_eq!(
            fake.opener.standing(),
            SealStanding::Refused("the prompt was denied".into())
        );
        assert!(fake.opener.seal(b"value").is_ok(), "asked again");
        assert_eq!(fake.reads.load(Ordering::SeqCst), 2);
        assert_eq!(fake.opener.standing(), SealStanding::Ready);
    }

    #[test]
    fn a_store_that_is_not_there_is_unavailable_until_it_answers() {
        let reads = Arc::new(AtomicUsize::new(0));
        let counting = Arc::clone(&reads);
        let key = KeySeal::random_key().unwrap();
        let opener = KeyOpener::new(
            move || {
                if counting.fetch_add(1, Ordering::SeqCst) == 0 {
                    Err(SealError::Unavailable)
                } else {
                    Ok(KeySeal::new(&key))
                }
            },
            WAITING,
            PATIENCE,
        );
        assert_eq!(opener.seal(b"value"), Err(SealError::Unavailable));
        assert_eq!(opener.standing(), SealStanding::Unavailable);
        assert!(opener.seal(b"value").is_ok(), "a store that starts later");
        assert_eq!(format!("{opener:?}"), "KeyOpener { standing: Ready, .. }");
    }
}
