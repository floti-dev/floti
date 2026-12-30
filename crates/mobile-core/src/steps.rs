//! How long each step of connecting took, so a slow connection says where its
//! time went. It holds times alone: no name, address or key.

use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio::time::Instant;

use crate::error::ConnectError;

/// A step of connecting, in the order they come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    /// Looking the host's name up.
    Lookup,
    /// Reaching the address over TCP, or by the route, from when connecting
    /// began.
    Tcp,
    /// SSH's version and key exchange, and the server's key checked.
    KeyExchange,
    SignIn,
    /// Running `floti connect` there, over SSH, and the handshake with the
    /// host.
    Floti,
    /// `hello`, and the host's welcome.
    Welcome,
}

/// How long each step of a connection took, in milliseconds, with all the times
/// it was gone through. A step it did not come to is `None`, so the last there
/// is, of a connection that failed, is the step it was in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Record)]
pub struct StepTimes {
    pub lookup_ms: Option<u32>,
    pub tcp_ms: Option<u32>,
    pub key_exchange_ms: Option<u32>,
    pub sign_in_ms: Option<u32>,
    pub floti_ms: Option<u32>,
    pub welcome_ms: Option<u32>,
}

/// The steps of one connection, as it comes to them.
#[derive(Debug, Default)]
pub struct Steps(Mutex<Walked>);

#[derive(Debug, Default)]
struct Walked {
    begun: Vec<(Step, Instant)>,
    ended: Option<Instant>,
    /// The route led to another SSH server than the pinned one.
    elsewhere: bool,
}

impl Steps {
    /// Those of a connection whose `step` began at `at`.
    pub fn begun(step: Step, at: Instant) -> Self {
        Self(Mutex::new(Walked {
            begun: vec![(step, at)],
            ..Walked::default()
        }))
    }

    /// The connection is the one `other` are the steps of.
    pub fn go_on_from(&self, other: Self) {
        *self.lock() = other.0.into_inner().unwrap_or_else(PoisonError::into_inner);
    }

    /// The step before is done, and `step` begins.
    pub fn begin(&self, step: Step) {
        self.lock().begun.push((step, Instant::now()));
    }

    /// The last step is done, or failed.
    pub fn end(&self) {
        self.lock().ended.get_or_insert_with(Instant::now);
    }

    pub fn times(&self) -> StepTimes {
        let walked = self.lock();
        let end = walked.ended.unwrap_or_else(Instant::now);
        let ends = walked.begun.iter().skip(1).map(|(_, at)| *at).chain([end]);
        let mut times = StepTimes::default();
        for ((step, begun), ended) in walked.begun.iter().zip(ends) {
            let took = ended.saturating_duration_since(*begun).as_millis();
            let time = match step {
                Step::Lookup => &mut times.lookup_ms,
                Step::Tcp => &mut times.tcp_ms,
                Step::KeyExchange => &mut times.key_exchange_ms,
                Step::SignIn => &mut times.sign_in_ms,
                Step::Floti => &mut times.floti_ms,
                Step::Welcome => &mut times.welcome_ms,
            };
            let took = u32::try_from(took).unwrap_or(u32::MAX);
            *time = Some(time.unwrap_or_default().saturating_add(took));
        }
        times
    }

    /// The route led to another SSH server than the pinned one. The address
    /// the user gave may still lead to the right one.
    pub fn led_elsewhere(&self) {
        self.lock().elsewhere = true;
    }

    /// Why nothing was reached: `error`, unless that is only that nothing
    /// answered and the route did lead somewhere.
    pub fn or_elsewhere(&self, error: ConnectError) -> ConnectError {
        match error {
            ConnectError::Unreachable { at, .. } if self.lock().elsewhere => {
                ConnectError::RouteElsewhere { at }
            }
            error => error,
        }
    }

    /// Why a connection whose time is up was not made: nothing answered where
    /// it is, or `reason` once something had.
    pub fn out_of_time(&self, at: String, reason: &str) -> ConnectError {
        let last = self.lock().begun.last().map(|(step, _)| *step);
        if last > Some(Step::Tcp) {
            return ConnectError::Failed {
                at,
                reason: reason.to_owned(),
            };
        }
        self.or_elsewhere(ConnectError::Unreachable {
            at,
            reason: "nothing answered in time".to_owned(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Walked> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_route_that_led_elsewhere_is_told_only_where_nothing_else_answered() {
        let at = || "studio".to_owned();
        let unreachable = || ConnectError::Unreachable {
            at: at(),
            reason: "refused".to_owned(),
        };
        let changed = || ConnectError::SshHostKeyChanged {
            at: at(),
            pinned: "a".to_owned(),
            offered: "b".to_owned(),
        };
        let steps = Steps::default();
        steps.begin(Step::Tcp);
        assert_eq!(steps.or_elsewhere(unreachable()), unreachable());

        steps.led_elsewhere();
        let elsewhere = ConnectError::RouteElsewhere { at: at() };
        assert_eq!(steps.or_elsewhere(unreachable()), elsewhere);
        assert_eq!(steps.out_of_time(at(), "slow"), elsewhere);
        assert_eq!(steps.or_elsewhere(changed()), changed());
        steps.begin(Step::KeyExchange);
        assert!(matches!(
            steps.out_of_time(at(), "slow"),
            ConnectError::Failed { .. }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn each_step_lasts_until_the_next_and_the_last_until_the_end() {
        let steps = Steps::default();
        assert_eq!(steps.times(), StepTimes::default());
        for (step, ms) in [(Step::Lookup, 20), (Step::Tcp, 800), (Step::SignIn, 300)] {
            steps.begin(step);
            tokio::time::advance(Duration::from_millis(ms)).await;
        }
        steps.end();
        tokio::time::advance(Duration::from_secs(5)).await;
        // The first end is the one that counts.
        steps.end();
        assert_eq!(
            steps.times(),
            StepTimes {
                lookup_ms: Some(20),
                tcp_ms: Some(800),
                sign_in_ms: Some(300),
                ..StepTimes::default()
            }
        );
    }
}
