//! A terminal: the screen its views show, and the next one while the host
//! sends it.
//!
//! The host says what each stretch of a stream's bytes is ([`TerminalState`]).
//! What draws the terminal anew is read into a screen of its own and takes the
//! shown one's place once all of it came, so nobody sees one being filled. The
//! visible screen comes first and is shown without a history. That comes behind
//! it, for a second screen, which is then brought up to what came since.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::TermMode;
use floti_protocol::message::{TerminalFillKind, TerminalPosition, TerminalState};
use floti_screen_resize::Console;
use tokio::sync::watch;
use tokio::time::Instant;

use super::engine::{Engine, STEP, Size};
use super::frame;
use super::held::{TerminalModes, TerminalWheel};
use super::place::Spot;
use super::scroll::{Scroll, Shown};
use super::select::{self, Page, Place, Rows, Selection};

/// Tells a view there is something new to read. Called on any thread. It may
/// read at once, and opens and closes no view.
pub(super) type Wake = Box<dyn Fn() + Send + Sync>;

/// Sends the program bytes.
pub(super) type Outlet = Arc<dyn Fn(&[u8]) + Send + Sync>;

/// How long a screen that is half drawn is waited for.
const HALF: Duration = Duration::from_millis(30);

/// Where a program begins to draw, and where it has ended an update.
const DRAWS: &[u8] = b"\x1b[?25l";
const DRAWN: &[u8] = b"\x1b[?2026l";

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
    /// The program's screen, while the shown one is of before: someone reads
    /// back in that, and stays there until this one's history is here.
    behind: Option<Engine>,
    /// Where the view stands that is scrolled up, or was: the epoch and the
    /// line.
    stands: Option<(u64, i64)>,
    filling: Option<Filling>,
    history: Option<History>,
    /// Where the program's screen stands, once what is being sent is here.
    position: Option<TerminalPosition>,
    /// Whether what the program asks of its terminal is answered here.
    answers: bool,
    /// What the program runs in: a pty, until its computer said otherwise.
    console: Console,
    /// Whose bytes are taken. A stream closed with some on their way is not
    /// this any more.
    feeder: u64,
    outlet: Option<Outlet>,
    program: Program,
    selection: Option<Selection>,
}

/// A full-screen program, as it is scrolled.
#[derive(Default)]
struct Program {
    /// Which it is: another screen, or another size, has another epoch.
    epoch: Option<u64>,
    scroll: Scroll,
    /// Whether it shows its cursor once it has drawn, and since when it has
    /// not.
    shows_cursor: bool,
    half: Option<Instant>,
    /// The cell the wheel is over, from 1.
    over: (u32, u32),
    /// Steps the app is to send, more than 0 for what is older.
    steps: i32,
}

/// Bytes that are not the program's next output, but bring a screen to where
/// that goes on.
struct Filling {
    /// The new screen they draw, or `None` for the one there is, which missed
    /// them.
    new: Option<Engine>,
    /// Whether the new one's history comes behind them.
    history: bool,
    left: u64,
}

/// The screen that is shown once the history is in it.
struct History {
    engine: Engine,
    /// What the stream brought since that history was the program's.
    since: VecDeque<Since>,
}

enum Since {
    /// At most a step of them.
    Wrote(Vec<u8>),
    Sized(Size),
}

/// What reading some bytes came to.
#[derive(Debug, Default)]
pub(super) struct Fed {
    /// A screen that was being sent is shown now.
    pub shows: bool,
    /// What the program is to be answered.
    pub answers: Vec<u8>,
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

impl Terminal {
    pub fn new() -> Self {
        Self {
            screens: FairMutex::new(Screens::default()),
            changes: AtomicU64::new(0),
            views: Mutex::default(),
            let_go: watch::Sender::new(0),
        }
    }

    /// Takes the bytes of `feeder` from here on, a stream yet to be opened.
    /// Answers where the terminal stands, for the host to go on from, or
    /// `None` when it is to be drawn anew.
    pub fn begin(&self, feeder: u64) -> Option<TerminalPosition> {
        let mut screens = self.screens.lock();
        screens.cut_short();
        screens.feeder = feeder;
        screens.answers = false;
        screens.outlet = None;
        screens.shown.as_ref()?;
        screens.position.clone()
    }

    /// Takes what the host says of the bytes to come. Answers whether a screen
    /// is shown with it.
    pub fn told(&self, feeder: u64, state: TerminalState) -> bool {
        let mut screens = self.screens.lock();
        if screens.feeder != feeder {
            return false;
        }
        let is_change = state.fill.is_none();
        let shows = screens.told(state);
        drop(screens);
        if shows || is_change {
            self.changed();
        }
        shows
    }

    /// Has the sizes to come be as `console` has them, which `feeder`'s program
    /// runs in.
    pub fn runs_in(&self, feeder: u64, console: Console) {
        let mut screens = self.screens.lock();
        if screens.feeder == feeder {
            screens.console = console;
        }
    }

    /// Has `feeder`'s program be sent what scrolls it by `outlet`.
    pub fn write_by(&self, feeder: u64, outlet: Outlet) {
        let mut screens = self.screens.lock();
        if screens.feeder == feeder {
            screens.outlet = Some(outlet);
        }
    }

    /// Reads `bytes`.
    pub fn feed(&self, feeder: u64, bytes: &[u8]) -> Fed {
        self.feed_at(feeder, bytes, Instant::now())
    }

    fn feed_at(&self, feeder: u64, bytes: &[u8], now: Instant) -> Fed {
        let mut fed = Fed::default();
        let mut changed = false;
        let mut rest = bytes;
        while !rest.is_empty() {
            let mut screens = self.screens.lock();
            if screens.feeder != feeder {
                break;
            }
            let read = screens.read(&rest[..rest.len().min(STEP)], &mut fed, now);
            rest = &rest[read..];
            changed |= screens.filling.is_none() && screens.behind.is_none();
            screens.check_selection();
        }
        self.drive(now);
        if changed || fed.shows {
            self.changed();
        }
        fed
    }

