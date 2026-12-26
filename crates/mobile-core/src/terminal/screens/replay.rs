//! Scrolls Claude Code's full-screen mode by the frame, over a connection of
//! a given round trip, and looks at each frame a phone would draw.
//!
//! The program is a model of what Claude Code 2.1.358 was recorded to do in a
//! pseudoconsole at 51 by 39, with text of its own: the rows a batch of
//! reports goes, by its size and the time since the last, the two screens
//! those come in, and the header and the button it lays over its text later.

use std::cell::Cell;
use std::collections::VecDeque;
use std::fmt::Write as _;

use super::super::frame::tests::Frame;
use super::*;

const STREAM: u64 = 1;
const COLS: u16 = 51;
const ROWS: u16 = 39;
/// The rows of its text. A blank one, a rule, the input and a footer follow.
const TEXT: i64 = 34;
/// Between two frames of the phone, in ms.
const FRAME: f64 = 1_000.0 / 120.0;

struct Claude {
    lines: Vec<String>,
    /// The line at its top, and those of the screens it is yet to draw.
    at: i64,
    draws: VecDeque<(f64, i64, bool)>,
    /// Whether the header and the button are where they belong by now.
    laid: bool,
    last: f64,
    does: Does,
    /// When its last lines go, if they do.
    folds: Option<f64>,
    /// Counts the screens, which its footer says.
    screens: u64,
}

/// How a program scrolls.
#[derive(Clone, Copy)]
struct Does {
    each: i64,
    more: i64,
    /// The rows more that steps go which come too close to the last.
    faster: i64,
    /// The time between two lines that it writes, in ms, if any.
    writes: Option<f64>,
    /// The time between two screens that differ in the footer alone, in ms.
    works: Option<f64>,
}

/// Claude Code, as it was recorded.
const CLAUDE: Does = Does {
    each: 1,
    more: 2,
    faster: 5,
    writes: None,
    works: None,
};

impl Claude {
    fn new(count: i64, at: i64, does: Does) -> Self {
        let lines = (0..count).map(|n| match n % 9 {
            // Some look like others, as they do in code.
            3 => String::new(),
            5 => "  }".to_owned(),
            7 => "─".repeat(40),
            _ => format!("  {n} made up, and {} words long", n * 7 % 13),
        });
        Self {
            lines: lines.collect(),
            at,
            draws: VecDeque::new(),
            laid: true,
            last: -1_000.0,
            does,
            folds: None,
            screens: 0,
        }
    }

    fn most(&self) -> i64 {
        i64::try_from(self.lines.len()).unwrap() - TEXT
    }

    /// `steps` reports came at once, more than 0 for what is older.
    fn wheel(&mut self, steps: i64, now: f64) {
        let gap = now - self.last;
        self.last = now;
        let faster = if gap < 80.0 { self.does.faster } else { 0 };
        let rows = steps.abs() * self.does.each + self.does.more + faster;
        let from = self.draws.back().map_or(self.at, |(_, at, _)| *at);
        let to = (from - rows * steps.signum()).clamp(0, self.most());
        if to == from {
            return;
        }
        let first = from + (to - from) * 3 / 4;
        let began = self.draws.back().map_or(now, |(at, ..)| at.max(now));
        self.draws.retain(|(.., laid)| !laid);
        self.draws.push_back((began + 2.0, first, false));
        self.draws.push_back((began + 17.0, to, false));
        self.draws.push_back((began + 32.0, to, true));
    }

    /// The last `count` lines go, as when what a tool says is folded.
    fn fold(&mut self, count: usize) -> String {
        self.lines.truncate(self.lines.len() - count);
        self.at = self.at.min(self.most());
        for (_, to, _) in &mut self.draws {
            *to = (*to).min(i64::try_from(self.lines.len()).unwrap() - TEXT);
        }
        self.screen()
    }

