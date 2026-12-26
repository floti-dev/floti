//! A terminal: the screen its views show, and the next one while the host
//! sends it.
//!
//! Every stream begins with the host's redraw of the whole screen and its
//! history, and the host sends another on the same stream after it fell behind.
//! Each is read into a screen of its own and takes the shown one's place once
//! it is whole, so nobody sees one being filled. It is whole where it saves the
//! cursor, which the host does once the text is drawn. What never says so, such
//! as a program that reset its own terminal, is shown once it goes quiet.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::TermMode;
use tokio::sync::watch;
use tokio::time::Instant;

use super::engine::{Engine, STEP, Size};
use super::frame;
use super::held::{TerminalModes, TerminalWheel};
use super::place::Spot;

/// How long a stream's first screen may pause while it comes: longer than the
/// way to a far host and back, which the host's credit waits for.
const QUIET: Duration = Duration::from_secs(1);

/// The same, and the longest wait in all, for a screen that begins in the
/// middle of a stream: it is most likely a program's own reset.
const QUIET_AGAIN: Duration = Duration::from_millis(300);
const LONGEST_AGAIN: Duration = Duration::from_secs(3);

const ESC: u8 = 0x1b;

/// Tells a view there is something new to read. Called on any thread. It may
/// read at once, and opens and closes no view.
pub(super) type Wake = Box<dyn Fn() + Send + Sync>;

pub(super) struct Terminal {
    /// Fair, so that a view waits for one step of a flood and not for its end.
    screens: FairMutex<Screens>,
    /// Counts what changed the shown screen.
    changes: AtomicU64,
    views: Mutex<Vec<Watching>>,
    /// Counts the times it was let go.
    let_go: watch::Sender<u64>,
}

#[derive(Default)]
struct Screens {
    shown: Option<Engine>,
    /// Where the view stands that is scrolled up, or was: the epoch and the
    /// line.
    stands: Option<(u64, i64)>,
    coming: Option<Coming>,
    /// Whose bytes are taken. A stream closed with some on their way is not
    /// this any more.
    feeder: u64,
    /// The last byte began an escape sequence.
    escape: bool,
}

/// A screen the host is sending.
struct Coming {
    engine: Engine,
    /// It began in the middle of a stream.
    again: bool,
    began: Instant,
    /// When something last came for it, or `None` before anything has.
    last: Option<Instant>,
    whole: bool,
}

impl Coming {
    fn new(size: Size, again: bool) -> Self {
        Self {
            engine: Engine::new(size),
            again,
            began: Instant::now(),
            last: None,
            whole: false,
        }
    }

    /// When it is shown, whole or not.
    fn due(&self) -> Option<Instant> {
        let last = self.last?;
        Some(if self.again {
            (last + QUIET_AGAIN).min(self.began + LONGEST_AGAIN)
        } else {
            last + QUIET
        })
    }
}

struct Watching {
    id: u64,
    /// Whether it has read since it was last woken. The view sets it by itself,
    /// as it may be read while it is woken.
    armed: Arc<AtomicBool>,
    wake: Wake,
}

/// How a stream ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    /// The host ended it, after all there was to send.
    ByHost,
    /// It broke off, or was closed from here.
    BrokeOff,
}

/// What a sequence of the host's redraws does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Reset,
    CursorSaved,
}

impl Terminal {
    pub fn new() -> Self {
        Self {
            screens: FairMutex::new(Screens::default()),
            changes: AtomicU64::new(0),
            views: Mutex::default(),
            let_go: watch::Sender::new(0),
        }
    }

    /// Takes the bytes of `feeder` from here on, a stream that begins with a
    /// screen of `size`.
    pub fn begin(&self, feeder: u64, size: Size) {
        let mut screens = self.screens.lock();
        screens.feeder = feeder;
        screens.escape = false;
        screens.coming = Some(Coming::new(size, false));
    }

    /// Lays what there is out at `size`, unless another stream has begun.
    pub fn resize(&self, feeder: u64, size: Size) {
        let mut screens = self.screens.lock();
        if screens.feeder != feeder {
            return;
        }
        if let Some(coming) = &mut screens.coming {
            coming.engine.resize(size);
        }
        screens.resize_shown(size);
        drop(screens);
        self.changed();
    }