    /// Reads a piece of the history. Answers whether the screen with it is
    /// shown, which it is after the `last`.
    pub fn read_history(&self, feeder: u64, bytes: &[u8], last: bool) -> bool {
        for step in bytes.chunks(STEP) {
            let mut screens = self.screens.lock();
            if screens.feeder != feeder {
                return false;
            }
            let Some(history) = &mut screens.history else {
                return false;
            };
            history.engine.feed(step);
            history.engine.answers();
        }
        if !last {
            return false;
        }
        loop {
            let mut screens = self.screens.lock();
            if screens.feeder != feeder {
                return false;
            }
            let console = screens.console;
            let Some(history) = &mut screens.history else {
                return false;
            };
            if history.catch_up(console) {
                continue;
            }
            if let Some(history) = screens.history.take() {
                screens.show(history.engine);
            }
            drop(screens);
            self.changed();
            return true;
        }
    }

    /// When [`settle`](Self::settle) has something to do.
    pub fn due(&self) -> Option<Instant> {
        let screens = self.screens.lock();
        let due = screens.current().and_then(Engine::update_due);
        due.map(Instant::from_std)
    }

    /// Shows an update that has waited long enough for its end. Answers what
    /// the program asked in it.
    pub fn settle(&self, feeder: u64) -> Vec<u8> {
        let mut screens = self.screens.lock();
        let mut answers = Vec::new();
        if screens.feeder != feeder {
            return answers;
        }
        let answered = screens.answers;
        let now = Instant::now();
        let late = screens.current_mut().filter(|engine| {
            let due = engine.update_due().map(Instant::from_std);
            due.is_some_and(|due| due <= now)
        });
        let Some(engine) = late else {
            return answers;
        };
        engine.end_update();
        let said = engine.answers();
        if answered {
            answers = said;
        }
        drop(screens);
        self.changed();
        answers
    }

    /// Ends `feeder`'s stream. What was still being sent is let go. Answers
    /// whether another screen is shown for it.
    pub fn finish(&self, feeder: u64, ending: Ending) -> bool {
        let mut screens = self.screens.lock();
        if screens.feeder != feeder {
            return false;
        }
        screens.feeder = 0;
        screens.outlet = None;
        screens.program.scroll.leave();
        // The program's last screen, which nothing takes the place of.
        let last = screens.behind.take().filter(|_| ending == Ending::ByHost);
        let shows = last.is_some();
        if let Some(last) = last {
            screens.show(last);
        }
        screens.cut_short();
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

    /// Whether all that `feeder`'s stream began with is here, which says what
    /// the program asked of its keys.
    pub fn is_filled(&self, feeder: u64) -> bool {
        let screens = self.screens.lock();
        screens.feeder == feeder && screens.filling.is_none() && screens.current().is_some()
    }

    /// Whether there is a screen to see.
    pub fn is_shown(&self) -> bool {
        self.screens.lock().shown.is_some()
    }

    /// What the program asked of the keys it is typed.
    pub fn modes(&self) -> TerminalModes {
        let screens = self.screens.lock();
        let Some(current) = screens.current() else {
            return TerminalModes::default();
        };
        let mode = current.term().mode();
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
            if let Some(behind) = screens.behind.take() {
                screens.shown = Some(behind);
                drop(screens);
                self.changed();
            }
        } else if shown == Some(epoch) {
            screens.stands = Some((epoch, line));
        }
    }

    /// Writes `rows` rows from line `top` as a [`frame`].
    pub fn read(&self, top: i64, rows: u32, into: &mut Vec<u8>) {
        let screens = self.screens.lock();
        let change = self.changes.load(Ordering::Acquire);
        let stood = screens.stood();
        let selection = screens.selection.as_ref();
        let selection = selection.filter(|selection| selection.page.is_none());
        let shown = screens.shown.as_ref();
        frame::write(shown, change, top, rows, stood, selection, into);
    }

    /// Selects the word at `row` and `col`, both from 0. The row is a line's
    /// number on the main screen, and one of the screen's for a full-screen
    /// program, whose text stands still from here on. Answers whether there is
    /// anything.
    pub fn select(&self, row: f64, col: u32) -> bool {
        let mut screens = self.screens.lock();
        let is_selected = screens.select(row, col, Instant::now());
        drop(screens);
        self.changed();
        is_selected
    }

    /// A finger takes the first end of what is selected, or the last one.
    pub fn grab(&self, first: bool) {
        if let Some(selection) = &mut self.screens.lock().selection {
            selection.grab(first);
        }
    }

    /// Has the end a finger moves at `row` and `col`, as [`select`](Self::select)
    /// takes them.
    pub fn drag(&self, row: f64, col: u32) {
        let mut screens = self.screens.lock();
        let Some(place) = screens.selected_at(row, col) else {
            return;
        };
        if let Some(selection) = &mut screens.selection {
            selection.drag(place);
        }
        drop(screens);
        self.changed();
    }

    /// Selects all the text there is here, once something is selected.
    pub fn select_all(&self) {
        let mut screens = self.screens.lock();
        let main = screens.shown.as_ref().map(Engine::written);
        if let Some(selection) = &mut screens.selection {
            match main {
                Some((first, last, cols)) if selection.page.is_none() => selection.set(
                    Place {
                        line: first,
                        col: 0,
                    },
                    Place {
                        line: last,
                        col: cols.saturating_sub(1),
                    },
                ),
                _ => selection.take_page(),
            }
        }
        drop(screens);
        self.changed();
    }

    /// What is selected, or `None` when that says nothing.
    pub fn selected(&self) -> Option<String> {
        let screens = self.screens.lock();
        let selection = screens.selection.as_ref()?;
        match &selection.page {
            Some(page) => selection.text(page),
            None => selection.text(screens.shown.as_ref()?),
        }
    }