    /// The screen it draws now, if any.
    fn draw(&mut self, now: f64) -> Option<String> {
        if self.folds.take_if(|at| *at <= now).is_some() {
            return Some(self.fold(4));
        }
        if let Some(every) = self.does.writes
            && now / every > to_f64(index(self.lines.len()) - 900)
        {
            let follows = self.at == self.most();
            self.lines.push(format!("  written at {now}"));
            self.at += i64::from(follows);
            return Some(self.screen());
        }
        let next = self.draws.front().copied();
        let Some((_, to, laid)) = next.filter(|(at, ..)| *at <= now) else {
            let every = self.does.works?;
            // It is asked twice in each ms.
            return (now % every < 0.5).then(|| self.screen());
        };
        self.draws.pop_front();
        self.at = to;
        self.laid = laid;
        Some(self.screen())
    }

    fn line(&self, number: i64) -> &str {
        let line = usize::try_from(number)
            .ok()
            .and_then(|at| self.lines.get(at));
        line.map_or("none", String::as_str)
    }

    fn screen(&mut self) -> String {
        self.screens += 1;
        let mut drawn = "\x1b[?25l".to_owned();
        for row in 0..TEXT {
            let line = self.line(self.at + row);
            // Claude Code leaves spaces in the colours of what was there before.
            let colour = 16 + (self.screens + u64::try_from(row).unwrap_or(0)) % 200;
            let _ = write!(
                drawn,
                "\x1b[{};1H{line}\x1b[38;5;{colour}m  \x1b[m\x1b[K",
                row + 1
            );
        }
        if self.laid && self.at < self.most() {
            if self.at > 0 {
                let _ = write!(
                    drawn,
                    "\x1b[1;1H\x1b[48;5;237m> asked before {:>30}\x1b[m",
                    self.at / 90
                );
            }
            let _ = write!(drawn, "\x1b[{TEXT};15H\x1b[48;5;238m Jump to bottom \x1b[m");
        }
        for (row, says) in [
            "",
            "────────────",
            "> ",
            "────────────",
            &format!("  drawn {} times", self.screens),
        ]
        .iter()
        .enumerate()
        {
            let _ = write!(drawn, "\x1b[{};1H{says}\x1b[K", TEXT + 1 + index(row));
        }
        drawn + "\x1b[37;3H\x1b[?25h"
    }
}

fn index(row: usize) -> i64 {
    i64::try_from(row).unwrap()
}

/// What was seen on the frames, in rows and ms.
#[derive(Debug, Default)]
struct Seen {
    bare: usize,
    /// Rows that say something else than the text there, but for what the
    /// program lays over its own.
    wrong: usize,
    /// Frames the text went against the finger.
    back: usize,
    /// Frames of the program's own screen where that is not what was seen last.
    own: usize,
    /// Frames that show more or less of what the program lays over its text
    /// than there is.
    over: usize,
    /// The furthest it went in a frame beyond what the finger did.
    jump: f64,
    /// The longest it stood still with the finger ahead, and all of that.
    stall: f64,
    stalls: f64,
    /// The furthest it was from the finger.
    off: f64,
    rests: f64,
    /// How far the text went from where the finger left it, when it rested.
    slid: f64,
    reports: usize,
}

impl Seen {
    fn has_faults(&self) -> bool {
        (self.bare, self.wrong, self.back, self.own, self.over) != (0, 0, 0, 0, 0)
    }
}

/// The columns of the header and of the button.
const HEADER: (u32, u32) = (0, 45);
const BUTTON: (u32, u32) = (14, 30);

/// How far a gesture has gone at a time, down for more than 0, and how far a
/// fling goes after that. `None`: nothing moves it any more.
type Hand = fn(f64) -> Option<(f64, f64)>;

fn slow(at: f64) -> Option<(f64, f64)> {
    (at < 2_500.0).then_some((at * 0.008, 0.0))
}

/// Up and down again.
fn fast(at: f64) -> Option<(f64, f64)> {
    let gone = if at < 700.0 {
        at * 0.07
    } else {
        49.0 - (at - 700.0) * 0.07
    };
    (at < 1_200.0).then_some((gone, 0.0))
}

