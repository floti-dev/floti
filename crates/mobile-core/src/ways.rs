//! The two ways to a computer: the address the user gave, and the one its host
//! is reached by from anywhere. Whichever comes first to the SSH server with
//! the pinned key is taken, and nothing is authenticated on the other.
//!
//! The user's address goes first, and is all there is for a computer whose
//! host has no other. A route that could be used at once is still the longer
//! way round. It is also what decides where neither gets there: a route that
//! leads to no use leaves it to go on alone.
//!
//! A host reached by its own door has the route alone.

use std::future::Future;
use std::pin::pin;
use std::time::Duration;

use tokio::time::{sleep, timeout};

use crate::error::ConnectError;

/// How long the user's address has to itself.
const HEAD_START: Duration = Duration::from_secs(1);
/// How long one try of the route may take: a host that is away says nothing.
const TRY: Duration = Duration::from_secs(12);
/// How long after a try that failed the next begins.
const PAUSE: Duration = Duration::from_secs(1);

/// Why a try of the route came to nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotThrough {
    /// Another try may do.
    Again,
    /// It is no longer the host's, or leads to another SSH server than the
    /// pinned one.
    Never,
}

/// What the first way to get there comes to: `plain`, or one of the tries that
/// `route` makes. An error is what `plain` came to.
pub async fn first<T, R>(
    plain: impl Future<Output = Result<T, ConnectError>>,
    route: impl Fn() -> R,
) -> Result<T, ConnectError>
where
    R: Future<Output = Result<T, NotThrough>>,
{
    let mut plain = pin!(plain);
    // What `plain` came to, once it did.
    let mut failed = match timeout(HEAD_START, &mut plain).await {
        Ok(Ok(reached)) => return Ok(reached),
        Ok(Err(error)) => Some(error),
        Err(_) => None,
    };
    loop {
        let mut trying = pin!(timeout(TRY, route()));
        let tried = loop {
            tokio::select! {
                biased;
                ended = &mut plain, if failed.is_none() => match ended {
                    Ok(reached) => return Ok(reached),
                    Err(error) => failed = Some(error),
                },
                tried = &mut trying => break tried.unwrap_or(Err(NotThrough::Again)),
            }
        };
        match (tried, failed.take()) {
            (Ok(reached), _) => return Ok(reached),
            (Err(_), Some(error)) => return Err(error),
            (Err(NotThrough::Never), None) => return plain.await,
            (Err(NotThrough::Again), None) => {}
        }
        tokio::select! {
            biased;
            ended = &mut plain => match ended {
                Ok(reached) => return Ok(reached),
                Err(error) => failed = Some(error),
            },
            () = sleep(PAUSE) => {}
        }
    }
}

/// Tries `route`, the only way there is, until it leads there. `None` when it
/// never will.
pub async fn until_there<T, R>(route: impl Fn() -> R) -> Option<T>
where
    R: Future<Output = Result<T, NotThrough>>,
{
    loop {
        match timeout(TRY, route()).await {
            Ok(Ok(reached)) => return Some(reached),
            Ok(Err(NotThrough::Never)) => return None,
            Ok(Err(NotThrough::Again)) | Err(_) => sleep(PAUSE).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::future::pending;

    use tokio::time::Instant;

    use super::*;

    fn no(reason: &str) -> ConnectError {
        ConnectError::Unreachable {
            at: "studio".to_owned(),
            reason: reason.to_owned(),
        }
    }

    async fn after<T>(ms: u64, what: T) -> T {
        sleep(Duration::from_millis(ms)).await;
        what
    }

    #[tokio::test(start_paused = true)]
    async fn a_plain_address_that_answers_within_a_second_is_all_that_is_tried() {
        for answer in [0, 999] {
            let reached = first(after(answer, Ok("plain")), || async {
                panic!("the route is tried")
            });
            assert_eq!(reached.await, Ok("plain"));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_route_is_tried_beside_a_plain_address_that_is_slow_and_the_first_there_is_taken() {
        let start = Instant::now();
        let reached = first(pending(), || after(400, Ok("route"))).await;
        assert_eq!(reached, Ok("route"));
        assert_eq!(start.elapsed(), Duration::from_millis(1_400));

        let reached = first(after(1_300, Ok("plain")), || after(400, Ok("route"))).await;
        assert_eq!(reached, Ok("plain"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_plain_address_that_fails_leaves_the_route_at_once() {
        let start = Instant::now();
        let reached = first(after(10, Err(no("refused"))), || after(400, Ok("route"))).await;
        assert_eq!(reached, Ok("route"));
        assert_eq!(start.elapsed(), Duration::from_millis(410));
    }

    #[tokio::test(start_paused = true)]
    async fn with_both_failed_it_is_the_plain_addresss_word_that_counts() {
        for end in [NotThrough::Again, NotThrough::Never] {
            for plain in [10, 1_100] {
                let route = || after(400, Err::<(), _>(end));
                let reached = first(after(plain, Err(no("refused"))), route).await;
                assert_eq!(reached, Err(no("refused")));
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_route_that_fails_or_hangs_is_tried_again_and_one_that_is_over_is_not() {
        let tries = Cell::new(0);
        let reached = first(pending(), || {
            let this = tries.replace(tries.get() + 1);
            async move {
                match this {
                    0 => Err(NotThrough::Again),
                    1 => pending().await,
                    _ => Ok("route"),
                }
            }
        });
        assert_eq!(reached.await, Ok("route"));

        // As the only way there is, too.
        tries.set(0);
        let alone = until_there(|| {
            let this = tries.replace(tries.get() + 1);
            async move {
                match this {
                    0 => Err(NotThrough::Again),
                    1 => pending().await,
                    _ => Ok("route"),
                }
            }
        });
        assert_eq!(alone.await, Some("route"));
        let never = until_there(|| async { Err::<(), _>(NotThrough::Never) });
        assert_eq!(never.await, None);

        tries.set(0);
        let over = || {
            tries.set(tries.get() + 1);
            async { Err(NotThrough::Never) }
        };
        assert_eq!(first(after(20_000, Ok("plain")), over).await, Ok("plain"));
        assert_eq!(tries.get(), 1);
    }
}