    pub fn unselect(&self) {
        let was = self.screens.lock().unselect();
        if was {
            self.changed();
        }
    }

    /// Where the link leads at `row` and `col`, as [`select`](Self::select)
    /// takes them.
    pub fn link(&self, row: f64, col: u32) -> Option<String> {
        let screens = self.screens.lock();
        let shown = screens.shown.as_ref()?;
        let col = usize::try_from(col).ok()?;
        let whole = |row: f64| Place {
            line: line_of(row),
            col,
        };
        if !shown.alternate() {
            return select::link(shown, whole(row));
        }
        let scroll = &screens.program.scroll;
        if let (Some(at), Some(strip)) = (scroll.shown(), scroll.strip())
            && at.region.contains(&usize::try_from(line_of(row)).ok()?)
        {
            return select::link(strip, whole(to_f64(at.top) + at.part + row));
        }
        select::link(&frame::screen(shown), whole(row))
    }

    /// A finger is on a full-screen program, over the cell at `col` and `row`,
    /// from 1.
    pub fn hold(&self, col: u32, row: u32) {
        let program = &mut self.screens.lock().program;
        program.over = (col.max(1), row.max(1));
        program.scroll.hold(Instant::now());
    }

    /// The finger, or the fling it left, moves the program's text by `by`
    /// rows, down for more than 0, and the fling has `rest` to go after that.
    /// Answers how much of it there is no text for.
    pub fn go(&self, by: f64, rest: f64) -> f64 {
        self.go_at(by, rest, Instant::now())
    }

    fn go_at(&self, by: f64, rest: f64, now: Instant) -> f64 {
        let mut screens = self.screens.lock();
        screens.renew(now);
        let is_kept = screens.program.scroll.kept().is_some();
        if let Some(Selection {
            page: Some(page), ..
        }) = &mut screens.selection
            && !is_kept
        {
            // Nothing more comes to what is held.
            let left = by + page.shift(-by);
            drop(screens);
            self.changed();
            return left;
        }
        if !screens.scrolls() {
            return by;
        }
        let left = -screens.program.scroll.go(-by, -rest, now);
        drop(screens);
        self.drive(now);
        left
    }

    /// Nothing moves it any more.
    pub fn release(&self) {
        self.screens.lock().program.scroll.release();
    }

    /// Shows the program's own screen, wherever it stands.
    pub fn leave(&self) {
        self.screens.lock().program.scroll.leave();
    }

    /// Goes on with what moves, and writes the rows that scroll.
    pub fn scrolled(&self, into: &mut Vec<u8>) {
        self.scrolled_at(Instant::now(), into);
    }

    fn scrolled_at(&self, now: Instant, into: &mut Vec<u8>) {
        let mut screens = self.screens.lock();
        if screens
            .program
            .half
            .is_some_and(|since| now - since >= HALF)
        {
            screens.drew(true, now);
        }
        screens.renew(now);
        let moves = screens.program.scroll.ease(now);
        drop(screens);
        self.drive(now);
        let mut screens = self.screens.lock();
        screens.renew(now);
        let steps = std::mem::take(&mut screens.program.steps);
        let cols = screens
            .shown
            .as_ref()
            .map_or(0, |shown| shown.term().columns());
        screens.turn_page();
        let scrolled = screens.scrolled(moves, steps);
        frame::write_scrolled(&scrolled, cols, into);
    }

    /// Sends the program the steps that are due.
    fn drive(&self, now: Instant) {
        let mut screens = self.screens.lock();
        let Some(outlet) = screens.outlet.clone() else {
            return;
        };
        let Some(steps) = screens.program.scroll.send(now) else {
            return;
        };
        let mode = screens.shown.as_ref().map(|shown| *shown.term().mode());
        if mode.map(wheel) != Some(TerminalWheel::Sgr) {
            // The host takes these for keys, and the app knows whose size it is then.
            screens.program.steps -= i32::try_from(steps).unwrap_or(0);
            return;
        }
        let (col, row) = screens.program.over;
        drop(screens);
        let button = if steps < 0 { 64 } else { 65 };
        let report = format!("\x1b[<{button};{col};{row}M");
        outlet(
            report
                .repeat(usize::try_from(steps.abs()).unwrap_or(0))
                .as_bytes(),
        );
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

    /// What nobody coloured looks different now: the rows known by then are
    /// of before.
    pub fn draw_anew(&self) {
        {
            let mut screens = self.screens.lock();
            screens.program.epoch = None;
            screens.renew(Instant::now());
        }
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

/// The number of the line that `row` is in.
#[expect(
    clippy::cast_possible_truncation,
    reason = "it ends at the last there is"
)]
fn line_of(row: f64) -> i64 {
    row.floor() as i64
}

#[expect(clippy::cast_precision_loss, reason = "no row is that far")]
fn to_f64(row: i64) -> f64 {
    row as f64
}

/// How many of `bytes` come before the program begins to draw another screen,
/// so that none is missed where several come at once.
fn first_drawn(bytes: &[u8]) -> usize {
    let next = |of: &[u8], from: usize| {
        let at = bytes.get(from..)?.windows(of.len()).position(|at| at == of);
        at.map(|at| from + at)
    };
    let draws = next(DRAWS, 1).unwrap_or(bytes.len());
    let drawn = next(DRAWN, 0).map_or(bytes.len(), |at| at + DRAWN.len());
    draws.min(drawn)
}

impl History {
    /// Applies a step of what came since, and answers whether there was one.
    fn catch_up(&mut self, console: Console) -> bool {
        match self.since.pop_front() {
            None => return false,
            Some(Since::Sized(size)) => self.engine.resize(size, console),
            Some(Since::Wrote(bytes)) => self.engine.feed(&bytes),
        }
        // They were answered as they came.
        self.engine.answers();
        true
    }
}

impl Screens {
    /// The program's screen.
    fn current(&self) -> Option<&Engine> {
        self.behind.as_ref().or(self.shown.as_ref())
    }

