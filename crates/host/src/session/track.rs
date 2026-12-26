//! Where a terminal's output stands, and the end of it kept for a client that
//! was away.
//!
//! A position ([`TerminalPosition`]) names a byte of the output by how much
//! the program had written before it, within one [`Track`]: one process's hold
//! of the terminal, named at random, so a position from before the host
//! restarted is nobody's here. A size change moves the position too, though
//! the program wrote nothing, and empties what is kept: a client that was away
//! for one has a screen laid out for another size, which no bytes put right.
//!
//! Nothing is kept until a client follows the terminal ([`Track::keep`]), so
//! the keeper and a session only desktops draw hold nothing more.

use std::collections::VecDeque;

use floti_protocol::message::TerminalPosition;

use super::SessionOutput;

/// The most of its output kept for each terminal, in bytes: what a new
/// stream's first credit lets a client take at once.
pub(super) const KEPT: usize = floti_protocol::DEFAULT_INITIAL_CREDIT as usize;

/// How far `output` moves a terminal's position.
pub(crate) fn position_step(output: &SessionOutput) -> u64 {
    match output {
        SessionOutput::Data(bytes) => bytes.len() as u64,
        SessionOutput::Resized(_) => 1,
        SessionOutput::Answers(_) | SessionOutput::Exited(_) => 0,
    }
}

#[derive(Debug)]
pub(super) struct Track {
    /// Empty when the OS gave no random bytes: then no position is known
    /// again, and every client is sent a full redraw.
    run: String,
    offset: u64,
    /// The bytes written up to `offset`, since the last size change.
    kept: Option<VecDeque<u8>>,
}

impl Track {
    pub fn new() -> Self {
        let mut name = [0u8; 8];
        let run = match getrandom::fill(&mut name) {
            Ok(()) => format!("{:016x}", u64::from_le_bytes(name)),
            Err(_) => String::new(),
        };
        Self {
            run,
            offset: 0,
            kept: None,
        }
    }

    /// Keeps the end of the output from here on.
    pub fn keep(&mut self) {
        self.kept.get_or_insert_default();
    }

    /// Drops what is kept and keeps no more: the program has ended.
    pub fn let_go(&mut self) {
        self.kept = None;
    }

    #[cfg(test)]
    pub fn keeps(&self) -> bool {
        self.kept.is_some()
    }

    /// Moves past `output`, which the attached clients are sent.
    pub fn pass(&mut self, output: &SessionOutput) {
        self.offset += position_step(output);
        let Some(kept) = &mut self.kept else {
            return;
        };
        match output {
            SessionOutput::Data(bytes) => {
                let newest = &bytes[bytes.len().saturating_sub(KEPT)..];
                let over = (kept.len() + newest.len()).saturating_sub(KEPT);
                kept.drain(..over);
                kept.extend(newest);
            }
            SessionOutput::Resized(_) => kept.clear(),
            SessionOutput::Answers(_) | SessionOutput::Exited(_) => {}
        }
    }

    /// How far the output has come.
    pub fn offset(&self) -> u64 {
        self.offset
    }

    pub fn position(&self) -> TerminalPosition {
        TerminalPosition {
            run: self.run.clone(),
            offset: self.offset,
        }
    }

    /// Everything written since `from`, or `None` when that is not known to be
    /// all a terminal that stood there has missed.
    pub fn since(&self, from: &TerminalPosition) -> Option<Vec<u8>> {
        let kept = self.kept.as_ref()?;
        if self.run.is_empty() || from.run != self.run {
            return None;
        }
        let missed = usize::try_from(self.offset.checked_sub(from.offset)?).ok()?;
        let first = kept.len().checked_sub(missed)?;
        Some(kept.range(first..).copied().collect())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::TermSize;
    use super::*;

    fn wrote(track: &mut Track, bytes: &[u8]) {
        track.pass(&SessionOutput::Data(Arc::from(bytes)));
    }

    #[test]
    fn a_terminal_that_stood_anywhere_in_what_is_kept_is_given_just_what_it_missed() {
        let mut track = Track::new();
        wrote(&mut track, b"before anyone followed");
        let early = track.position();
        track.keep();
        let from = track.position();
        assert_eq!(track.since(&from).as_deref(), Some(&b""[..]));
        wrote(&mut track, b"one ");
        let middle = track.position();
        wrote(&mut track, b"two");
        assert_eq!(track.since(&from).as_deref(), Some(&b"one two"[..]));
        assert_eq!(track.since(&middle).as_deref(), Some(&b"two"[..]));
        assert_eq!(track.since(&early), Some(b"one two".to_vec()));
    }

    #[test]
    fn a_position_it_cannot_answer_for_is_given_nothing() {
        let mut track = Track::new();
        let never_kept = track.position();
        wrote(&mut track, b"unkept");
        assert_eq!(track.since(&track.position()), None, "nobody follows");
        track.keep();
        assert_eq!(track.since(&never_kept), None, "from before it was kept");

        let from = track.position();
        wrote(&mut track, b"kept");
        let ahead = TerminalPosition {
            offset: from.offset + 5,
            ..from.clone()
        };
        assert_eq!(track.since(&ahead), None, "past the end");
        let mut another = Track::new();
        another.keep();
        assert_eq!(another.since(&track.position()), None, "another run");
        let unnamed = Track {
            run: String::new(),
            offset: 0,
            kept: Some(VecDeque::new()),
        };
        assert_eq!(unnamed.since(&unnamed.position()), None);
    }

    #[test]
    fn a_size_change_moves_the_position_and_lets_go_of_what_came_before_it() {
        let mut track = Track::new();
        track.keep();
        wrote(&mut track, b"wide");
        let before = track.position();
        track.pass(&SessionOutput::Resized(TermSize::new(40, 10)));
        // Nothing was written, and still it is not where it was.
        assert_eq!(track.since(&before), None);
        let after = track.position();
        track.pass(&SessionOutput::Answers(true));
        wrote(&mut track, b"narrow");
        assert_eq!(track.since(&after).as_deref(), Some(&b"narrow"[..]));
    }

    #[test]
    fn no_more_than_the_bound_is_kept_however_much_is_written() {
        let mut track = Track::new();
        track.keep();
        let start = track.position();
        wrote(&mut track, &vec![b'a'; KEPT]);
        assert_eq!(track.since(&start).map(|missed| missed.len()), Some(KEPT));
        wrote(&mut track, b"b");
        assert_eq!(track.since(&start), None);
        assert_eq!(track.kept.as_ref().map(VecDeque::len), Some(KEPT));
        let end = track.position();
        wrote(&mut track, &vec![b'c'; KEPT + 7]);
        assert_eq!(track.since(&end), None);
        let kept = track.kept.as_ref().unwrap();
        assert_eq!(kept.len(), KEPT);
        assert!(kept.iter().all(|byte| *byte == b'c'));
    }
}
