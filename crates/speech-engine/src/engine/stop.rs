//! Tells a hearing that nobody wants its text any more.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Of one hearing: the thread that reads asks, the one that hears is told.
#[derive(Clone, Default)]
pub struct Stop(Arc<Inner>);

#[derive(Default)]
struct Inner {
    asked: AtomicBool,
    /// Ends the run of the model that is going on.
    end: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl Stop {
    pub fn ask(&self) {
        self.0.asked.store(true, Ordering::SeqCst);
        if let Some(end) = &*self.0.end.lock().unwrap_or_else(PoisonError::into_inner) {
            end();
        }
    }

    pub fn is_asked(&self) -> bool {
        self.0.asked.load(Ordering::SeqCst)
    }

    /// Does `work`, which `end` ends early. `None` where it was asked before,
    /// without beginning, and where `work` gives none.
    pub fn while_at<T>(
        &self,
        end: impl Fn() + Send + 'static,
        work: impl FnOnce() -> Option<T>,
    ) -> Option<T> {
        let set = |end| *self.0.end.lock().unwrap_or_else(PoisonError::into_inner) = end;
        set(Some(Box::new(end)));
        // Asked from here on, it is ended.
        let done = if self.is_asked() { None } else { work() };
        set(None);
        done
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn a_run_is_ended_when_it_is_asked_and_does_not_begin_after() {
        let stop = Stop::default();
        let (end, ended) = channel();
        let also = end.clone();
        let asks = stop.clone();
        let done = stop.while_at(
            move || end.send(()).unwrap(),
            || {
                asks.ask();
                ended.recv().ok()
            },
        );
        assert_eq!(done, Some(()));
        assert!(stop.is_asked());
        assert_eq!(
            stop.while_at(move || also.send(()).unwrap(), || Some(())),
            None
        );
        // Nothing is left to end.
        stop.ask();
        assert!(ended.try_recv().is_err());
    }
}