/// 150 rows a second as it is let go.
fn fling(at: f64) -> Option<(f64, f64)> {
    let gone = |at: f64| 100.0 * (1.0 - (1.0 - at / 2_000.0).powi(3));
    (at < 2_000.0).then(|| (gone(at), 100.0 - gone(at)))
}

fn fling_down(at: f64) -> Option<(f64, f64)> {
    fling(at).map(|(gone, rest)| (-gone, -rest))
}

/// A finger catches it on its way and takes it back.
fn caught(at: f64) -> Option<(f64, f64)> {
    if at < 600.0 {
        return fling(at);
    }
    let from = fling(600.0)?.0;
    (at < 1_400.0).then_some((from - (at - 600.0) * 0.04, 0.0))
}

/// Against an end and away from it, and against it again, without letting go.
fn pull(at: f64) -> Option<(f64, f64)> {
    let by = at % 800.0;
    let gone = if by < 400.0 { by } else { 800.0 - by };
    (at < 2_000.0).then_some((-gone * 0.03, 0.0))
}

fn pull_up(at: f64) -> Option<(f64, f64)> {
    pull(at).map(|(gone, _)| (-gone, 0.0))
}

struct Replay {
    claude: Claude,
    terminal: Terminal,
    began: Instant,
    now: f64,
    trip: f64,
    sent: Arc<Mutex<Vec<Vec<u8>>>>,
    /// What is on its way to the program and from it, with when it arrives.
    to: VecDeque<(f64, i64)>,
    from: VecDeque<(f64, String)>,
    /// A screen comes in two parts, the second from this row, and nothing says
    /// that the first is one.
    torn: Option<usize>,
    noise: Cell<u32>,
}

impl Replay {
    fn new(mut claude: Claude, trip: f64) -> Self {
        let terminal = Terminal::new();
        let sent = Arc::<Mutex<Vec<Vec<u8>>>>::default();
        let began = Instant::now();
        terminal.begin(STREAM);
        let fill = format!("\x1b[?1049h\x1b[?1000h\x1b[?1006h{}", claude.screen());
        terminal.told(
            STREAM,
            TerminalState {
                stream: STREAM,
                position: TerminalPosition {
                    run: "one".to_owned(),
                    offset: 0,
                },
                cols: COLS,
                rows: ROWS,
                answers: false,
                fill: Some(floti_protocol::message::TerminalFill {
                    kind: TerminalFillKind::Whole,
                    bytes: fill.len() as u64,
                }),
            },
        );
        terminal.feed_at(STREAM, fill.as_bytes(), began);
        let into = Arc::clone(&sent);
        terminal.write_by(
            STREAM,
            Arc::new(move |bytes: &[u8]| into.lock().unwrap().push(bytes.to_vec())),
        );
        Self {
            claude,
            terminal,
            began,
            now: 0.0,
            trip,
            sent,
            to: VecDeque::new(),
            from: VecDeque::new(),
            torn: None,
            noise: Cell::new(7),
        }
    }

    /// Half a round trip, up to a fifth of it late, and nothing overtakes.
    fn arrives(&self, before: Option<f64>) -> f64 {
        let next = self
            .noise
            .get()
            .wrapping_mul(1_103_515_245)
            .wrapping_add(12_345);
        self.noise.set(next);
        let late = f64::from(next >> 16 & 0xff) / 255.0 * self.trip / 5.0;
        (self.now + self.trip / 2.0 + late).max(before.unwrap_or(0.0))
    }

    fn at(&self) -> Instant {
        self.began + Duration::from_secs_f64(self.now / 1_000.0)
    }

