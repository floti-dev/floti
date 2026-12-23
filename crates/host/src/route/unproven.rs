//! The places of those who have connected and not proven themselves. Anybody
//! can take one, so a newcomer is never turned away for want of one: whoever
//! has been at it longest goes instead. A phone proves itself in one trip
//! there and back, and somebody who fills the places does not keep it out.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio::sync::oneshot;

use super::{UNPROVEN_MAX, lock};

#[derive(Default)]
pub struct Unproven(Mutex<Places>);

#[derive(Default)]
struct Places {
    next: u64,
    /// The oldest first. A place whose sender is dropped is given up.
    held: VecDeque<(u64, oneshot::Sender<()>)>,
}

/// One caller's place, free again once it is dropped.
pub struct Place {
    number: u64,
    among: Arc<Unproven>,
    given_up: oneshot::Receiver<()>,
}

impl Unproven {
    /// A place for a newcomer, the oldest one's when all are held.
    pub fn enter(self: &Arc<Self>) -> Place {
        let (hold, given_up) = oneshot::channel();
        let mut places = lock(&self.0);
        if places.held.len() == UNPROVEN_MAX {
            places.held.pop_front();
        }
        let number = places.next;
        places.next += 1;
        places.held.push_back((number, hold));
        Place {
            number,
            among: Arc::clone(self),
            given_up,
        }
    }
}

impl Place {
    /// Returns once a newcomer has it.
    pub async fn given_up(&mut self) {
        // Nothing is ever sent: it ends as the sender goes.
        let _ = (&mut self.given_up).await;
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        lock(&self.among.0)
            .held
            .retain(|(number, _)| *number != self.number);
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::oneshot::error::TryRecvError;

    use super::*;

    fn given_up(places: &mut [Place]) -> Vec<bool> {
        let gone = |place: &mut Place| place.given_up.try_recv() == Err(TryRecvError::Closed);
        places.iter_mut().map(gone).collect()
    }

    #[test]
    fn a_newcomer_takes_the_oldest_ones_place_once_all_are_held() {
        let unproven = Arc::new(Unproven::default());
        let mut places: Vec<_> = (0..UNPROVEN_MAX).map(|_| unproven.enter()).collect();
        assert!(!given_up(&mut places).contains(&true));

        // One that has proven itself, or left, makes room.
        drop(places.remove(3));
        places.push(unproven.enter());
        assert!(!given_up(&mut places).contains(&true));

        places.push(unproven.enter());
        places.push(unproven.enter());
        let mut expected = vec![false; UNPROVEN_MAX + 2];
        expected[..2].fill(true);
        assert_eq!(given_up(&mut places), expected);
    }
}