    fn current_mut(&mut self) -> Option<&mut Engine> {
        self.behind.as_mut().or(self.shown.as_mut())
    }

    /// Lets go of what is still being sent. Without it nobody knows where the
    /// terminal stands.
    fn cut_short(&mut self) {
        let filling = self.filling.take().is_some();
        let history = self.history.take().is_some();
        if filling || history {
            self.position = None;
        }
        self.behind = None;
    }

    /// Whether the screen that is shown is a full-screen program's that takes
    /// the wheel.
    fn scrolls(&self) -> bool {
        self.behind.is_none()
            && self
                .shown
                .as_ref()
                .is_some_and(|shown| wheel(*shown.term().mode()) != TerminalWheel::Ignored)
    }

    /// Selects the word there. A full-screen program's text is held for it, all
    /// that is known of it where it scrolls, and its screen elsewhere.
    fn select(&mut self, row: f64, col: u32, now: Instant) -> bool {
        self.unselect();
        self.renew(now);
        let (Some(shown), Ok(col)) = (&self.shown, usize::try_from(col)) else {
            return false;
        };
        let epoch = shown.epoch();
        let place = |row: f64| Place {
            line: line_of(row),
            col,
        };
        if !shown.alternate() {
            self.selection = Selection::of_word(epoch, shown, place(row));
            return self.selection.is_some();
        }
        let screen = frame::screen(shown);
        let scrolls = self.scrolls();
        let scroll = &mut self.program.scroll;
        let kept = if scrolls { scroll.keep(now) } else { None };
        let (page, row) = match (kept, scroll.strip()) {
            (Some(text), Some(strip))
                if usize::try_from(line_of(row)).is_ok_and(|row| strip.region().contains(&row)) =>
            {
                (Page::of_strip(strip, &screen, text), text + row)
            }
            (Some(_), None) => (Page::of_screen(screen), row),
            _ => {
                scroll.keep_no_more();
                (Page::of_screen(screen), row)
            }
        };
        let selection = Selection::of_word(epoch, &page, place(row));
        if selection.is_none() {
            scroll.keep_no_more();
        }
        self.selection = selection.map(|selection| selection.with_page(page));
        self.selection.is_some()
    }

    /// The cell at `row` and `col` of the text that is selected from.
    fn selected_at(&self, row: f64, col: u32) -> Option<Place> {
        let shown = self.shown.as_ref()?;
        let col = usize::try_from(col)
            .ok()?
            .min(shown.term().columns().saturating_sub(1));
        let Some(page) = &self.selection.as_ref()?.page else {
            let (first, last, _) = shown.written();
            let line = line_of(row).clamp(first, last);
            return Some(Place { line, col });
        };
        let (from, to) = (
            to_f64(page.region.start.try_into().unwrap_or(0)),
            to_f64(page.region.end.try_into().unwrap_or(0)),
        );
        // One past the text is at its edge.
        let row = row.clamp(from, to - 0.01);
        Some(Place {
            line: line_of(page.top + row),
            col,
        })
    }

    /// Answers whether anything was selected.
    fn unselect(&mut self) -> bool {
        self.program.scroll.keep_no_more();
        self.selection.take().is_some()
    }

    /// Lets go of a selection whose lines are no more: another screen is there,
    /// or another size.
    fn check_selection(&mut self) {
        let is_there = |selection: &Selection| {
            self.shown.as_ref().is_some_and(|shown| {
                shown.epoch() == selection.epoch && shown.alternate() == selection.page.is_some()
            })
        };
        if self.selection.as_ref().is_some_and(|it| !is_there(it)) {
            self.unselect();
        }
    }

    /// Has what is held stand where the finger has the text, with the rows
    /// that came to it.
    fn turn_page(&mut self) {
        self.check_selection();
        let scroll = &self.program.scroll;
        let Some(selection) = &mut self.selection else {
            return;
        };
        if let (Some(page), Some(top)) = (&mut selection.page, scroll.kept()) {
            page.top = top;
            let lines = scroll.strip().and_then(|strip| page.grow(strip));
            if let Some(lines) = lines {
                selection.bring_into(&lines);
            }
        }
    }

    /// What is seen in place of the program's own rows.
    fn scrolled(&self, moves: bool, steps: i32) -> frame::Scrolled<'_> {
        let selection = self.selection.as_ref();
        let scroll = &self.program.scroll;
        let held = selection.and_then(|selection| selection.page.as_ref());
        let shown = match held {
            Some(page) => Some(Shown::at(page.top, page.region.clone(), |number| {
                page.row(number).is_some()
            })),
            None => scroll.shown(),
        };
        let rows: Option<&dyn Rows> = match held {
            Some(page) => Some(page),
            None => scroll.strip().map(|strip| strip as &dyn Rows),
        };
        let over = |row: usize| {
            let strip = scroll.strip().filter(|_| held.is_none());
            strip.and_then(|strip| strip.over(row)).unwrap_or(0..0)
        };
        let (at, over) = shown.as_ref().zip(rows).map_or_else(
            || (Vec::new(), [0..0, 0..0]),
            |(shown, rows)| {
                let first = shown.top + i64::try_from(shown.region.start).unwrap_or(0);
                let there = (first..)
                    .take(shown.region.len() + 1)
                    .map(|number| rows.row(number));
                let over = [over(shown.region.start), over(shown.region.end - 1)];
                (there.collect(), over)
            },
        );
        frame::Scrolled {
            shown,
            rows: at,
            over,
            moves,
            steps,
            selection: held.and(selection),
        }
    }