    /// Goes on to the next frame.
    fn wait(&mut self, seen: &mut Seen) {
        let until = self.now + FRAME;
        while self.now < until {
            self.now += 0.5;
            for report in self.sent.lock().unwrap().drain(..) {
                let report = String::from_utf8(report).unwrap();
                let older = index(report.matches("[<64;").count());
                let newer = index(report.matches("[<65;").count());
                let at = self.arrives(self.to.back().map(|(at, _)| *at));
                self.to.push_back((at, older - newer));
                seen.reports += 1;
            }
            while let Some((_, steps)) = self.to.pop_front_if(|(at, _)| *at <= self.now) {
                self.claude.wheel(steps, self.now);
            }
            if let Some(drawn) = self.claude.draw(self.now) {
                let at = self.arrives(self.from.back().map(|(at, _)| *at));
                if let Some(row) = self.torn {
                    let drawn = drawn.replace("\x1b[?25l", "");
                    let half = drawn.find(&format!("\x1b[{row};1H")).unwrap();
                    self.from.push_back((at, drawn[..half].to_owned()));
                    self.from.push_back((at + 5.0, drawn[half..].to_owned()));
                } else {
                    self.from.push_back((at, drawn));
                }
            }
            // What comes together is read together.
            let mut came = String::new();
            while let Some((_, drawn)) = self.from.pop_front_if(|(at, _)| *at <= self.now) {
                came.push_str(&drawn);
            }
            if !came.is_empty() {
                self.terminal.feed_at(STREAM, came.as_bytes(), self.at());
            }
        }
    }

    /// The text on the program's own screen, by what its rows look like.
    fn own(&self) -> Vec<u64> {
        let screens = self.terminal.screens.lock();
        let rows = frame::screen(screens.shown.as_ref().unwrap());
        let text = rows.iter().take(33).skip(1);
        text.map(|row| row.hash).collect()
    }

    /// Makes `gesture`, and answers what was seen until the text rests.
    fn go(&mut self, gesture: Hand) -> Seen {
        let (mut seen, mut stood) = (Seen::default(), 0.0);
        let began = self.now;
        let mut zero = None;
        // Whether the text was seen anywhere but where the program stood.
        let mut scrolled = false;
        let stands = self.terminal.screens.lock().program.scroll.at();
        let (mut gone, mut was) = (0.0, stands);
        let mut let_go = None;
        let mut left = 0.0;
        let before = self.own();
        self.terminal.screens.lock().program.scroll.hold(self.at());
        loop {
            self.wait(&mut seen);
            let mut finger = 0.0;
            match gesture(self.now - began) {
                Some((to, rest)) => {
                    finger = to - gone;
                    gone = to;
                    self.terminal.go_at(finger, rest, self.at());
                }
                None if let_go.is_none() => {
                    let_go = Some(self.now);
                    self.terminal.release();
                }
                None => {}
            }
            let mut bytes = Vec::new();
            self.terminal.scrolled_at(self.at(), &mut bytes);
            let owes = self.terminal.screens.lock().program.scroll.owes();
            let frame = Frame::of(&bytes);
            seen.off = seen.off.max(owes.abs());
            let Some(region) = frame.region() else {
                let rests = let_go.is_some() && !frame.moves();
                let changed = self.claude.does.writes.is_none() && self.own() != before;
                seen.own += usize::from(!rests && (scrolled || changed));
                zero = None;
                if owes.abs() > 0.5 {
                    stood += FRAME;
                    seen.stalls += FRAME;
                    seen.stall = seen.stall.max(stood);
                }
                if let_go == Some(self.now) {
                    left = self.terminal.screens.lock().program.scroll.at() + owes;
                }
                if let Some(let_go) = let_go
                    && !frame.moves()
                {
                    seen.rests = self.now - let_go;
                    seen.slid = (self.terminal.screens.lock().program.scroll.at() - left).abs();
                    return seen;
                }
                assert!(self.now - began < 20_000.0, "it never rests: {seen:?}");
                continue;
            };
            let (top, part) = frame.top();
            let over = frame.over();
            let is_whole = |over: (u32, u32), laid| over == (0, 0) || over == laid;
            seen.over += usize::from(!is_whole(over[0], HEADER) || !is_whole(over[1], BUTTON));
            // A row says which line it is, and with that which each of them is.
            let zero = *zero.get_or_insert_with(|| {
                let line = |row: usize| {
                    frame
                        .text(row)
                        .split_whitespace()
                        .next()?
                        .parse::<i64>()
                        .ok()
                };
                let row = (1..region.len()).find(|row| line(*row).is_some()).unwrap();
                line(row).unwrap() - top - index(row)
            });
            // The last is out of view where the text stands on a whole row.
            for row in 0..region.len() + usize::from(part > 0.0) {
                // The screen before the first step is held with all there is on it.
                if region.end > 34 && region.start + row >= 34 {
                    break;
                }
                if !frame.is_there(row) {
                    seen.bare += 1;
                    continue;
                }
                let laid = (row == 0 && region.start == 0) || row + 1 >= region.len();
                let says = frame.text(row);
                let line = zero + top + index(row);
                if says != self.claude.line(line).trim_end() && !(laid && over != [(0, 0); 2]) {
                    let own = says.contains("Jump to") || says.contains("asked before");
                    seen.wrong += usize::from(!own);
                }
            }
            if let_go.is_some_and(|at| at == self.now) {
                left = to_f64(top - index(region.start)) + part + owes;
            }
            let text = to_f64(top - index(region.start)) + part;
            scrolled |= (text - stands).abs() > 0.001;
            let went = was - text;
            was = text;
            if finger != 0.0 && went * finger < -0.001 {
                seen.back += 1;
            }
            seen.jump = seen.jump.max(went.abs() - finger.abs());
            if owes.abs() > 0.5 && went.abs() < 0.01 {
                stood += FRAME;
                seen.stalls += FRAME;
                seen.stall = seen.stall.max(stood);
            } else {
                stood = 0.0;
            }
            assert!(self.now - began < 20_000.0, "it never rests: {seen:?}");
        }
    }
}

