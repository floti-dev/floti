//! Which of a session's clients gives it its size.
//!
//! A session has one size and may have several clients, each drawing it in a
//! terminal of its own. In order, the size is:
//!
//! 1. the one asked for last and not given back ([`Sizes::ask`]), as a phone
//!    asks for its own width while it shows the session;
//! 2. else that of the client that typed last, of those attached;
//! 3. else that of the client whose terminal reported its size last, of those
//!    attached;
//! 4. else the one it has.
//!
//! A client that only watches has a say through (1) alone. What each client's
//! terminal reported is kept while its connection lasts, whether it decides
//! anything then or not, so that the size a session returns to is the one
//! that terminal has now.
//!
//! **An ask ends** when its client gives it back or its connection ends, and
//! when a person types through another client. What another client's terminal
//! sends by itself does not end it: changing the size makes the program draw
//! afresh and ask its terminals questions, and a desktop's answer would take
//! the size straight back. Another client's ask covers it without ending it,
//! so when that one is given back the session returns to this one.
//!
//! **A device speaks through its latest connection.** A phone that changes
//! network is back as a new client before the host learns that its old
//! connection is dead. So asking and giving back also end the say of the same
//! device's other connections, or the session would return to the size the
//! phone had there. Nothing else does: two windows of one computer, which
//! never ask, are two clients.

use std::collections::BTreeMap;

use super::{ClientId, TermSize};

#[derive(Debug, Default)]
pub(super) struct Sizes {
    terminals: BTreeMap<ClientId, Terminal>,
    /// The sizes asked for and not given back, the latest last.
    asks: Vec<(ClientId, TermSize)>,
    /// Counts what the clients did, to tell which did it last.
    moves: u64,
}

/// A client's own terminal for the session.
#[derive(Debug)]
struct Terminal {
    size: TermSize,
    /// Attached to type: not one that watches, nor one yet to attach or gone.
    attached: bool,
    /// The move at which it last reported its size, or 0 for never.
    reported: u64,
    /// The move at which its client last typed, or 0 for never while attached.
    typed: u64,
}

impl Sizes {
    /// A session started at `size` by `client`, which counts as having typed
    /// in it once it attaches, or by no client.
    pub fn started(client: Option<ClientId>, size: TermSize) -> Self {
        let mut sizes = Self::default();
        if let Some(client) = client {
            let typed = sizes.next();
            sizes.terminals.insert(
                client,
                Terminal {
                    size,
                    attached: false,
                    reported: 0,
                    typed,
                },
            );
        }
        sizes
    }

    fn next(&mut self) -> u64 {
        self.moves += 1;
        self.moves
    }

    /// `client` attached to type. Its terminal has the size it asked for or
    /// last reported, or `size` when it has said nothing.
    pub fn attach(&mut self, client: ClientId, size: TermSize) {
        let asked = self.asked_by(client);
        let terminal = self.terminals.entry(client).or_insert(Terminal {
            size,
            attached: false,
            reported: 0,
            typed: 0,
        });
        if let Some(asked) = asked {
            terminal.size = asked;
        } else if !terminal.attached && terminal.reported == 0 {
            terminal.size = size;
        }
        terminal.attached = true;
    }

    /// `client` has no terminal attached to type any more: it detached, or it
    /// only watches now. What it asked for stands.
    pub fn detach(&mut self, client: ClientId) {
        if let Some(terminal) = self.terminals.get_mut(&client) {
            terminal.attached = false;
            terminal.typed = 0;
            if terminal.reported == 0 {
                self.terminals.remove(&client);
            }
        }
    }

    /// `client`'s connection ended.
    pub fn leave(&mut self, client: ClientId) {
        self.terminals.remove(&client);
        self.asks.retain(|(by, _)| *by != client);
    }

    /// `client`'s terminal is `size` now. Whether the session takes it: when
    /// what it asked for stands, or nobody's does and it typed last or nobody
    /// attached has.
    pub fn report(&mut self, client: ClientId, size: TermSize) -> bool {
        let reported = self.next();
        self.terminals
            .entry(client)
            .and_modify(|terminal| {
                terminal.size = size;
                terminal.reported = reported;
            })
            .or_insert(Terminal {
                size,
                attached: false,
                reported,
                typed: 0,
            });
        match self.asks.last_mut() {
            Some((by, asked)) if *by == client => {
                *asked = size;
                true
            }
            Some(_) => {
                if let Some((_, asked)) = self.asks.iter_mut().find(|(by, _)| *by == client) {
                    *asked = size;
                }
                false
            }
            None => self.typist().is_none_or(|(by, _)| by == client),
        }
    }