    /// Another size or another screen may be here before the program drew it.
    /// None of the rows known by then are of that.
    fn renew(&mut self, now: Instant) {
        let epoch = self.shown.as_ref().map(Engine::epoch);
        if self.scrolls() && self.program.epoch != epoch {
            self.drew(true, now);
        }
    }

    /// The program drew something, all of it if `whole`.
    fn drew(&mut self, whole: bool, now: Instant) {
        let scrolls = self.scrolls();
        let Some(shown) = self.shown.as_ref().filter(|_| scrolls) else {
            if self.program.epoch.take().is_some() {
                self.program.scroll.begin_anew(false, now);
            }
            return;
        };
        let mode = shown.term().mode();
        let by_arrows = wheel(*mode) == TerminalWheel::Arrows;
        let program = &mut self.program;
        if mode.contains(TermMode::SHOW_CURSOR) {
            program.shows_cursor = true;
        } else if program.shows_cursor && !whole {
            program.half.get_or_insert(now);
            return;
        }
        program.half = None;
        // It may ask for the mouse some time after it took the screen.
        if program.epoch != Some(shown.epoch()) || program.scroll.is_by_arrows() != by_arrows {
            program.epoch = Some(shown.epoch());
            program.scroll.begin_anew(by_arrows, now);
        }
        if !by_arrows {
            program.scroll.drew(frame::screen(shown), now);
        }
    }

    fn told(&mut self, state: TerminalState) -> bool {
        let size = Size::new(state.cols, state.rows);
        self.position = Some(state.position);
        self.answers = state.answers;
        let Some(fill) = state.fill else {
            if let Some(history) = &mut self.history {
                history.since.push_back(Since::Sized(size));
            }
            match &mut self.behind {
                Some(behind) => behind.resize(size, self.console),
                None => self.resize_shown(size),
            }
            return false;
        };
        self.history = None;
        let new = (fill.kind != TerminalFillKind::Missed).then(|| Engine::new(size));
        if new.is_some() {
            self.behind = None;
        }
        self.filling = Some(Filling {
            new,
            history: fill.kind == TerminalFillKind::Screen,
            left: fill.bytes,
        });
        fill.bytes == 0 && self.filled()
    }

    /// Reads from `bytes` what is of one kind, and answers how many that is.
    fn read(&mut self, bytes: &[u8], fed: &mut Fed, now: Instant) -> usize {
        let Some(mut filling) = self.filling.take() else {
            self.write(bytes, fed, now);
            return bytes.len();
        };
        let read = usize::try_from(filling.left).map_or(bytes.len(), |left| left.min(bytes.len()));
        let engine = filling.new.as_mut().or(self.current_mut());
        if let Some(engine) = engine {
            engine.feed(&bytes[..read]);
            if read as u64 == filling.left && engine.update_due().is_some() {
                // What an update holds back is not to be read among what comes live.
                engine.end_update();
            }
            // It was answered when the program wrote it.
            engine.answers();
        }
        filling.left -= read as u64;
        let whole = filling.left == 0;
        self.filling = Some(filling);
        if whole {
            fed.shows |= self.filled();
            self.drew(true, now);
        }
        read
    }

    /// Applies what the program wrote just now.
    fn write(&mut self, bytes: &[u8], fed: &mut Fed, now: Instant) {
        let answers = self.answers;
        let mut rest = bytes;
        while !rest.is_empty() {
            let Some(engine) = self.current_mut() else {
                return;
            };
            let one = first_drawn(rest);
            engine.feed(&rest[..one]);
            let said = engine.answers();
            if answers {
                fed.answers.extend(said);
            }
            rest = &rest[one..];
            self.drew(!rest.is_empty(), now);
        }
        if let Some(position) = &mut self.position {
            position.offset += bytes.len() as u64;
        }
        if let Some(History { since, .. }) = &mut self.history {
            match since.back_mut() {
                Some(Since::Wrote(before)) if before.len() + bytes.len() <= STEP => {
                    before.extend(bytes);
                }
                _ => since.push_back(Since::Wrote(bytes.to_vec())),
            }
        }
    }

    /// All of a fill came. Answers whether it is shown.
    fn filled(&mut self) -> bool {
        let Some(Filling { new, history, .. }) = self.filling.take() else {
            return false;
        };
        let Some(engine) = new else {
            return true;
        };
        if history {
            self.history = Some(History {
                engine: Engine::new(engine.size()),
                since: VecDeque::new(),
            });
            // The line someone reads is not on it.
            let reads_back = self.shown.as_ref().is_some_and(|shown| !shown.alternate());
            if reads_back && self.stood().is_some() {
                self.behind = Some(engine);
                return false;
            }
        }
        self.show(engine);
        true
    }

    fn show(&mut self, engine: Engine) {
        let spot = self.spot();
        let selected = self.selected_spots();
        self.behind = None;
        self.shown = Some(engine);
        self.stand_at(spot);
        self.select_at(selected);
    }

    /// What there is to find the selected lines of the main screen by.
    fn selected_spots(&self) -> Option<[(Spot, usize); 2]> {
        let shown = self.shown.as_ref().filter(|shown| !shown.alternate())?;
        let selection = self.selection.as_ref()?;
        let (from, to) = selection.ends();
        let spot = |place: Place| Some((Spot::of(shown, place.line)?, place.col));
        (selection.epoch == shown.epoch()).then_some([spot(from)?, spot(to)?])
    }

    /// Has the same text selected on a screen that was sent anew.
    fn select_at(&mut self, spots: Option<[(Spot, usize); 2]>) {
        if let (Some(spots), Some(shown), Some(selection)) =
            (spots, &self.shown, &mut self.selection)
            && !shown.alternate()
        {
            let [from, to] = spots.map(|(spot, col)| Place {
                line: spot.find(shown),
                col: col.min(shown.term().columns() - 1),
            });
            selection.epoch = shown.epoch();
            selection.set(from.min(to), from.max(to));
        }
        self.check_selection();
    }