    /// Reads `bytes`. `more` is whether others wait behind them. Answers
    /// whether the screen that was coming is shown now.
    pub fn feed(&self, feeder: u64, bytes: &[u8], more: bool) -> bool {
        let mut rest = bytes;
        while !rest.is_empty() {
            let mut screens = self.screens.lock();
            if screens.feeder != feeder {
                return false;
            }
            let read = screens.read(&rest[..rest.len().min(STEP)]);
            rest = &rest[read..];
        }
        let mut screens = self.screens.lock();
        let shows = screens.feeder == feeder
            && !more
            && screens.coming.as_ref().is_some_and(|coming| coming.whole);
        if shows {
            screens.show();
        }
        let changed = screens.coming.is_none();
        drop(screens);
        if changed {
            self.changed();
        }
        shows
    }

    /// When [`settle`](Self::settle) has something to do.
    pub fn due(&self) -> Option<Instant> {
        let screens = self.screens.lock();
        let coming = screens.coming.as_ref().and_then(Coming::due);
        let target = match &screens.coming {
            Some(coming) => Some(&coming.engine),
            None => screens.shown.as_ref(),
        };
        let update = target.and_then(Engine::update_due).map(Instant::from_std);
        [coming, update].into_iter().flatten().min()
    }

    /// Shows what has waited long enough. Answers as [`feed`](Self::feed) does.
    pub fn settle(&self, feeder: u64) -> bool {
        let mut screens = self.screens.lock();
        if screens.feeder != feeder {
            return false;
        }
        let now = Instant::now();
        let engine = screens.target();
        if let Some(engine) = engine
            && engine
                .update_due()
                .is_some_and(|due| Instant::from_std(due) <= now)
        {
            engine.end_update();
        }
        let shows = screens
            .coming
            .as_ref()
            .and_then(Coming::due)
            .is_some_and(|due| due <= now);
        if shows {
            screens.show();
        }
        let changed = screens.coming.is_none();
        drop(screens);
        if changed {
            self.changed();
        }
        shows
    }

    /// Ends `feeder`'s stream. A screen that was coming is let go, unless all
    /// of it came or there is none to keep. Answers as [`feed`](Self::feed)
    /// does.
    pub fn finish(&self, feeder: u64, ending: Ending) -> bool {
        let mut screens = self.screens.lock();
        if screens.feeder != feeder {
            return false;
        }
        screens.feeder = 0;
        let begun = screens
            .coming
            .as_ref()
            .is_some_and(|coming| coming.last.is_some());
        let shows = begun && (ending == Ending::ByHost || screens.shown.is_none());
        if shows {
            screens.show();
        }
        screens.coming = None;
        // Nobody waits for the rest of an update any more, and what came of it
        // is the last there is.
        let unfinished = screens
            .shown
            .as_mut()
            .filter(|shown| shown.update_due().is_some());
        let updated = unfinished.map(Engine::end_update).is_some();
        drop(screens);
        if shows || updated {
            self.changed();
        }
        shows
    }

    /// Whether there is a screen to see.
    pub fn is_shown(&self) -> bool {
        self.screens.lock().shown.is_some()
    }

    /// What the program asked of the keys it is typed.
    pub fn modes(&self) -> TerminalModes {
        let screens = self.screens.lock();
        let Some(shown) = &screens.shown else {
            return TerminalModes::default();
        };
        let mode = shown.term().mode();
        TerminalModes {
            application_arrows: mode.contains(TermMode::APP_CURSOR),
            bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
            wheel: wheel(*mode),
        }
    }

    /// Says that a view is scrolled up with `line` at its top, as `epoch`
    /// numbers them, or that it goes with the end, with an `epoch` of 0. One
    /// of lines that were numbered anew meanwhile says nothing.
    pub fn stand(&self, epoch: u64, line: i64) {
        let mut screens = self.screens.lock();
        let shown = screens.shown.as_ref().map(Engine::epoch);
        if epoch == 0 {
            screens.stands = None;
        } else if shown == Some(epoch) {
            screens.stands = Some((epoch, line));
        }
    }

    /// Writes `rows` rows from line `top` as a [`frame`].
    pub fn read(&self, top: i64, rows: u32, into: &mut Vec<u8>) {
        let screens = self.screens.lock();
        let change = self.changes.load(Ordering::Acquire);
        let stood = screens.stood();
        frame::write(screens.shown.as_ref(), change, top, rows, stood, into);
    }