    /// `client` sent the session keys: typed by a `person`, or by its terminal
    /// alone. Whether they count for the session's size.
    pub fn typed(&mut self, client: ClientId, person: bool) -> bool {
        if !person && !self.asks.is_empty() {
            return false;
        }
        self.asks.retain(|(by, _)| *by == client);
        let typed = self.next();
        if let Some(terminal) = self.terminals.get_mut(&client)
            && terminal.attached
        {
            terminal.typed = typed;
        }
        true
    }

    /// `client` asks for `size`, in place of any it asked for before. It is
    /// the size of its own terminal too, where it has one. `others` are its
    /// device's other connections, whose say ends.
    pub fn ask(&mut self, client: ClientId, size: TermSize, others: &[ClientId]) {
        self.give_back(client, others);
        self.asks.push((client, size));
        if let Some(terminal) = self.terminals.get_mut(&client) {
            terminal.size = size;
        }
    }

    /// `client` gives back the size it asked for. `others` are its device's
    /// other connections, whose say ends: what they asked for, and their
    /// having typed or reported a size. One still in use has a say again once
    /// it does either.
    pub fn give_back(&mut self, client: ClientId, others: &[ClientId]) {
        self.asks
            .retain(|(by, _)| *by != client && !others.contains(by));
        for other in others {
            if let Some(terminal) = self.terminals.get_mut(other) {
                terminal.typed = 0;
                terminal.reported = 0;
            }
        }
    }

    /// The size the session is to have, or `None` for the one it has.
    pub fn decided(&self) -> Option<TermSize> {
        self.asks
            .last()
            .copied()
            .or_else(|| self.typist())
            .or_else(|| self.latest(|terminal| terminal.reported))
            .map(|(_, size)| size)
    }

    fn asked_by(&self, client: ClientId) -> Option<TermSize> {
        self.asks
            .iter()
            .find(|(by, _)| *by == client)
            .map(|(_, size)| *size)
    }

    /// The last to type of the clients attached.
    fn typist(&self) -> Option<(ClientId, TermSize)> {
        self.latest(|terminal| terminal.typed)
    }