    fn resize_shown(&mut self, size: Size) {
        let spot = self.spot();
        if let Some(shown) = &mut self.shown {
            shown.resize(size, self.console);
        }
        self.stand_at(spot);
        self.check_selection();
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
}

#[cfg(test)]
mod replay;

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use floti_protocol::message::TerminalFill;

    use super::super::frame::tests::Frame;
    use super::*;

    const STREAM: u64 = 1;

    /// What the host says before bytes: a fill of them, or with none a change.
    fn state(cols: u16, offset: u64, fill: Option<(TerminalFillKind, usize)>) -> TerminalState {
        TerminalState {
            stream: 0,
            position: TerminalPosition {
                run: "one".to_owned(),
                offset,
            },
            cols,
            rows: 4,
            answers: true,
            fill: fill.map(|(kind, bytes)| TerminalFill {
                kind,
                bytes: bytes as u64,
            }),
        }
    }

    impl Terminal {
        /// Has `feeder`'s stream draw all of it, 20 wide and 4 high.
        pub fn drawn_by(&self, feeder: u64, text: &str) {
            self.begin(feeder);
            self.told(feeder, whole(text));
            self.feed(feeder, text.as_bytes());
        }

        /// What its program runs in, as far as is known.
        pub fn console(&self) -> Console {
            self.screens.lock().console
        }

        /// Has a view stand at `line`.
        pub fn stand_at_line(&self, line: i64) {
            let epoch = self.screens.lock().shown.as_ref().unwrap().epoch();
            self.stand(epoch, line);
        }
    }

    fn whole(text: &str) -> TerminalState {
        state(20, 100, Some((TerminalFillKind::Whole, text.len())))
    }

    fn drawn(text: &str) -> Terminal {
        let terminal = Terminal::new();
        terminal.drawn_by(STREAM, text);
        terminal
    }

    fn lines(range: std::ops::Range<usize>) -> String {
        range.map(|n| format!("line {n}\r\n")).collect()
    }

    fn top_line(terminal: &Terminal) -> Option<String> {
        let mut bytes = Vec::new();
        terminal.read(0, 1, &mut bytes);
        let frame = Frame::of(&bytes);
        frame.is_shown().then(|| frame.text(0))
    }

    /// The line the view stands at.
    fn stood(terminal: &Terminal) -> Option<String> {
        let mut bytes = Vec::new();
        terminal.read(0, 0, &mut bytes);
        let line = Frame::of(&bytes).stood()?;
        terminal.read(line, 1, &mut bytes);
        Some(Frame::of(&bytes).text(0))
    }

    /// Every line there is, down to the cursor's.
    fn all(terminal: &Terminal) -> Vec<String> {
        let screens = terminal.screens.lock();
        let engine = screens.shown.as_ref().unwrap();
        let lines = engine.above() + 4;
        drop(screens);
        let mut bytes = Vec::new();
        terminal.read(0, u32::try_from(lines).unwrap(), &mut bytes);
        let frame = Frame::of(&bytes);
        let count = usize::try_from(lines).unwrap();
        (0..count).map(|row| frame.text(row)).collect()
    }

    #[test]
    fn the_old_screen_stays_until_all_of_the_next_came_and_output_follows_it() {
        let terminal = drawn("old");
        let bytes = b"newer";
        for cut in 1..=3 {
            terminal.begin(2);
            assert!(!terminal.told(2, whole("new")));
            // What the closed stream still had on its way changes nothing.
            assert!(!terminal.feed(STREAM, b"late").shows);
            let first = terminal.feed(2, &bytes[..cut]).shows;
            assert_eq!(first, cut == 3);
            if !first {
                assert_eq!(top_line(&terminal).as_deref(), Some("old"));
            }
            assert_eq!(terminal.feed(2, &bytes[cut..]).shows, !first);
            assert_eq!(top_line(&terminal).as_deref(), Some("newer"));
            terminal.drawn_by(3, "old");
        }
    }

    #[test]
    fn a_program_that_resets_its_terminal_has_an_empty_one() {
        let terminal = drawn("old");
        terminal.feed(STREAM, b"\x1bcprompt");
        assert_eq!(top_line(&terminal).as_deref(), Some("prompt"));
    }

    #[test]
    fn the_history_comes_behind_the_screen_and_what_came_since_is_on_top() {
        let terminal = Terminal::new();
        terminal.begin(STREAM);
        let screen = "line 7\r\nline 8\r\nline 9\r\n";
        let fill = Some((TerminalFillKind::Screen, screen.len()));
        terminal.told(STREAM, state(20, 50, fill));
        assert!(terminal.feed(STREAM, screen.as_bytes()).shows);
        assert_eq!(top_line(&terminal).as_deref(), Some("line 7"));

        let history = lines(0..10);
        let (one, two) = history.as_bytes().split_at(33);
        terminal.feed(STREAM, b"wide");
        assert!(!terminal.read_history(STREAM, one, false));
        terminal.told(STREAM, state(30, 55, None));
        terminal.feed(STREAM, b"r and more\r\n");
        assert!(terminal.read_history(STREAM, two, true));
        let mut expected: Vec<_> = (0..10).map(|n| format!("line {n}")).collect();
        expected.extend(["wider and more".to_owned(), String::new()]);
        assert_eq!(all(&terminal), expected);
        assert_eq!(terminal.begin(2).unwrap().offset, 55 + 12);
    }

