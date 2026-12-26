//! What waits for one of the app's listeners: put in as it arrives, taken
//! out one at a time, each once the listener is done with the one before.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

struct Mailbox<T> {
    waiting: Mutex<Waiting<T>>,
    changed: Notify,
}

struct Waiting<T> {
    items: VecDeque<T>,
    /// Nothing more will be put in.
    closed: bool,
}

impl<T> Mailbox<T> {
    fn lock(&self) -> MutexGuard<'_, Waiting<T>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The side that puts items in. Dropping it ends the mailbox once what waits
/// has been taken.
pub(crate) struct Sender<T>(Arc<Mailbox<T>>);

/// The side the listener is served from.
pub(crate) struct Receiver<T>(Arc<Mailbox<T>>);

pub(crate) fn mailbox<T>() -> (Sender<T>, Receiver<T>) {
    let mailbox = Arc::new(Mailbox {
        waiting: Mutex::new(Waiting {
            items: VecDeque::new(),
            closed: false,
        }),
        changed: Notify::new(),
    });
    (Sender(Arc::clone(&mailbox)), Receiver(mailbox))
}

impl<T> Sender<T> {
    pub fn put(&self, item: T) {
        self.0.lock().items.push_back(item);
        self.0.changed.notify_one();
    }

    /// Puts `item` in place of everything still waiting.
    pub fn replace(&self, item: T) {
        let mut waiting = self.0.lock();
        waiting.items.clear();
        waiting.items.push_back(item);
        drop(waiting);
        self.0.changed.notify_one();
    }

    /// How many items wait.
    pub fn len(&self) -> usize {
        self.0.lock().items.len()
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        self.0.lock().closed = true;
        self.0.changed.notify_one();
    }
}

impl<T> Receiver<T> {
    /// The next item, once there is one, or `None` once there will be none.
    pub async fn next(&mut self) -> Option<T> {
        loop {
            {
                let mut waiting = self.0.lock();
                if let Some(item) = waiting.items.pop_front() {
                    return Some(item);
                }
                if waiting.closed {
                    return None;
                }
            }
            // A change since the lock was let go is remembered.
            self.0.changed.notified().await;
        }
    }

    /// Whether nothing waits now.
    pub fn is_empty(&self) -> bool {
        self.0.lock().items.is_empty()
    }

    /// The next item when it is here already and `wanted`.
    pub fn next_if(&mut self, wanted: impl FnOnce(&T) -> bool) -> Option<T> {
        let mut waiting = self.0.lock();
        if waiting.items.front().is_some_and(wanted) {
            waiting.items.pop_front()
        } else {
            None
        }
    }
}
