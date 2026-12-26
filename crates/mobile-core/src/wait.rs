//! A wait the app is told the end of while it is behind another app, where
//! JavaScript's own timers stand still.

use std::time::Duration;

use crate::connection::RUNTIME;

/// Returns `ms` from now. Dropped, it waits no more.
#[uniffi::export]
pub async fn wait(ms: u32) {
    let over = {
        // JavaScript polls this outside the runtime, whose timers it uses.
        let _runtime = RUNTIME.enter();
        tokio::time::sleep(Duration::from_millis(ms.into()))
    };
    over.await;
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::sync::Arc;
    use std::sync::mpsc::{Sender, channel};
    use std::task::{Context, Poll, Wake, Waker};
    use std::time::Duration;

    use super::wait;

    struct Woken(std::sync::Mutex<Sender<()>>);

    impl Wake for Woken {
        fn wake(self: Arc<Self>) {
            let _ = self.0.lock().unwrap().send(());
        }
    }

    #[test]
    fn it_ends_for_one_who_polls_it_outside_the_runtime() {
        let (woken, wakes) = channel();
        let waker = Waker::from(Arc::new(Woken(woken.into())));
        let mut polled = Context::from_waker(&waker);
        let mut waiting = pin!(wait(20));
        assert_eq!(waiting.as_mut().poll(&mut polled), Poll::Pending);
        wakes.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(waiting.as_mut().poll(&mut polled), Poll::Ready(()));
    }
}