#[expect(clippy::cast_precision_loss, reason = "no row is that far")]
fn to_f64(rows: i64) -> f64 {
    rows as f64
}

#[test]
fn a_drag_and_a_fling_draw_every_row_once_and_none_bare() {
    let mut odd = Vec::new();
    // The longest the text may wait for rows, in ms, the first time and after.
    // The first finds out how far the program goes for a step.
    for (trip, waits) in [
        (30.0, [[10.0, 0.0], [60.0, 0.0], [75.0, 60.0], [75.0, 0.0]]),
        (
            80.0,
            [[60.0, 0.0], [130.0, 0.0], [160.0, 120.0], [160.0, 0.0]],
        ),
        (
            150.0,
            [[140.0, 0.0], [225.0, 0.0], [235.0, 190.0], [235.0, 45.0]],
        ),
    ] {
        for ((name, gesture), waits) in [
            ("slow drag", slow as Hand),
            ("fast drag", fast),
            ("fling", fling),
            ("caught", caught),
        ]
        .into_iter()
        .zip(waits)
        {
            let mut replay = Replay::new(Claude::new(900, 700, CLAUDE), trip);
            for (turn, most) in ["first", "next"].into_iter().zip(waits) {
                let seen = replay.go(gesture);
                println!("{trip:>4} {name:<10} {turn:<6} {seen:.1?}");
                if seen.has_faults() || seen.stall > most {
                    odd.push((trip, name, turn));
                }
            }
        }
    }
    assert_eq!(odd, []);
}

#[test]
fn at_the_first_and_the_last_of_the_text_nothing_moves() {
    for (at, gestures) in [(866, [fling_down as Hand, pull]), (0, [fling, pull_up])] {
        let mut replay = Replay::new(Claude::new(900, at, CLAUDE), 80.0);
        for (turn, away) in [gestures[0], gestures[1], gestures[1]]
            .into_iter()
            .enumerate()
        {
            let seen = replay.go(away);
            println!("end {at}: {seen:.1?}");
            assert_eq!(replay.claude.at, at);
            assert!(!seen.has_faults(), "{seen:?}");
            // Pulled from there it goes with the finger, and against it nowhere.
            assert!(turn > 0 || seen.jump <= 0.0, "{seen:?}");
        }
    }
    // One that gets there stops with its last row in view.
    let mut replay = Replay::new(Claude::new(900, 820, CLAUDE), 80.0);
    let seen = replay.go(fling_down);
    println!("to the end: {seen:.1?}");
    assert!(!seen.has_faults(), "{seen:?}");
    assert_eq!(replay.claude.at, 866);
}