    /// Wakes `view` for what is new, once for each time it sets what this
    /// answers, which it does before it reads.
    pub fn watch(&self, view: u64, wake: Wake) -> Arc<AtomicBool> {
        let armed = Arc::new(AtomicBool::new(true));
        self.views().push(Watching {
            id: view,
            armed: Arc::clone(&armed),
            wake,
        });
        armed
    }

    pub fn unwatch(&self, view: u64) {
        self.views().retain(|watching| watching.id != view);
    }

    pub fn is_watched(&self) -> bool {
        !self.views().is_empty()
    }

    /// Ends its stream and forgets its screens, for the memory they take or as
    /// they are of a computer the app left.
    pub fn let_go(&self) {
        *self.screens.lock() = Screens::default();
        self.let_go.send_modify(|times| *times += 1);
        self.changed();
    }

    /// Changes once it is let go.
    pub fn gone(&self) -> watch::Receiver<u64> {
        self.let_go.subscribe()
    }

    fn changed(&self) {
        self.changes.fetch_add(1, Ordering::Release);
        for watching in &*self.views() {
            if watching.armed.swap(false, Ordering::AcqRel) {
                (watching.wake)();
            }
        }
    }

    fn views(&self) -> MutexGuard<'_, Vec<Watching>> {
        self.views.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The main screen's history is scrolled here, whatever its program takes.
fn wheel(mode: TermMode) -> TerminalWheel {
    if !mode.contains(TermMode::ALT_SCREEN) {
        TerminalWheel::Ignored
    } else if mode.intersects(TermMode::MOUSE_MODE) {
        if mode.contains(TermMode::SGR_MOUSE) {
            TerminalWheel::Sgr
        } else if mode.contains(TermMode::UTF8_MOUSE) {
            TerminalWheel::Utf8
        } else {
            TerminalWheel::Bytes
        }
    } else if mode.contains(TermMode::ALTERNATE_SCROLL) {
        TerminalWheel::Arrows
    } else {
        TerminalWheel::Ignored
    }
}

impl Screens {
    fn target(&mut self) -> Option<&mut Engine> {
        match &mut self.coming {
            Some(coming) => Some(&mut coming.engine),
            None => self.shown.as_mut(),
        }
    }

    fn show(&mut self) {
        if let Some(coming) = self.coming.take() {
            let spot = self.spot();
            self.shown = Some(coming.engine);
            self.stand_at(spot);
        }
    }

    fn resize_shown(&mut self, size: Size) {
        let spot = self.spot();
        if let Some(shown) = &mut self.shown {
            shown.resize(size);
        }
        self.stand_at(spot);
    }

    /// The line the view stands at, as the shown screen numbers it. A
    /// full-screen program's own screen has none of the history's.
    fn stood(&self) -> Option<i64> {
        let shown = self.shown.as_ref()?;
        let (epoch, line) = self.stands?;
        (epoch == shown.epoch()).then_some(line)
    }

    /// What there is to find that line by.
    fn spot(&self) -> Option<Spot> {
        let shown = self.shown.as_ref().filter(|shown| !shown.alternate())?;
        Spot::of(shown, self.stood()?)
    }

    fn stand_at(&mut self, spot: Option<Spot>) {
        if let (Some(spot), Some(shown)) = (spot, &self.shown)
            && !shown.alternate()
        {
            self.stands = Some((shown.epoch(), spot.find(shown)));
        }
    }