    #[test]
    fn someone_who_reads_back_stays_there_until_the_history_is_here() {
        let begun = || {
            let terminal = drawn(&lines(0..40));
            terminal.stand_at_line(12);
            terminal.begin(2);
            let fill = Some((TerminalFillKind::Screen, 6));
            terminal.told(2, state(20, 50, fill));
            assert!(!terminal.feed(2, b"screen\x1b[?1h").shows);
            assert_eq!(stood(&terminal).as_deref(), Some("line 12"));
            assert!(terminal.modes().application_arrows, "keys go to the new");
            terminal
        };
        let terminal = begun();
        assert!(terminal.read_history(2, lines(5..90).as_bytes(), true));
        assert_eq!(stood(&terminal).as_deref(), Some("line 12"));

        let terminal = begun();
        terminal.stand(0, 0);
        assert_eq!(top_line(&terminal).as_deref(), Some("screen"));

        let terminal = begun();
        assert!(
            terminal.finish(2, Ending::ByHost),
            "it is the last there is"
        );
        assert_eq!(top_line(&terminal).as_deref(), Some("screen"));
    }

    #[test]
    fn it_goes_on_from_where_it_stands_with_what_it_missed() {
        let terminal = drawn("one ");
        terminal.feed(STREAM, b"two\x1b[1");
        terminal.finish(STREAM, Ending::BrokeOff);
        assert_eq!(terminal.begin(2).unwrap().offset, 100 + 6);
        let fill = Some((TerminalFillKind::Missed, 6));
        terminal.told(2, state(20, 112, fill));
        // The sequence that was cut goes on.
        assert!(terminal.feed(2, b"Gthree!").shows);
        assert_eq!(top_line(&terminal).as_deref(), Some("three!o"));
        assert_eq!(terminal.begin(3).unwrap().offset, 113);
        let fill = Some((TerminalFillKind::Missed, 0));
        assert!(terminal.told(3, state(20, 113, fill)), "it missed nothing");
    }

    #[test]
    fn one_that_is_not_whole_is_drawn_anew() {
        let terminal = Terminal::new();
        assert_eq!(terminal.begin(STREAM), None);
        terminal.told(STREAM, whole("text"));
        terminal.feed(STREAM, b"te");
        assert_eq!(terminal.begin(2), None);
        assert!(!terminal.is_shown());
        terminal.told(2, state(20, 1, Some((TerminalFillKind::Screen, 1))));
        terminal.feed(2, b"s");
        terminal.finish(2, Ending::BrokeOff);
        assert_eq!(terminal.begin(3), None, "its history never came");
        assert!(terminal.is_shown());
    }

    #[test]
    fn only_what_comes_live_is_answered_and_only_by_the_one_that_is_to() {
        let ask = "\x1b[6n";
        let terminal = Terminal::new();
        terminal.begin(STREAM);
        terminal.told(STREAM, whole(ask));
        assert_eq!(terminal.feed(STREAM, ask.as_bytes()).answers, b"");
        let asks = b"\x1b[6n\x1b]11;?\x07";
        let answers = b"\x1b[1;1R\x1b]11;rgb:";
        assert!(terminal.feed(STREAM, asks).answers.starts_with(answers));
        // One in an update that goes on after what was missed.
        terminal.begin(STREAM);
        let missed = b"\x1b[?2026h\x1b[6n";
        let fill = Some((TerminalFillKind::Missed, missed.len()));
        terminal.told(STREAM, state(20, 200, fill));
        assert_eq!(terminal.feed(STREAM, missed).answers, b"");
        assert_eq!(terminal.feed(STREAM, b"\x1b[?2026l").answers, b"");
        assert_eq!(terminal.feed(STREAM, ask.as_bytes()).answers, b"\x1b[1;1R");
        let silent = TerminalState {
            answers: false,
            ..state(20, 9, None)
        };
        terminal.told(STREAM, silent);
        assert_eq!(terminal.feed(STREAM, asks).answers, b"");
    }

    #[test]
    fn an_update_a_closed_stream_left_unfinished_is_shown() {
        let terminal = drawn("old");
        terminal.feed(STREAM, b"\x1b[?2026h\x1b[1;1Hnew");
        assert_eq!(top_line(&terminal).as_deref(), Some("old"));
        assert!(terminal.due().is_some());
        assert!(!terminal.finish(STREAM, Ending::BrokeOff));
        assert_eq!(top_line(&terminal).as_deref(), Some("new"));
    }

    #[test]
    fn a_view_is_woken_once_for_each_time_it_reads() {
        let terminal = Terminal::new();
        let woken = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&woken);
        let armed = terminal.watch(
            7,
            Box::new(move || {
                count.fetch_add(1, Ordering::Relaxed);
            }),
        );
        terminal.begin(STREAM);
        terminal.told(STREAM, whole("text"));
        terminal.feed(STREAM, b"te");
        assert_eq!(woken.load(Ordering::Relaxed), 0);
        terminal.feed(STREAM, b"xt");
        terminal.feed(STREAM, b"more");
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        armed.store(true, Ordering::Release);
        terminal.feed(STREAM, b"more");
        assert_eq!(woken.load(Ordering::Relaxed), 2);
        terminal.unwatch(7);
        assert!(!terminal.is_watched());
    }

    #[test]
    fn keys_follow_the_program() {
        assert_eq!(Terminal::new().modes(), TerminalModes::default());
        let terminal = drawn("");
        terminal.feed(STREAM, b"\x1b[?1h\x1b[?2004h");
        let all = TerminalModes {
            application_arrows: true,
            bracketed_paste: true,
            wheel: TerminalWheel::Ignored,
        };
        assert_eq!(terminal.modes(), all);
    }

    #[test]
    fn the_wheel_goes_to_a_full_screen_program_as_it_asked() {
        let terminal = drawn("");
        for (asks, wheel) in [
            ("\x1b[?1000h\x1b[?1006h", TerminalWheel::Ignored),
            ("\x1b[?1049h", TerminalWheel::Sgr),
            ("\x1b[?1006l", TerminalWheel::Bytes),
            ("\x1b[?1005h", TerminalWheel::Utf8),
            ("\x1b[?1000l", TerminalWheel::Arrows),
            ("\x1b[?1007l", TerminalWheel::Ignored),
        ] {
            terminal.feed(STREAM, asks.as_bytes());
            assert_eq!(terminal.modes().wheel, wheel, "{asks:?}");
        }
    }

