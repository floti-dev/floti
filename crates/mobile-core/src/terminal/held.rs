//! The terminals in memory. They outlive their views and their streams, so one
//! that is come back to is there at once. Only the most recent few are kept,
//! as one with a full history takes tens of megabytes.

use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use super::screens::Terminal;

/// How many terminals are kept. More are only while more are on the screen.
const MOST: usize = 4;

/// Which terminal of which host.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TerminalKey {
    /// The app's own id for the host.
    pub host: String,
    pub kind: TerminalKind,
    pub id: u64,
}

/// The host numbers each kind by itself, so a session and a plain terminal may
/// have the same id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TerminalKind {
    Session,
    Plain,
}

/// Whether the terminal has a screen here to look at.
#[uniffi::export]
pub fn terminal_held(key: &TerminalKey) -> bool {
    HELD.find(key).is_some_and(|terminal| terminal.is_shown())
}

/// Whether the program in it wants its arrow keys in application mode.
#[uniffi::export]
pub fn terminal_arrows(key: &TerminalKey) -> bool {
    HELD.find(key)
        .is_some_and(|terminal| terminal.application_arrows())
}

/// Lets go of every terminal of `host`, which the user removed.
#[uniffi::export]
pub fn terminals_let_go(host: &str) {
    HELD.let_go(host);
}

/// The process's terminals.
pub(super) static HELD: LazyLock<Held> = LazyLock::new(Held::default);

#[derive(Default)]
pub(super) struct Held {
    /// The one used last is last.
    terminals: Mutex<Vec<(TerminalKey, Arc<Terminal>)>>,
}

impl Held {
    /// The terminal of `key`, which is made if there is none. The ones longest
    /// unused go, but for those a view shows.
    pub fn of(&self, key: TerminalKey) -> Arc<Terminal> {
        let mut terminals = self.lock();
        let at = terminals.iter().position(|(each, _)| *each == key);
        let used = match at {
            Some(at) => terminals.remove(at),
            None => (key, Arc::new(Terminal::new())),
        };
        let terminal = Arc::clone(&used.1);
        terminals.push(used);
        while terminals.len() > MOST {
            let others = &terminals[..terminals.len() - 1];
            let Some(at) = others.iter().position(|(_, each)| !each.is_watched()) else {
                break;
            };
            terminals.remove(at).1.let_go();
        }
        terminal
    }

    /// Ends those of `host` and forgets them. One a view shows is gone with it.
    fn let_go(&self, host: &str) {
        self.lock().retain(|(key, terminal)| {
            let stays = key.host != host;
            if !stays {
                terminal.let_go();
            }
            stays
        });
    }

    fn find(&self, key: &TerminalKey) -> Option<Arc<Terminal>> {
        let terminals = self.lock();
        let found = terminals.iter().find(|(each, _)| each == key);
        found.map(|(_, terminal)| Arc::clone(terminal))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<(TerminalKey, Arc<Terminal>)>> {
        self.terminals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(kind: TerminalKind, id: u64) -> TerminalKey {
        TerminalKey {
            host: "studio".to_owned(),
            kind,
            id,
        }
    }

    #[test]
    fn the_longest_unused_go_and_never_one_on_the_screen() {
        let held = Held::default();
        let session = |id| key(TerminalKind::Session, id);
        let first = held.of(session(1));
        first.watch(1, Box::new(|| {}));
        let second = held.of(session(2));
        for id in 3..=4 {
            held.of(session(id));
        }
        // Used again, the second is no longer the longest unused.
        assert!(Arc::ptr_eq(&held.of(session(2)), &second));
        held.of(session(5));
        assert!(held.find(&session(3)).is_none());
        assert!(held.find(&session(1)).is_some() && held.find(&session(2)).is_some());
        first.unwatch(1);
        held.of(session(6));
        assert!(held.find(&session(1)).is_none());
        assert!(*first.gone().borrow() && !*second.gone().borrow());
    }

    #[test]
    fn a_removed_hosts_go_and_no_others() {
        let held = Held::default();
        let removed = held.of(key(TerminalKind::Session, 1));
        removed.watch(1, Box::new(|| {}));
        let other = TerminalKey {
            host: "laptop".to_owned(),
            ..key(TerminalKind::Session, 1)
        };
        let stays = held.of(other.clone());
        held.let_go("studio");
        assert!(held.find(&key(TerminalKind::Session, 1)).is_none());
        assert!(*removed.gone().borrow());
        assert!(Arc::ptr_eq(&held.find(&other).unwrap(), &stays));
    }

    #[test]
    fn a_session_and_a_plain_terminal_of_one_number_are_two() {
        let held = Held::default();
        let session = held.of(key(TerminalKind::Session, 1));
        let plain = held.of(key(TerminalKind::Plain, 1));
        assert!(!Arc::ptr_eq(&session, &plain));
    }
}