    /// Reads up to the next mark, and answers how many bytes that took.
    fn read(&mut self, bytes: &[u8]) -> usize {
        let (read, mark) = next_mark(self.escape, bytes);
        if mark == Some(Mark::Reset) {
            // The screen it resets stays until the new one is whole.
            let size = self.target().map(|engine| engine.size());
            let again = self.coming.as_ref().is_none_or(|coming| coming.again);
            self.coming = size.map(|size| Coming::new(size, again));
        } else if let Some(engine) = self.target() {
            engine.feed(&bytes[..read]);
        }
        if let Some(coming) = &mut self.coming {
            coming.last = Some(Instant::now());
            coming.whole |= mark == Some(Mark::CursorSaved);
        }
        self.escape = mark.is_none() && bytes[read - 1] == ESC;
        read
    }
}

/// The first mark in `bytes`, and where it ends. With none it is all of them.
/// `escape` is whether the byte before them was an escape. Nothing a program
/// writes has one inside another sequence: an escape ends whatever it is in.
fn next_mark(escape: bool, bytes: &[u8]) -> (usize, Option<Mark>) {
    let mut escape = escape;
    for (at, &byte) in bytes.iter().enumerate() {
        if escape && matches!(byte, b'c' | b'7') {
            let mark = if byte == b'c' {
                Mark::Reset
            } else {
                Mark::CursorSaved
            };
            return (at + 1, Some(mark));
        }
        escape = byte == ESC;
    }
    (bytes.len(), None)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::super::frame::tests::Frame;
    use super::*;

    const STREAM: u64 = 1;

    /// What a host sends first: a reset, the text, then the cursor saved and
    /// put in its place.
    fn redraw(text: &str) -> Vec<u8> {
        format!("\x1bc{text}\x1b[1;1H\x1b7\x1b[2;1H").into_bytes()
    }

    fn begun() -> Terminal {
        let terminal = Terminal::new();
        terminal.begin(STREAM, Size::new(20, 4));
        terminal
    }

    fn top_line(terminal: &Terminal) -> Option<String> {
        let mut bytes = Vec::new();
        terminal.read(0, 1, &mut bytes);
        let frame = Frame::of(&bytes);
        frame.is_shown().then(|| frame.text(0))
    }

    #[test]
    fn a_screen_shows_once_all_of_it_came_however_it_was_cut() {
        let bytes = redraw("one");
        for cut in 1..bytes.len() {
            let terminal = begun();
            let first = terminal.feed(STREAM, &bytes[..cut], true);
            assert!(!first && top_line(&terminal).is_none(), "{cut}");
            assert!(terminal.feed(STREAM, &bytes[cut..], false), "{cut}");
            assert_eq!(top_line(&terminal).as_deref(), Some("one"), "{cut}");
        }
    }

    #[test]
    fn the_old_screen_stays_until_the_next_is_whole() {
        let terminal = begun();
        terminal.feed(STREAM, &redraw("old"), false);
        terminal.begin(2, Size::new(30, 4));
        // What the closed stream still had on its way changes nothing.
        assert!(!terminal.feed(STREAM, b"late", false));
        assert!(!terminal.feed(2, b"\x1bcnew", false));
        assert_eq!(top_line(&terminal).as_deref(), Some("old"));
        assert!(terminal.feed(2, b"\x1b7", false));
        assert_eq!(top_line(&terminal).as_deref(), Some("new"));
        // The host fell behind and sends the screen again.
        assert!(!terminal.feed(2, b"\x1bcagain", false));
        assert_eq!(top_line(&terminal).as_deref(), Some("new"));
        assert!(terminal.feed(2, b"\x1b7", false));
        assert_eq!(top_line(&terminal).as_deref(), Some("again"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_reset_that_is_no_redraw_shows_once_it_is_quiet_or_late() {
        let terminal = begun();
        assert!(terminal.due().is_none(), "nothing has come");
        terminal.feed(STREAM, &redraw("old"), false);
        terminal.feed(STREAM, b"\x1bcprompt", false);
        let start = Instant::now();
        tokio::time::sleep_until(terminal.due().unwrap()).await;
        assert_eq!(start.elapsed(), QUIET_AGAIN);
        assert!(terminal.settle(STREAM));
        assert_eq!(top_line(&terminal).as_deref(), Some("prompt"));

        terminal.feed(STREAM, b"\x1bc", false);
        let start = Instant::now();
        loop {
            tokio::time::advance(QUIET_AGAIN / 2).await;
            terminal.feed(STREAM, b".", false);
            if terminal.settle(STREAM) {
                break;
            }
        }
        assert_eq!(start.elapsed(), LONGEST_AGAIN);
    }

    #[test]
    fn a_stream_that_ends_early_leaves_the_screen_there_was() {
        let terminal = begun();
        assert!(!terminal.finish(STREAM, Ending::ByHost), "it said nothing");
        assert!(!terminal.is_shown());
        terminal.begin(2, Size::new(20, 4));
        terminal.feed(2, b"\x1bcpart", false);
        assert!(terminal.finish(2, Ending::BrokeOff), "there is no other");
        terminal.begin(3, Size::new(20, 4));
        terminal.feed(3, b"\x1bcless", false);
        assert!(!terminal.finish(3, Ending::BrokeOff));
        assert_eq!(top_line(&terminal).as_deref(), Some("part"));
        terminal.begin(4, Size::new(20, 4));
        terminal.feed(4, b"\x1bclast", false);
        assert!(terminal.finish(4, Ending::ByHost));
        assert_eq!(top_line(&terminal).as_deref(), Some("last"));
    }

    #[test]
    fn an_update_a_closed_stream_left_unfinished_is_shown() {
        let terminal = begun();
        terminal.feed(STREAM, &redraw("old"), false);
        terminal.feed(STREAM, b"\x1b[?2026h\x1b[1;1Hnew", false);
        assert_eq!(top_line(&terminal).as_deref(), Some("old"));
        assert!(!terminal.finish(STREAM, Ending::BrokeOff));
        assert_eq!(top_line(&terminal).as_deref(), Some("new"));
    }

    #[test]
    fn a_view_is_woken_once_for_each_time_it_reads() {
        let terminal = begun();
        let woken = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&woken);
        let armed = terminal.watch(
            7,
            Box::new(move || {
                count.fetch_add(1, Ordering::Relaxed);
            }),
        );
        terminal.feed(STREAM, b"\x1bcnot yet", false);
        assert_eq!(woken.load(Ordering::Relaxed), 0);
        terminal.feed(STREAM, b"\x1b7", false);
        terminal.feed(STREAM, b"more", false);
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        armed.store(true, Ordering::Release);
        terminal.feed(STREAM, b"more", false);
        assert_eq!(woken.load(Ordering::Relaxed), 2);
        terminal.unwatch(7);
        assert!(!terminal.is_watched());
    }

    #[test]
    fn keys_follow_the_program() {
        let terminal = begun();
        assert_eq!(terminal.modes(), TerminalModes::default());
        terminal.feed(STREAM, b"\x1bc\x1b7\x1b[?1h\x1b[?2004h", false);
        let all = TerminalModes {
            application_arrows: true,
            bracketed_paste: true,
            wheel: TerminalWheel::Ignored,
        };
        assert_eq!(terminal.modes(), all);
    }

    #[test]
    fn the_wheel_goes_to_a_full_screen_program_as_it_asked() {
        let terminal = begun();
        terminal.feed(STREAM, b"\x1bc\x1b7", false);
        for (asks, wheel) in [
            ("\x1b[?1000h\x1b[?1006h", TerminalWheel::Ignored),
            ("\x1b[?1049h", TerminalWheel::Sgr),
            ("\x1b[?1006l", TerminalWheel::Bytes),
            ("\x1b[?1005h", TerminalWheel::Utf8),
            ("\x1b[?1000l", TerminalWheel::Arrows),
            ("\x1b[?1007l", TerminalWheel::Ignored),
        ] {
            terminal.feed(STREAM, asks.as_bytes(), false);
            assert_eq!(terminal.modes().wheel, wheel, "{asks:?}");
        }
    }

    #[test]
    fn a_view_stands_at_its_text_over_a_new_size_and_the_next_stream() {
        let stood = |terminal: &Terminal| {
            let mut bytes = Vec::new();
            terminal.read(0, 0, &mut bytes);
            let line = Frame::of(&bytes).stood()?;
            terminal.read(line, 1, &mut bytes);
            Some(Frame::of(&bytes).text(0))
        };
        let lines = |to| (0..to).map(|n| format!("line {n}\r\n")).collect::<String>();
        let terminal = begun();
        terminal.feed(STREAM, &redraw(&lines(40)), false);
        assert_eq!(stood(&terminal), None);
        let epoch = terminal.screens.lock().shown.as_ref().unwrap().epoch();
        terminal.stand(epoch, 12);
        terminal.resize(STREAM, Size::new(5, 4));
        assert_eq!(stood(&terminal).as_deref(), Some("line"));
        // What is said of numbers that are no more changes nothing.
        terminal.stand(epoch, 30);
        terminal.begin(2, Size::new(20, 4));
        terminal.feed(2, &redraw(&lines(90)), false);
        assert_eq!(stood(&terminal).as_deref(), Some("line 12"));
        terminal.stand(0, 0);
        assert_eq!(stood(&terminal), None);
    }
}