    #[test]
    fn a_new_look_wakes_the_view_and_keeps_no_row_of_the_old_one() {
        let terminal = drawn("\x1b[?1049h\x1b[?1000h\x1b[?1006hone\r\ntwo\r\nthree\r\nfour");
        terminal.write_by(STREAM, Arc::new(|_| {}));
        let woken = Arc::new(AtomicBool::new(false));
        let wakes = Arc::clone(&woken);
        let armed = terminal.watch(1, Box::new(move || wakes.store(true, Ordering::Release)));
        let known = |terminal: &Terminal| terminal.screens.lock().program.scroll.strip().is_some();
        terminal.hold(1, 1);
        terminal.go(2.0, 0.0);
        terminal.feed(STREAM, b"\x1b[Hsix");
        assert!(known(&terminal));
        armed.store(true, Ordering::Release);
        woken.store(false, Ordering::Release);
        terminal.draw_anew();
        assert!(!known(&terminal));
        assert!(woken.load(Ordering::Acquire));
    }

    #[test]
    fn a_view_stands_at_its_text_over_a_new_size_and_the_next_stream() {
        let terminal = drawn(&lines(0..40));
        assert_eq!(stood(&terminal), None);
        let epoch = terminal.screens.lock().shown.as_ref().unwrap().epoch();
        terminal.stand(epoch, 12);
        terminal.told(STREAM, state(5, 101, None));
        assert_eq!(stood(&terminal).as_deref(), Some("line"));
        // What is said of numbers that are no more changes nothing.
        terminal.stand(epoch, 30);
        terminal.drawn_by(2, &lines(0..90));
        assert_eq!(stood(&terminal).as_deref(), Some("line 12"));
        terminal.stand(0, 0);
        assert_eq!(stood(&terminal), None);
    }

    #[test]
    fn a_taller_pseudoconsole_keeps_the_history_the_view_and_what_comes_behind_it() {
        // Its screen, as it draws it again at the new size.
        let again = "\x1b[Hline 37\r\nline 38\r\nline 39\r\n";
        let taller = TerminalState {
            rows: 9,
            ..state(20, 101, None)
        };
        let expected: Vec<_> = (0..40).map(|n| format!("line {n}")).collect();
        let written = |terminal: &Terminal| -> Vec<String> {
            let all = all(terminal).into_iter();
            all.filter(|line| !line.is_empty()).collect()
        };

        let terminal = drawn(&lines(0..40));
        terminal.runs_in(STREAM + 1, Console::Pty);
        terminal.runs_in(STREAM, Console::Pseudoconsole);
        terminal.stand_at_line(35);
        terminal.told(STREAM, taller.clone());
        assert_eq!(stood(&terminal).as_deref(), Some("line 35"));
        terminal.feed(STREAM, again.as_bytes());
        assert_eq!(written(&terminal), expected);
        assert_eq!(stood(&terminal).as_deref(), Some("line 35"));

        // The size changes while the history is on its way.
        let screen = &again[3..];
        terminal.stand(0, 0);
        terminal.begin(2);
        terminal.told(
            2,
            state(20, 100, Some((TerminalFillKind::Screen, screen.len()))),
        );
        terminal.feed(2, screen.as_bytes());
        terminal.told(2, taller);
        terminal.feed(2, again.as_bytes());
        assert!(terminal.read_history(2, lines(0..40).as_bytes(), true));
        assert_eq!(written(&terminal), expected);
    }

    #[test]
    fn a_selection_stays_on_its_text_while_more_comes_and_when_it_is_sent_anew() {
        let terminal = drawn(&lines(0..40));
        assert!(terminal.select(12.0, 6));
        assert_eq!(terminal.selected().as_deref(), Some("12"));
        terminal.drag(14.5, 3);
        let text = "12\nline 13\nline";
        terminal.feed(STREAM, lines(40..60).as_bytes());
        assert_eq!(terminal.selected().as_deref(), Some(text));
        terminal.drawn_by(2, &lines(5..90));
        assert_eq!(terminal.selected().as_deref(), Some(text));
        // A full-screen program takes the screen.
        terminal.feed(2, b"\x1b[?1049h");
        assert_eq!(terminal.selected(), None);
    }

    #[test]
    fn all_of_it_is_selected_and_drawn_so_and_nothing_once_it_is_let_go() {
        let terminal = drawn(&lines(0..40));
        terminal.select_all();
        assert_eq!(terminal.selected(), None);
        terminal.select(39.0, 0);
        terminal.select_all();
        assert_eq!(
            terminal.selected().as_deref(),
            Some(lines(0..40).replace('\r', "").trim_end())
        );
        let mut bytes = Vec::new();
        terminal.read(38, 1, &mut bytes);
        assert_eq!(Frame::of(&bytes).selected(), Some(((0, 0), (39, 19))));
        let marked = Frame::of(&bytes).ground(0, 3);
        terminal.unselect();
        terminal.read(38, 1, &mut bytes);
        assert_eq!(Frame::of(&bytes).selected(), None);
        assert_ne!(Frame::of(&bytes).ground(0, 3), marked);
    }

    #[test]
    fn a_program_that_takes_no_mouse_is_selected_from_as_it_was() {
        let terminal = drawn("\x1b[?1049hfirst\r\nsecond");
        assert!(terminal.select(1.0, 0));
        terminal.feed(STREAM, b"\x1b[2J\x1b[Hother");
        assert_eq!(terminal.selected().as_deref(), Some("second"));
        let mut bytes = Vec::new();
        terminal.scrolled(&mut bytes);
        assert_eq!(Frame::of(&bytes).text(0), "first");
        terminal.unselect();
        terminal.scrolled(&mut bytes);
        assert_eq!(Frame::of(&bytes).region(), None);
    }
}