#[test]
fn the_rows_seen_before_the_first_step_are_kept_though_its_screen_comes_in_parts() {
    let mut odd = Vec::new();
    for row in [8, 18, 30] {
        let mut replay = Replay::new(Claude::new(900, 866, CLAUDE), 80.0);
        replay.torn = Some(row);
        let seen = replay.go(slow);
        println!("torn at {row}: {seen:.1?}");
        let screens = replay.terminal.screens.lock();
        let strip = screens.program.scroll.strip().unwrap();
        // What stood in the last row may have been a button over the text's.
        let last = replay.claude.at - strip.at() + strip.reach().1;
        if seen.has_faults() || last < 865 {
            odd.push((row, last, strip.region()));
        }
    }
    assert_eq!(odd, []);
}

#[test]
fn a_program_that_goes_another_way_or_writes_meanwhile_is_scrolled_too() {
    let by = |each, more| Does {
        each,
        more,
        faster: 0,
        writes: None,
        works: None,
    };
    let writes = Does {
        writes: Some(250.0),
        ..CLAUDE
    };
    let works = Does {
        works: Some(70.0),
        ..CLAUDE
    };
    let mut odd = Vec::new();
    for (name, does) in [
        ("1 each", by(1, 0)),
        ("3 each", by(3, 0)),
        ("5 each", by(5, 0)),
        ("writes", writes),
        ("works", works),
    ] {
        let mut replay = Replay::new(Claude::new(900, 866, does), 80.0);
        for gesture in [slow as Hand, fast, fling, fling_down] {
            let seen = replay.go(gesture);
            println!("{name:<8} {seen:.1?}");
            if seen.has_faults() || seen.slid > 2.5 {
                odd.push(name);
            }
        }
    }
    assert_eq!(odd, [""; 0]);
}

#[test]
fn a_text_that_gets_shorter_at_rest_ends_where_it_ends_now() {
    let mut replay = Replay::new(Claude::new(900, 866, CLAUDE), 80.0);
    for gesture in [slow as Hand, fling_down] {
        assert!(!replay.go(gesture).has_faults());
    }
    for end in [862, 858] {
        let screen = replay.claude.fold(4);
        replay
            .terminal
            .feed_at(STREAM, screen.as_bytes(), replay.at());
        replay.now += 500.0;
        for gesture in [fling_down as Hand, pull] {
            let seen = replay.go(gesture);
            println!("ends at {end}: {seen:.1?}");
            assert!(!seen.has_faults(), "{seen:?}");
            assert_eq!(replay.claude.at, end);
        }
    }
    // What is below a text that stands further up is still known.
    replay.go(fast);
    replay.go(fling);
    let at = replay.claude.at;
    let reach = |replay: &Replay| {
        let screens = replay.terminal.screens.lock();
        let strip = screens.program.scroll.strip().unwrap();
        strip.reach().1 - strip.at()
    };
    let below = reach(&replay);
    assert!(below > 40, "{below}");
    replay.claude.at = at - 2;
    let screen = replay.claude.screen();
    replay
        .terminal
        .feed_at(STREAM, screen.as_bytes(), replay.at());
    assert_eq!(reach(&replay), below + 2);
}