    /// The client attached whose `at` is the latest, of those that have one.
    fn latest(&self, at: impl Fn(&Terminal) -> u64) -> Option<(ClientId, TermSize)> {
        self.terminals
            .iter()
            .filter(|(_, terminal)| terminal.attached && at(terminal) != 0)
            .max_by_key(|(_, terminal)| at(terminal))
            .map(|(client, terminal)| (*client, terminal.size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: ClientId = ClientId(1);
    const OTHER: ClientId = ClientId(2);
    const PHONE: ClientId = ClientId(3);
    const TABLET: ClientId = ClientId(4);

    const START: TermSize = TermSize {
        cols: 100,
        rows: 30,
    };
    const WIDE: TermSize = TermSize {
        cols: 200,
        rows: 50,
    };
    const MEDIUM: TermSize = TermSize {
        cols: 120,
        rows: 40,
    };
    const NARROW: TermSize = TermSize { cols: 45, rows: 60 };
    const TURNED: TermSize = TermSize { cols: 90, rows: 20 };

    /// A session a desktop started, whose terminal there is [`WIDE`].
    fn on_a_desk() -> Sizes {
        let mut sizes = Sizes::started(Some(DESK), START);
        sizes.attach(DESK, START);
        assert!(sizes.report(DESK, WIDE));
        sizes
    }

    #[test]
    fn a_size_asked_for_stands_until_given_back_and_follows_its_client_as_it_turns() {
        let mut sizes = on_a_desk();
        sizes.ask(PHONE, NARROW, &[]);
        assert_eq!(sizes.decided(), Some(NARROW));
        sizes.ask(PHONE, TURNED, &[]);
        assert_eq!(sizes.decided(), Some(TURNED));
        sizes.give_back(PHONE, &[]);
        assert_eq!(sizes.decided(), Some(WIDE));
        // Given back twice, or never asked for, it changes nothing.
        sizes.give_back(PHONE, &[]);
        assert_eq!(sizes.decided(), Some(WIDE));
    }

    #[test]
    fn an_ask_holds_while_its_client_opens_its_stream_again_and_ends_with_its_connection() {
        let mut sizes = on_a_desk();
        sizes.ask(PHONE, NARROW, &[]);
        sizes.attach(PHONE, START);
        assert_eq!(sizes.decided(), Some(NARROW));
        sizes.detach(PHONE);
        assert_eq!(sizes.decided(), Some(NARROW));
        sizes.leave(PHONE);
        assert_eq!(sizes.decided(), Some(WIDE));
    }

    #[test]
    fn the_first_key_of_a_client_that_asked_puts_back_no_other_size() {
        for attached_first in [true, false] {
            let mut sizes = on_a_desk();
            if attached_first {
                sizes.attach(PHONE, WIDE);
            }
            sizes.ask(PHONE, NARROW, &[]);
            if !attached_first {
                sizes.attach(PHONE, WIDE);
            }
            assert!(sizes.typed(PHONE, true));
            assert_eq!(sizes.decided(), Some(NARROW));
            // Given back, it is still the last to type, until it detaches.
            sizes.give_back(PHONE, &[]);
            assert_eq!(sizes.decided(), Some(NARROW));
            sizes.detach(PHONE);
            assert_eq!(sizes.decided(), Some(WIDE));
        }
    }

    #[test]
    fn a_person_typing_elsewhere_ends_an_ask_and_what_a_terminal_answers_does_not() {
        let mut sizes = on_a_desk();
        sizes.ask(PHONE, NARROW, &[]);
        assert!(!sizes.typed(DESK, false));
        assert_eq!(sizes.decided(), Some(NARROW));
        assert!(sizes.typed(DESK, true));
        assert_eq!(sizes.decided(), Some(WIDE));
        sizes.detach(DESK);
        assert_eq!(sizes.decided(), None, "the ask is over");
    }

    #[test]
    fn a_terminal_resized_under_an_ask_is_returned_to_at_its_new_size() {
        let mut sizes = on_a_desk();
        sizes.ask(PHONE, NARROW, &[]);
        assert!(!sizes.report(DESK, MEDIUM));
        assert_eq!(sizes.decided(), Some(NARROW));
        sizes.give_back(PHONE, &[]);
        assert_eq!(sizes.decided(), Some(MEDIUM));
    }

    #[test]
    fn a_terminal_that_attaches_under_an_ask_is_returned_to_at_the_size_it_reports() {
        // Its report may come before its stream is attached, or after.
        for report_first in [true, false] {
            let mut sizes = Sizes::started(None, START);
            sizes.ask(PHONE, NARROW, &[]);
            if report_first {
                assert!(!sizes.report(DESK, WIDE));
            }
            // It attaches at the size the session has: the phone's.
            sizes.attach(DESK, NARROW);
            if !report_first {
                assert!(!sizes.report(DESK, WIDE));
            }
            // Attached afresh, as a stream that fell behind is.
            sizes.attach(DESK, NARROW);
            sizes.give_back(PHONE, &[]);
            assert_eq!(sizes.decided(), Some(WIDE), "{report_first}");
        }
    }

    #[test]
    fn of_two_that_ask_the_later_has_it_and_the_other_has_it_back_after() {
        let mut sizes = on_a_desk();
        sizes.ask(PHONE, NARROW, &[]);
        sizes.ask(TABLET, MEDIUM, &[]);
        assert_eq!(sizes.decided(), Some(MEDIUM));
        sizes.give_back(TABLET, &[]);
        assert_eq!(sizes.decided(), Some(NARROW));

        // Giving back an ask another covers changes nothing yet.
        sizes.ask(TABLET, MEDIUM, &[]);
        sizes.give_back(PHONE, &[]);
        assert_eq!(sizes.decided(), Some(MEDIUM));
        sizes.leave(TABLET);
        assert_eq!(sizes.decided(), Some(WIDE));

        // Typing ends every ask but the typist's own.
        sizes.attach(PHONE, WIDE);
        sizes.ask(PHONE, NARROW, &[]);
        sizes.ask(TABLET, MEDIUM, &[]);
        assert!(sizes.typed(PHONE, true));
        assert_eq!(sizes.decided(), Some(NARROW));
        sizes.give_back(PHONE, &[]);
        sizes.detach(PHONE);
        assert_eq!(sizes.decided(), Some(WIDE), "the tablet's is over");
    }

    #[test]
    fn a_device_back_on_a_new_connection_gives_back_what_its_dead_one_held() {
        const AGAIN: ClientId = ClientId(5);
        let asked = |sizes: &mut Sizes| sizes.ask(PHONE, NARROW, &[]);
        let typed = |sizes: &mut Sizes| {
            sizes.attach(PHONE, NARROW);
            sizes.report(PHONE, NARROW);
            sizes.typed(PHONE, true);
        };
        let both = |sizes: &mut Sizes| {
            typed(sizes);
            asked(sizes);
        };
        let held: [&dyn Fn(&mut Sizes); 3] = [&asked, &typed, &both];
        for hold in held {
            let mut sizes = on_a_desk();
            hold(&mut sizes);
            assert_eq!(sizes.decided(), Some(NARROW));
            sizes.ask(AGAIN, TURNED, &[PHONE]);
            assert_eq!(sizes.decided(), Some(TURNED));
            sizes.give_back(AGAIN, &[PHONE]);
            assert_eq!(sizes.decided(), Some(WIDE));

            // Without having asked on the new connection too.
            let mut sizes = on_a_desk();
            hold(&mut sizes);
            sizes.give_back(AGAIN, &[PHONE]);
            assert_eq!(sizes.decided(), Some(WIDE));
            // The old one, if it was alive after all, has its say by typing.
            sizes.attach(PHONE, NARROW);
            assert!(sizes.typed(PHONE, true));
            assert_eq!(sizes.decided(), Some(NARROW));
        }
    }

    #[test]
    fn a_desktop_that_only_reported_is_returned_to_past_a_devices_dead_connection() {
        const AGAIN: ClientId = ClientId(5);
        let mut sizes = Sizes::started(None, START);
        sizes.attach(DESK, START);
        sizes.report(DESK, WIDE);
        sizes.attach(PHONE, WIDE);
        sizes.report(PHONE, NARROW);
        sizes.ask(AGAIN, TURNED, &[PHONE]);
        sizes.give_back(AGAIN, &[PHONE]);
        assert_eq!(sizes.decided(), Some(WIDE));
    }

    #[test]
    fn a_typist_that_detaches_leaves_the_size_to_the_one_that_typed_before_it() {
        let mut sizes = on_a_desk();
        sizes.attach(OTHER, WIDE);
        assert!(!sizes.report(OTHER, MEDIUM), "the desktop typed last");
        sizes.typed(OTHER, true);
        sizes.attach(PHONE, NARROW);
        sizes.typed(PHONE, true);
        assert_eq!(sizes.decided(), Some(NARROW));
        sizes.detach(PHONE);
        assert_eq!(sizes.decided(), Some(MEDIUM));
        sizes.detach(OTHER);
        assert_eq!(sizes.decided(), Some(WIDE));
    }

    #[test]
    fn where_nobody_attached_has_typed_the_last_terminal_to_report_has_it() {
        let mut sizes = Sizes::started(None, START);
        assert_eq!(sizes.decided(), None);
        sizes.attach(OTHER, START);
        assert_eq!(sizes.decided(), None, "attaching is no report");
        assert!(sizes.report(OTHER, MEDIUM));
        sizes.attach(DESK, MEDIUM);
        assert!(sizes.report(DESK, WIDE));
        sizes.attach(PHONE, NARROW);
        sizes.typed(PHONE, true);
        assert!(!sizes.report(OTHER, MEDIUM));
        sizes.leave(PHONE);
        assert_eq!(sizes.decided(), Some(MEDIUM));
        sizes.leave(OTHER);
        assert_eq!(sizes.decided(), Some(WIDE));
        sizes.leave(DESK);
        assert_eq!(sizes.decided(), None);
    }

    #[test]
    fn a_client_that_started_a_session_and_never_attached_does_not_hold_its_size() {
        let mut sizes = Sizes::started(Some(PHONE), NARROW);
        sizes.attach(DESK, NARROW);
        assert!(sizes.report(DESK, WIDE));
        assert_eq!(sizes.decided(), Some(WIDE));
    }
}
