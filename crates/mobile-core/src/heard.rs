//! What has come from the host, and when it last did: a slow connection is one
//! that something still comes by, and a dead one is silent. It holds a count
//! and a time alone.

use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::{Instant, sleep_until};

/// What came by one connection, or by one try to make it.
#[derive(Debug)]
pub struct Heard {
    last: Mutex<(u64, Instant)>,
    /// What this is a try of, which hears whatever it does.
    whole: Option<Arc<Self>>,
}

impl Heard {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::part_of(None))
    }

    /// That of one try to make the connection of `whole`.
    pub fn of_a_try(whole: &Arc<Self>) -> Arc<Self> {
        Arc::new(Self::part_of(Some(Arc::clone(whole))))
    }

    fn part_of(whole: Option<Arc<Self>>) -> Self {
        Self {
            last: Mutex::new((0, Instant::now())),
            whole,
        }
    }

    /// `bytes` came from the other end now, or, with 0, an answer that has none
    /// of its own, such as that it takes the connection.
    pub fn note(&self, bytes: usize) {
        {
            let mut last = self.lock();
            last.0 += bytes as u64;
            last.1 = Instant::now();
        }
        if let Some(whole) = &self.whole {
            whole.note(bytes);
        }
    }

    /// How many bytes came.
    pub fn bytes(&self) -> u64 {
        self.lock().0
    }

    /// How long nothing has come.
    pub fn quiet(&self) -> Duration {
        self.lock().1.elapsed()
    }

    fn lock(&self) -> MutexGuard<'_, (u64, Instant)> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// When a message from the host came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrived {
    /// Its first bytes.
    pub first: Instant,
    /// Its last.
    pub whole: Instant,
    /// Its size as it came, compressed where it was, without what encryption
    /// adds.
    pub bytes: u32,
}

/// Tells when each message came, of a connection that brings their bytes split
/// anywhere.
#[derive(Debug)]
pub struct Arrivals {
    /// When the bytes of the message now read began to come.
    began: Instant,
    /// When something last came.
    came: Instant,
}

impl Arrivals {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            began: now,
            came: now,
        }
    }

    /// Bytes came. `between` is whether all before them was read, so that they
    /// begin a message.
    pub fn bytes(&mut self, between: bool) {
        self.came = Instant::now();
        if between {
            self.began = self.came;
        }
    }

    /// A message of this size was read whole. What is left began with the bytes
    /// that ended it.
    pub fn message(&mut self, bytes: usize) -> Arrived {
        let first = std::mem::replace(&mut self.began, self.came);
        Arrived {
            first,
            whole: self.came,
            bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
        }
    }
}

/// What `doing` comes to, unless nothing is heard for as long as `silence`
/// while it goes on, or it takes longer than `most`.
pub async fn unless_silent<T>(
    doing: impl Future<Output = T>,
    heard: &Heard,
    silence: Duration,
    most: Option<Duration>,
) -> Option<T> {
    let mut doing = pin!(doing);
    let start = Instant::now();
    loop {
        // What came before it began is not of it.
        let now = Instant::now();
        let quiet = heard.quiet().min(now - start);
        let mut left = silence.saturating_sub(quiet);
        if let Some(most) = most {
            left = left.min(most.saturating_sub(now - start));
        }
        if left.is_zero() {
            return None;
        }
        tokio::select! {
            biased;
            done = &mut doing => return Some(done),
            () = sleep_until(now + left) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::pending;

    use tokio::time::sleep;

    use super::*;

    const SILENCE: Duration = Duration::from_secs(30);
    const MOST: Duration = Duration::from_secs(90);

    /// How long something that never ends is given, by which a byte comes
    /// every 10 s for as long as `lives`.
    async fn given(lives: Duration, most: Option<Duration>) -> Duration {
        let heard = Heard::new();
        let start = Instant::now();
        let slow = async {
            while start.elapsed() < lives {
                sleep(Duration::from_secs(10)).await;
                heard.note(1);
            }
            pending::<()>().await;
        };
        assert_eq!(unless_silent(slow, &heard, SILENCE, most).await, None);
        start.elapsed()
    }

    #[tokio::test(start_paused = true)]
    async fn a_message_came_from_its_first_bytes_to_its_last() {
        let start = Instant::now();
        let after = |ms: u64| start + Duration::from_millis(ms);
        let pass = |ms: u64| tokio::time::advance(Duration::from_millis(ms));
        let mut arrivals = Arrivals::new();
        pass(100).await;
        arrivals.bytes(true);
        pass(50).await;
        // The end of one, all of another and the start of a third.
        arrivals.bytes(false);
        let came = |first, whole| Arrived {
            first: after(first),
            whole: after(whole),
            bytes: 7,
        };
        assert_eq!(arrivals.message(7), came(100, 150));
        assert_eq!(arrivals.message(7), came(150, 150));
        pass(30).await;
        arrivals.bytes(false);
        assert_eq!(arrivals.message(7), came(150, 180));
        // One that is asked for later did not begin with the last.
        pass(500).await;
        arrivals.bytes(true);
        assert_eq!(arrivals.message(7), came(680, 680));
    }

    #[tokio::test(start_paused = true)]
    async fn what_is_silent_is_given_up_in_time_and_what_is_slow_is_not() {
        assert_eq!(given(Duration::ZERO, None).await, SILENCE);
        let slow = Duration::from_secs(200);
        assert_eq!(given(slow, None).await, slow + SILENCE);
        // One that trickles is held to an end all the same.
        assert_eq!(given(slow, Some(MOST)).await, MOST);
    }

    #[tokio::test(start_paused = true)]
    async fn silence_from_before_it_began_does_not_count() {
        let heard = Heard::new();
        sleep(SILENCE * 2).await;
        let takes = async { sleep(SILENCE / 2).await };
        assert_eq!(unless_silent(takes, &heard, SILENCE, None).await, Some(()));
    }

    #[test]
    fn a_connection_hears_what_each_try_of_it_does() {
        let whole = Heard::new();
        let (first, second) = (Heard::of_a_try(&whole), Heard::of_a_try(&whole));
        first.note(3);
        second.note(4);
        assert_eq!((first.bytes(), second.bytes(), whole.bytes()), (3, 4, 7));
    }
}