#[test]
fn a_text_that_gets_shorter_in_mid_scroll_ends_where_it_ends_now() {
    let mut odd = Vec::new();
    for trip in [30.0, 80.0, 150.0] {
        for (name, before, gesture, after) in [
            ("further up", &[slow as Hand][..], slow as Hand, 500.0),
            ("on its way", &[slow], fling_down, 60.0),
            ("pushed", &[slow, fling_down], pull, 100.0),
            ("pulled", &[slow, fling_down], pull, 600.0),
        ] {
            let mut replay = Replay::new(Claude::new(900, 866, CLAUDE), trip);
            for gesture in before {
                replay.go(*gesture);
            }
            replay.claude.folds = Some(replay.now + after);
            // What the phone knows is seen until it hears that it is gone.
            for (gesture, knows) in [(gesture, false), (fling_down, false), (pull, true)] {
                let seen = replay.go(gesture);
                println!("{trip:>4} {name:<10} {seen:.1?}");
                let is_odd = (seen.bare, seen.own, seen.over) != (0, 0, 0);
                if is_odd || (knows && seen.has_faults()) {
                    odd.push((trip, name));
                }
            }
            assert_eq!(replay.claude.at, 862, "{trip} {name}");
        }
    }
    assert_eq!(odd, []);
}

#[test]
fn typing_shows_the_programs_own_screen_at_once() {
    let mut replay = Replay::new(Claude::new(900, 866, CLAUDE), 80.0);
    let mut seen = Seen::default();
    for _ in 0..40 {
        replay.terminal.go_at(1.0, 0.0, replay.at());
        replay.wait(&mut seen);
    }
    let mut bytes = Vec::new();
    replay.terminal.scrolled_at(replay.at(), &mut bytes);
    assert!(Frame::of(&bytes).region().is_some());
    replay.terminal.leave();
    replay.terminal.scrolled_at(replay.at(), &mut bytes);
    assert!(Frame::of(&bytes).region().is_none() && !Frame::of(&bytes).moves());
}

/// The frame a view would draw now.
fn drawn(replay: &Replay) -> Vec<u8> {
    let mut bytes = Vec::new();
    replay.terminal.scrolled_at(replay.at(), &mut bytes);
    bytes
}

#[test]
fn another_size_in_mid_scroll_shows_the_programs_own_screen() {
    for (cols, rows) in [(80, ROWS), (COLS, ROWS - 15)] {
        let mut replay = Replay::new(Claude::new(900, 700, CLAUDE), 80.0);
        let mut seen = Seen::default();
        for _ in 0..60 {
            replay.terminal.go_at(0.3, 0.0, replay.at());
            replay.wait(&mut seen);
        }
        assert!(Frame::of(&drawn(&replay)).region().is_some());
        let position = TerminalPosition {
            run: "one".to_owned(),
            offset: 0,
        };
        let state = TerminalState {
            stream: STREAM,
            position,
            cols,
            rows,
            answers: false,
            fill: None,
        };
        replay.terminal.told(STREAM, state);
        assert!(
            Frame::of(&drawn(&replay)).region().is_none(),
            "{cols} by {rows}"
        );
        replay.terminal.go_at(0.3, 0.0, replay.at());
        assert!(
            Frame::of(&drawn(&replay)).region().is_none(),
            "{cols} by {rows}"
        );
    }
}

#[test]
fn a_drag_starts_from_what_the_program_drew_last() {
    let mut replay = Replay::new(Claude::new(900, 700, CLAUDE), 80.0);
    replay.go(slow);
    // It goes on by itself, and some of its text is another now.
    let at = replay.claude.at - 5;
    replay.claude.at = at;
    for row in [10, 12, 14] {
        let line = usize::try_from(at + row).unwrap();
        replay.claude.lines[line] = format!("  {line} is done");
    }
    let screen = replay.claude.screen();
    replay
        .terminal
        .feed_at(STREAM, screen.as_bytes(), replay.at());
    replay.now += 500.0;
    replay.terminal.go_at(0.01, 0.0, replay.at());
    let bytes = drawn(&replay);
    let frame = Frame::of(&bytes);
    let start = frame.region().unwrap().start;
    let from = at - i64::from(frame.top().1 > 0.0);
    for row in [8, 10, 12, 14, 20] {
        let line = replay.claude.line(from + index(row)).trim_end();
        assert_eq!(frame.text(row - start), line, "row {row}");
    }
}

