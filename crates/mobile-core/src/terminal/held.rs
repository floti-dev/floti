//! The terminals in memory. They outlive their views and their streams, so one
//! that is come back to is there at once. Only the most recent few are kept,
//! as one with a full history takes tens of megabytes.

use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use super::frame::Look;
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

/// What the program in a terminal asked of the keys it is typed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Record)]
pub struct TerminalModes {
    /// Arrow keys in application mode.
    pub application_arrows: bool,
    /// A mark before and after what is pasted.
    pub bracketed_paste: bool,
    pub wheel: TerminalWheel,
}

/// How the program in a terminal takes a step of the wheel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Enum)]
pub enum TerminalWheel {
    /// Not at all.
    #[default]
    Ignored,
    /// As an arrow key.
    Arrows,
    /// As a mouse report of single bytes.
    Bytes,
    /// The same, whose places are UTF-8 characters.
    Utf8,
    /// As a mouse report in numbers (SGR).
    Sgr,
}

/// The modes of the screen there is, or a new terminal's without one.
#[uniffi::export]
pub fn terminal_modes(key: &TerminalKey) -> TerminalModes {
    HELD.find(key)
        .map(|terminal| terminal.modes())
        .unwrap_or_default()
}

/// Lets go of every terminal of `host`: the user removed it, or its address is
/// another computer's now.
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

    /// Ends those of `host` and forgets their screens. One with a view stays,
    /// so that the view shows what comes next for it.
    fn let_go(&self, host: &str) {
        self.lock().retain(|(key, terminal)| {
            if key.host != host {
                return true;
            }
            terminal.let_go();
            terminal.is_watched()
        });
    }

    /// Draws them all in `look`, if it is another than they have.
    pub fn wear(&self, look: Look) {
        if look.wear() {
            let terminals = self.lock();
            terminals.iter().for_each(|(_, each)| each.draw_anew());
        }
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
        for terminal in [&first, &second] {
            terminal.drawn_by(1, "text");
        }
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
        assert!(!first.is_shown() && second.is_shown());
    }

    #[test]
    fn a_removed_hosts_go_and_no_others() {
        let held = Held::default();
        let removed = held.of(key(TerminalKind::Session, 1));
        let seen = held.of(key(TerminalKind::Session, 2));
        seen.watch(1, Box::new(|| {}));
        seen.drawn_by(1, "the old computer");
        let other = TerminalKey {
            host: "laptop".to_owned(),
            ..key(TerminalKind::Session, 1)
        };
        let stays = held.of(other.clone());
        held.let_go("studio");
        assert!(held.find(&key(TerminalKind::Session, 1)).is_none());
        assert!(!Arc::ptr_eq(
            &held.of(key(TerminalKind::Session, 1)),
            &removed
        ));
        // What the old stream still had on its way is not shown, and what a
        // view is on is what the next one writes to.
        assert!(!seen.is_shown());
        seen.feed(1, b"late");
        assert!(!seen.is_shown());
        assert!(Arc::ptr_eq(&held.of(key(TerminalKind::Session, 2)), &seen));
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