#[test]
fn an_editor_gets_a_key_for_each_row_the_finger_goes_and_draws_its_own_text() {
    let terminal = Terminal::new();
    terminal.drawn_by(STREAM, "\x1b[?1049hone\r\ntwo\r\nthree");
    terminal.write_by(STREAM, Arc::new(|_: &[u8]| {}));
    let now = Instant::now();
    let mut bytes = Vec::new();
    let mut keys = |by: f64, frames: u64, draws: &str| {
        let mut sent = 0;
        for frame in 0..frames {
            let now = now + Duration::from_millis(frame * 16);
            assert!(terminal.go_at(by, 0.0, now).abs() < f64::EPSILON);
            terminal.feed_at(STREAM, draws.as_bytes(), now);
            terminal.scrolled_at(now, &mut bytes);
            let frame = Frame::of(&bytes);
            assert!(frame.region().is_none() && !frame.moves());
            sent += frame.steps();
        }
        sent
    };
    // Its cursor moves first, then its text does, and then its cursor again.
    assert_eq!(keys(0.25, 20, "\x1b[1;1H"), 5);
    assert_eq!(keys(0.25, 20, "\x1b[1;1H\x1b[L"), 5);
    assert_eq!(keys(-0.25, 20, "\x1b[2;1H"), -5);
    // A finger that holds still sends none.
    assert_eq!(keys(0.0, 100, "\x1b[1;1H"), 0);
}

#[test]
fn a_program_that_asks_for_the_mouse_after_it_drew_is_sent_the_wheel() {
    let terminal = Terminal::new();
    terminal.drawn_by(STREAM, "\x1b[?1049hone\r\ntwo");
    let sent = Arc::<Mutex<Vec<u8>>>::default();
    let into = Arc::clone(&sent);
    let outlet = Arc::new(move |bytes: &[u8]| into.lock().unwrap().extend(bytes));
    terminal.write_by(STREAM, outlet);
    terminal.feed(STREAM, b"\x1b[?1000h\x1b[?1006h");
    terminal.go(1.0, 0.0);
    assert!(sent.lock().unwrap().starts_with(b"\x1b[<64;"));
}

#[test]
fn a_selection_holds_the_text_and_grows_by_what_the_finger_scrolls_to() {
    for trip in [20.0, 120.0] {
        let writes = Does {
            writes: Some(40.0),
            ..CLAUDE
        };
        // It writes under the text from the beginning on, at its end.
        let mut replay = Replay::new(Claude::new(900, 900 - TEXT, writes), trip);
        let mut seen = Seen::default();
        let says = |replay: &Replay| {
            let bytes = drawn(replay);
            let frame = Frame::of(&bytes);
            (0..20).map(|row| frame.text(row)).collect::<Vec<_>>()
        };
        // Numbers are said once in its lines.
        let row = replay.claude.lines[900 - 20..]
            .iter()
            .position(|line| line.contains("made up"))
            .unwrap();
        let row = f64::from(u32::try_from(row).unwrap() + 14);
        assert!(replay.terminal.select(row, 3));
        replay.terminal.grab(false);
        replay.terminal.drag(row, 50);
        let last = replay.terminal.selected().unwrap();
        let before = says(&replay);
        for _ in 0..60 {
            replay.wait(&mut seen);
        }
        assert_eq!(says(&replay), before, "{trip}");
        assert_eq!(seen.reports, 0);
        // Its first end is held at the top, and the text goes by under it.
        replay.terminal.grab(true);
        replay.terminal.hold(1, 1);
        for _ in 0..600 {
            replay.wait(&mut seen);
            replay.terminal.go_at(0.2, 0.0, replay.at());
            drawn(&replay);
            replay.terminal.drag(0.0, 0);
        }
        let text = replay.terminal.selected().unwrap();
        let text: Vec<&str> = text.split('\n').collect();
        let lines = &replay.claude.lines;
        let end = lines.iter().position(|line| line.ends_with(&last)).unwrap() + 1;
        assert!(text.len() > 100, "{} at {trip}", text.len());
        assert_eq!(text, lines[end - text.len()..end], "{trip}");
        replay.terminal.unselect();
        assert_eq!(replay.terminal.selected(), None);
    }
}
