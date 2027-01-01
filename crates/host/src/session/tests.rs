//! Sessions, tested with the fake agent in real ptys, and the kept screen's
//! redraw tested cell for cell.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::{Cell, Hyperlink};
use floti_protocol::Knowable;
use floti_protocol::channels::sessions::TerminalFollow;
use floti_protocol::message::{TerminalFillKind, TerminalPosition};
use tokio::sync::mpsc::error::TryRecvError;

use super::live::end_after_grace;
use super::redraw::primary_grid;
use super::*;
use crate::agent::{AgentBackend, LaunchFolder, LaunchRequest};
use crate::platform::process_tree::{Native, ProcessTree};
use crate::store::Store;
use crate::testkit::{FakeAgent, FakeAgentBackend, PATIENCE, TestDirs};

const A: ClientId = ClientId(1);
const B: ClientId = ClientId(2);

/// The fake agent built beside this test binary. `cargo nextest run` and
/// `cargo test` build it for `floti-host`, because the crate has integration
/// tests.
pub(crate) fn fake_agent_exe() -> PathBuf {
    let exe = std::env::current_exe().expect("find the test binary");
    let dir = exe
        .parent()
        .and_then(Path::parent)
        .expect("the test binary is in <target>/<profile>/deps");
    let path = dir.join(format!("floti-fake-agent{}", std::env::consts::EXE_SUFFIX));
    assert!(
        path.is_file(),
        "{} is missing: build it with `cargo build -p floti-host --bin floti-fake-agent`, which `cargo nextest run -p floti-host` and `cargo test -p floti-host` do",
        path.display()
    );
    path
}

// ---------------------------------------------------------------------------
// The kept screen, redrawn cell for cell
// ---------------------------------------------------------------------------

/// How hyperlink ids are compared.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Links {
    /// Ids match exactly: `replay` was drawn from `host`'s redraw alone.
    Exact,
    /// A link written without an id gets one made up by each terminal that
    /// parses it (`<n>_alacritty`), so two terminals that each parsed the
    /// same anonymous link match by its address.
    SameAddress,
}

/// Asserts that `replay` shows what `host` shows: every cell of the primary
/// screen and its scrollback, the alternate screen when it is showing, both
/// cursors, the pen, the modes and the palette.
fn assert_same_screen(host: &mut Screen, replay: &mut Screen) {
    assert_same_screen_with(host, replay, Links::SameAddress);
}

fn assert_same_screen_with(host: &mut Screen, replay: &mut Screen, links: Links) {
    assert_eq!(host.size(), replay.size(), "size");
    let host_primary = primary_grid(host.term_mut());
    let replay_primary = primary_grid(replay.term_mut());
    assert_same_grid(&host_primary, &replay_primary, "primary screen", links);
    let (host_term, replay_term) = (host.term(), replay.term());
    assert_eq!(host_term.mode(), replay_term.mode(), "modes");
    if host_term.mode().contains(TermMode::ALT_SCREEN) {
        assert_same_grid(
            host_term.grid(),
            replay_term.grid(),
            "alternate screen",
            links,
        );
    }
    assert_eq!(
        host_term.cursor_style(),
        replay_term.cursor_style(),
        "cursor style"
    );
    for index in 0..269 {
        assert_eq!(
            host_term.colors()[index],
            replay_term.colors()[index],
            "palette entry {index}"
        );
    }
}

fn comparable(cell: &Cell, links: Links) -> Cell {
    let mut cell = cell.clone();
    if links == Links::SameAddress
        && let Some(link) = cell.hyperlink()
        && link.id().ends_with("_alacritty")
    {
        cell.set_hyperlink(Some(Hyperlink::new(Some("made up"), link.uri().to_owned())));
    }
    cell
}

fn assert_same_grid(host: &Grid<Cell>, replay: &Grid<Cell>, what: &str, links: Links) {
    assert_eq!(
        host.history_size(),
        replay.history_size(),
        "{what}: scrollback lines"
    );
    for line in host.topmost_line().0..=host.bottommost_line().0 {
        for col in 0..host.columns() {
            let at = (Line(line), Column(col));
            assert_eq!(
                comparable(&host[at.0][at.1], links),
                comparable(&replay[at.0][at.1], links),
                "{what}: the cell at line {line}, column {col}\nhost line:   {:?}\nreplay line: {:?}",
                text(host, line),
                text(replay, line),
            );
        }
    }
    assert_eq!(host.cursor.point, replay.cursor.point, "{what}: cursor");
    assert_eq!(
        host.cursor.input_needs_wrap, replay.cursor.input_needs_wrap,
        "{what}: cursor waiting to wrap"
    );
    assert_eq!(
        comparable(&host.cursor.template, links),
        comparable(&replay.cursor.template, links),
        "{what}: pen"
    );
    assert_eq!(
        host.saved_cursor.point, replay.saved_cursor.point,
        "{what}: saved cursor"
    );
    assert_eq!(
        comparable(&host.saved_cursor.template, links),
        comparable(&replay.saved_cursor.template, links),
        "{what}: saved pen"
    );
}

fn text(grid: &Grid<Cell>, line: i32) -> String {
    (0..grid.columns())
        .map(|col| grid[Line(line)][Column(col)].c)
        .collect()
}

/// Draws `bytes` on a host screen, writes its redraw into an empty screen of
/// the same size and checks the two match, and that redrawing left the host
/// as it was.
fn assert_redraws(size: TermSize, bytes: &[u8]) {
    let mut host = Screen::new(size);
    host.feed(bytes);
    let redraw = host.redraw();
    let mut replay = Screen::new(size);
    replay.feed(&redraw);
    assert_same_screen_with(&mut host, &mut replay, Links::Exact);

    let mut untouched = Screen::new(size);
    untouched.feed(bytes);
    assert_same_screen(&mut untouched, &mut host);
    assert_eq!(host.redraw(), redraw, "a second redraw differs");
}

/// A screen with colours of every kind, attributes, wide and combining
/// characters, a hyperlink, a tab, wrapped lines, lines scrolled into the
/// scrollback, erased cells with a background, cursor movement, a saved
/// cursor, a changed palette, set modes and a pen left on.
fn busy_screen() -> Vec<u8> {
    let mut s = String::new();
    s.push_str("\x1b]4;1;rgb:12/34/56\x07\x1b]11;rgb:01/02/03\x07");
    for i in 0..30 {
        let _ = write!(s, "\x1b[3{}mline {i}\x1b[0m\r\n", i % 8);
    }
    s.push_str("\x1b[1;2;3;4:3;7;9;38;2;10;20;30;48;5;200;58;5;9mstyled\x1b[0m ");
    s.push_str("\x1b[92;101mbright\x1b[0m \x1b[4:2;58;2;1;2;3mdouble\x1b[0m\r\n");
    s.push_str("wide: 漢字 e\u{301} \x1b]8;id=x;https://floti.dev\x1b\\link\x1b]8;;\x1b\\ ");
    s.push_str("\x1b]8;;https://example.com\x1b\\anon\x1b]8;;\x1b\\\r\n");
    s.push_str("a\tb\t\x1b[44mc\r\n");
    s.push_str("abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJ\r\n");
    s.push_str("\x1b[45m\x1b[K\x1b[0m\r\n");
    s.push_str("xxxxxxxxxxxxxxxxxxx漢\r\n");
    s.push_str("\x1b[3;5H\x1b[33mmoved\x1b7\x1b[6;2H\x1b[1;36m");
    s.push_str("\x1b[?2004h\x1b[?1h\x1b[?1002h\x1b[?1006h\x1b[?1004h\x1b[?25l\x1b=\x1b[5 q");
    s.into_bytes()
}

#[test]
fn s16_redraw_reproduces_a_busy_screen_cell_for_cell() {
    assert_redraws(TermSize::new(20, 8), &busy_screen());
}

#[test]
fn s16_redraw_reproduces_the_alternate_screen_over_the_primary_one() {
    let mut bytes = busy_screen();
    bytes.extend_from_slice(
        "\x1b[?1049h\x1b[2J\x1b[H\x1b[32malt text\x1b[0m\r\n漢字\x1b[4;3H\x1b[41m!\x1b7\x1b[2;7H\x1b[1;35m"
            .as_bytes(),
    );
    assert_redraws(TermSize::new(20, 8), &bytes);
}

/// Checks that the screen `bytes` draw, sent without its scrollback, is what a
/// terminal that never had one shows: `shown` after the scrollback `scrolled`
/// leaves has been cleared.
fn assert_draws_the_screen_alone(size: TermSize, scrolled: &[u8], shown: &[u8]) {
    let mut host = Screen::new(size);
    host.feed(scrolled);
    host.feed(shown);
    let mut replay = Screen::new(size);
    replay.feed(&host.redraw_screen().expect("it has scrollback"));

    let mut cleared = Screen::new(size);
    cleared.feed(scrolled);
    cleared.feed(b"\x1b[3J");
    cleared.feed(shown);
    assert_same_screen(&mut cleared, &mut replay);
}

#[test]
fn a_redraw_of_the_screen_alone_draws_it_without_its_scrollback() {
    let size = TermSize::new(20, 8);
    assert_draws_the_screen_alone(size, &busy_screen(), b"");
    assert_draws_the_screen_alone(
        size,
        &busy_screen(),
        b"\x1b[?1049h\x1b[2J\x1b[H\x1b[32malternate\x1b[4;6Hhere\x1b[3",
    );
    let mut short = Screen::new(size);
    short.feed(b"one line");
    assert_eq!(short.redraw_screen(), None, "there is nothing to leave out");
}

#[test]
fn s16_redraw_reproduces_a_cursor_waiting_to_wrap() {
    assert_redraws(TermSize::new(10, 4), b"0123456789");
    assert_redraws(TermSize::new(10, 4), "abc\r\n01234567漢".as_bytes());
    assert_redraws(TermSize::new(10, 4), b"\x1b[?7l0123456789XYZ");
}

#[test]
fn s16_redraw_reproduces_modes_set_away_from_their_defaults() {
    assert_redraws(
        TermSize::new(12, 4),
        b"\x1b[4h\x1b[20h\x1b[?1007l\x1b[?1000h\x1b[?1005hab",
    );
}

#[test]
fn s16_a_client_attaching_inside_an_escape_sequence_continues_it() {
    let size = TermSize::new(20, 5);
    let first: &[u8] = "plain \x1b[1;3".as_bytes();
    let rest: &[u8] = "1mred\x1b]8;;https://x\x1b\\lnk\x1b]8;;\x1b\\ \u{20ac}".as_bytes();
    // The euro sign's three bytes are split across the boundary too.
    let split = rest.len() - 2;

    let mut host = Screen::new(size);
    host.feed(first);
    host.feed(&rest[..split]);
    let mut replay = Screen::new(size);
    replay.feed(&host.redraw());
    host.feed(&rest[split..]);
    replay.feed(&rest[split..]);
    assert_same_screen(&mut host, &mut replay);

    let mut host = Screen::new(size);
    host.feed(first);
    let mut replay = Screen::new(size);
    replay.feed(&host.redraw());
    host.feed(rest);
    replay.feed(rest);
    assert_same_screen(&mut host, &mut replay);
}

// ---------------------------------------------------------------------------
// Sessions in ptys, with the fake agent
// ---------------------------------------------------------------------------

/// What one attached client has been sent.
struct Watcher {
    number: u64,
    redraw: Vec<u8>,
    output: tokio::sync::mpsc::UnboundedReceiver<SessionOutput>,
    data: Vec<u8>,
    events: Vec<SessionOutput>,
    closed: bool,
}

impl Watcher {
    fn attach(session: &Session, client: ClientId, size: TermSize) -> Self {
        let attachment = session.attach(client, size).expect("attach");
        Self {
            number: attachment.number,
            redraw: attachment.redraw,
            output: attachment.output,
            data: Vec::new(),
            events: Vec::new(),
            closed: false,
        }
    }

    /// A watch-only attachment.
    fn watch(session: &Session, client: ClientId) -> Self {
        let attachment = session.watch(client).expect("watch");
        Self {
            number: attachment.number,
            redraw: attachment.redraw,
            output: attachment.output,
            data: Vec::new(),
            events: Vec::new(),
            closed: false,
        }
    }

    /// Attached as `how` says, with what it was told if it follows.
    fn attach_as(session: &Session, client: ClientId, how: Attaching) -> (Self, Option<View>) {
        let attachment = session.attach_as(client, how).expect("attach");
        let watcher = Self {
            number: attachment.number,
            redraw: attachment.redraw,
            output: attachment.output,
            data: Vec::new(),
            events: Vec::new(),
            closed: false,
        };
        (watcher, attachment.view)
    }

    /// Attached to type and following, from `from` when it says where it was.
    fn follow(session: &Session, client: ClientId, from: Option<TerminalPosition>) -> (Self, View) {
        let how = Attaching {
            follow: Some(TerminalFollow {
                from,
                screen_first: false,
            }),
            ..Attaching::default()
        };
        let (watcher, view) = Self::attach_as(session, client, how);
        (watcher, view.expect("it follows"))
    }

    /// What it has been told of who answers since it was last asked.
    fn told_answers(&mut self) -> Vec<bool> {
        self.pump();
        std::mem::take(&mut self.events)
            .into_iter()
            .filter_map(|event| match event {
                SessionOutput::Answers(answers) => Some(answers),
                _ => None,
            })
            .collect()
    }

    /// Takes in what has arrived; whether anything had.
    fn pump(&mut self) -> bool {
        let mut any = false;
        loop {
            match self.output.try_recv() {
                Ok(output) => {
                    any = true;
                    if let SessionOutput::Data(bytes) = &output {
                        self.data.extend_from_slice(bytes);
                    }
                    self.events.push(output);
                }
                Err(TryRecvError::Empty) => return any,
                Err(TryRecvError::Disconnected) => {
                    self.closed = true;
                    return any;
                }
            }
        }
    }

    fn wait_for(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            self.pump();
            if done(self) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "waited {PATIENCE:?} for {what}; received so far: {:?}",
                String::from_utf8_lossy(&self.data)
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for_text(&mut self, text: &str) {
        self.wait_for(&format!("{text:?}"), |watcher| watcher.has(text));
    }

    fn has(&self, text: &str) -> bool {
        self.data
            .windows(text.len())
            .any(|window| window == text.as_bytes())
    }

    fn exit(&self) -> Option<&SessionExit> {
        self.events.iter().find_map(|event| match event {
            SessionOutput::Exited(exit) => Some(exit),
            _ => None,
        })
    }

    /// An empty terminal of `size` with everything this client was sent
    /// written into it.
    fn replay(&self, size: TermSize) -> Screen {
        let mut screen = Screen::new(size);
        screen.feed(&self.redraw);
        screen.feed(&self.data);
        screen
    }
}

/// `client` caught up on its attachment `number`, which is its latest.
fn again(session: &Session, client: ClientId, number: u64) -> Attachment {
    let attachment = session.reattach(client, number).expect("reattach");
    attachment.expect("nothing has replaced it")
}

/// What [`settle`] has the program print.
const CAUGHT_UP: &str = "all caught up";

/// Has the program print [`CAUGHT_UP`] after everything it was sent, and
/// waits until every watcher has it: all the output before it has reached
/// each of them.
fn settle(session: &Session, watchers: &mut [&mut Watcher]) {
    let line = format!("{CAUGHT_UP}\r\n");
    session
        .input(A, format!("/print {}\r", hex(line.as_bytes())).as_bytes())
        .unwrap();
    for watcher in watchers.iter_mut() {
        watcher.wait_for_text(CAUGHT_UP);
    }
}

/// The store, noting at each exit whether the host still listed the session
/// when the exit was recorded: the moment the clients are told.
struct WatchedLedger {
    store: Arc<Mutex<Store>>,
    host: OnceLock<Weak<SessionHost>>,
    listed_at_exit: Mutex<Vec<(SessionId, bool)>>,
}

impl SessionLedger for WatchedLedger {
    fn started(&self, row: &NewSessionRow) -> crate::error::Result<SessionId> {
        self.store.as_ref().started(row)
    }

    fn finished(&self, id: SessionId, exit: &SessionExit) -> crate::error::Result<()> {
        let listed = self
            .host
            .get()
            .and_then(Weak::upgrade)
            .is_some_and(|host| host.get(id).is_some());
        self.listed_at_exit.lock().unwrap().push((id, listed));
        self.store.as_ref().finished(id, exit)
    }
}

struct Fixture {
    agent: FakeAgent,
    host: Arc<SessionHost>,
    ledger: Arc<WatchedLedger>,
    store: Arc<Mutex<Store>>,
    /// Last: fields drop in order, and the folder goes only once nothing in it is open.
    dirs: TestDirs,
}

impl Fixture {
    fn new() -> Self {
        Self::with_env(std::env::vars_os().collect())
    }

    fn with_env(inherited: Vec<(OsString, OsString)>) -> Self {
        let dirs = TestDirs::new();
        let agent = FakeAgent::new(fake_agent_exe(), &dirs);
        let store = Arc::new(Mutex::new(Store::open(&dirs.data).expect("open the store")));
        let ledger = Arc::new(WatchedLedger {
            store: store.clone(),
            host: OnceLock::new(),
            listed_at_exit: Mutex::new(Vec::new()),
        });
        let host = Arc::new(SessionHost::new(
            inherited,
            ledger.clone(),
            Arc::new(Native),
        ));
        let _ = ledger.host.set(Arc::downgrade(&host));
        Self {
            dirs,
            agent,
            host,
            ledger,
            store,
        }
    }

    fn start(&self, folder: &Path, args: &[&str], size: TermSize) -> Arc<Session> {
        self.start_for(folder, args, size, Some(A))
    }

    /// Starts a session for `client`, or for nobody, as a child an agent
    /// started is.
    fn start_for(
        &self,
        folder: &Path,
        args: &[&str],
        size: TermSize,
        client: Option<ClientId>,
    ) -> Arc<Session> {
        let launch_folder = LaunchFolder::create(&self.dirs.data).expect("create a launch folder");
        let backend = self.agent.backend(args.iter().copied());
        let spec = backend
            .launch(
                &LaunchRequest {
                    folder: folder.to_path_buf(),
                    ..LaunchRequest::default()
                },
                &launch_folder,
            )
            .unwrap()
            .spec;
        self.host
            .start(StartSession {
                spec,
                name: "fake 1".into(),
                size,
                client,
                conversation_id: Some("conversation-1".into()),
                backend: backend.id().clone(),
                origin: Default::default(),
                opened_by: None,
                opened_as: None,
            })
            .expect("start the session")
    }

    /// The session's row: status, exit code, ended_at, duration_ms, name,
    /// cwd, argv, conversation and backend.
    fn row(&self, id: SessionId) -> Row {
        let store = self.store.lock().unwrap();
        store
            .connection()
            .query_row(
                "SELECT status, exit_code, ended_at, duration_ms, name, cwd, argv, \
                 claude_session_id, backend FROM sessions WHERE id = ?1",
                [id.0],
                |row| {
                    Ok(Row {
                        status: row.get(0)?,
                        exit_code: row.get(1)?,
                        ended_at: row.get(2)?,
                        duration_ms: row.get(3)?,
                        name: row.get(4)?,
                        cwd: row.get(5)?,
                        argv: row.get(6)?,
                        conversation_id: row.get(7)?,
                        backend: row.get(8)?,
                    })
                },
            )
            .expect("the session has a row")
    }
}

#[derive(Debug)]
struct Row {
    status: String,
    exit_code: Option<i64>,
    ended_at: Option<String>,
    duration_ms: Option<i64>,
    name: String,
    cwd: String,
    argv: String,
    conversation_id: Option<String>,
    backend: Option<String>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn wait_until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "waited {PATIENCE:?} for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn s15_a_session_runs_in_a_pty_in_its_folder_with_the_session_environment_and_relays_output_and_keys()
 {
    let mut inherited: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    for (name, value) in [
        ("CLAUDECODE", "1"),
        ("CLAUDE_CODE_SESSION_ID", "outer"),
        ("CLAUDE_CODE_ENTRYPOINT", "cli"),
        ("CLAUDE_CODE_CHILD_SESSION", "1"),
        ("CLAUDE_PID", "4242"),
        ("NO_COLOR", "1"),
        ("TERM", "dumb"),
        ("COLORTERM", "no"),
    ] {
        inherited.retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
        inherited.push((name.into(), value.into()));
    }
    let fx = Fixture::with_env(inherited);
    let folder = fx.dirs.folder("a project with spaces");
    let size = TermSize::new(80, 24);
    let session = fx.start(&folder, &[], size);
    let mut a = Watcher::attach(&session, A, size);
    let mut b = Watcher::attach(&session, B, size);

    session.input(A, b"hello there\r").unwrap();
    session.input(B, b"from b\r").unwrap();
    a.wait_for_text("echo: from b");
    b.wait_for_text("echo: from b");
    settle(&session, &mut [&mut a, &mut b]);

    let record = fx
        .agent
        .wait_for_record(session.pid(), PATIENCE, |record| record.input.len() >= 2);
    assert_eq!(
        record.input[..2],
        ["hello there", "from b"],
        "the keys reached the program"
    );
    assert_eq!(
        std::fs::canonicalize(&record.cwd).unwrap(),
        std::fs::canonicalize(&folder).unwrap(),
        "the program ran in the session's folder"
    );
    assert_eq!(
        record.env.get("TERM").map(String::as_str),
        Some("xterm-256color")
    );
    assert_eq!(
        record.env.get("COLORTERM").map(String::as_str),
        Some("truecolor")
    );
    assert_eq!(
        record.env.get("FORCE_HYPERLINK").map(String::as_str),
        Some("1")
    );
    for gone in STRIPPED_ENV {
        assert!(
            !record
                .env_names
                .iter()
                .any(|name| name.eq_ignore_ascii_case(gone)),
            "{gone} reached the session: {:?}",
            record.env_names
        );
    }
    assert!(
        record
            .env_names
            .iter()
            .any(|name| name == "FLOTI_FAKE_AGENT_LOG")
    );

    // Byte for byte: B attached after A, so what B was sent live is exactly
    // the end of what A was sent. Both take in what has arrived under the
    // lock the session sends its output under, so neither is a piece ahead.
    session
        .with_screen(|_| {
            a.pump();
            b.pump();
        })
        .expect("the session still has its screen");
    assert!(!b.data.is_empty());
    assert!(
        a.data.ends_with(&b.data),
        "A and B were sent different output\nA: {:?}\nB: {:?}",
        String::from_utf8_lossy(&a.data),
        String::from_utf8_lossy(&b.data)
    );
    assert!(a.has("echo: hello there"));

    let row = fx.row(session.id());
    assert_eq!(row.status, "running");
    assert_eq!(row.name, "fake 1");
    assert_eq!(Path::new(&row.cwd), folder);
    assert_eq!(row.argv, "[]");
    assert_eq!(row.conversation_id.as_deref(), Some("conversation-1"));
    assert_eq!(row.backend.as_deref(), Some(FakeAgentBackend::ID));

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn s16_a_client_attaching_mid_session_gets_the_screen_then_the_live_output() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(40, 10);
    let mut drawing = String::new();
    for i in 0..25 {
        let _ = write!(drawing, "\x1b[3{}mrow {i}\x1b[0m\r\n", i % 8);
    }
    drawing.push_str("\x1b[1;44mbold on blue\x1b[0m 漢字 \x1b[3;10Hmoved here\x1b[8;1Hdrawn\r\n");
    let trigger = fx.dirs.root().join("draw");
    let print = format!("--fake-print-on={}", trigger.display());
    let session = fx.start(&folder, &[&print], size);
    let mut a = Watcher::attach(&session, A, size);
    // Once A is attached, so the drawing is in its live output and not in the
    // screen it was first sent. Whole at once, as the program looks for it.
    let whole = trigger.with_extension("whole");
    std::fs::write(&whole, hex(drawing.as_bytes())).unwrap();
    std::fs::rename(&whole, &trigger).unwrap();
    a.wait_for_text("drawn");
    session.input(A, b"first\r").unwrap();
    a.wait_for_text("echo: first");

    let mut b = Watcher::attach(&session, B, size);
    assert!(!b.redraw.is_empty());
    let later = "\x1b[?1049h\x1b[2J\x1b[H\x1b[32malternate\x1b[0m\x1b[4;6H\x1b[1mhere";
    session
        .input(A, format!("/print {}\r", hex(later.as_bytes())).as_bytes())
        .unwrap();
    session.input(B, b"second\r").unwrap();
    a.wait_for_text("echo: second");
    b.wait_for_text("echo: second");
    settle(&session, &mut [&mut a, &mut b]);

    session
        .with_screen(|host| {
            // The session feeds its screen and sends its clients each piece
            // of output under the lock held here, so once both have taken in
            // what has arrived they were sent exactly what the screen shows,
            // even when the program printed more after it caught up.
            a.pump();
            b.pump();
            assert!(
                a.data.ends_with(&b.data),
                "B's live output is not exactly the end of A's"
            );
            assert_same_screen(host, &mut b.replay(size));
            assert_same_screen(host, &mut a.replay(size));
        })
        .expect("the session still has its screen");

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn s17_a_session_takes_the_size_of_the_client_that_typed_last() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let small = TermSize::new(80, 24);
    let large = TermSize::new(120, 40);
    let session = fx.start(&folder, &[], small);
    let mut a = Watcher::attach(&session, A, small);
    let mut b = Watcher::attach(&session, B, large);
    assert_eq!(session.size(), small, "attaching does not resize");

    session.input(B, b"from b\r").unwrap();
    assert_eq!(session.size(), large);
    assert_eq!(session.pty_size(), Some(large), "the pty took B's size");
    assert_eq!(session.with_screen(|screen| screen.size()), Some(large));
    a.wait_for("A told of the new size", |w| {
        w.events.contains(&SessionOutput::Resized(large))
    });
    b.wait_for_text("echo: from b");

    session.input(A, b"from a\r").unwrap();
    assert_eq!(session.size(), small);
    assert_eq!(session.pty_size(), Some(small));
    assert_eq!(session.with_screen(|screen| screen.size()), Some(small));

    // A typed last: its resize applies at once, B's waits until B types.
    let medium = TermSize::new(100, 30);
    session.resize(A, medium).unwrap();
    assert_eq!(session.size(), medium);
    session.resize(B, TermSize::new(132, 50)).unwrap();
    assert_eq!(session.size(), medium);
    session.input(B, b"again\r").unwrap();
    assert_eq!(session.size(), TermSize::new(132, 50));
    assert_eq!(session.pty_size(), Some(TermSize::new(132, 50)));

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn a_session_nobody_has_typed_into_takes_the_size_its_clients_terminal_reports() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let started = TermSize::new(120, 32);
    let card = TermSize::new(85, 17);
    let session = fx.start_for(&folder, &[], started, None);
    let _a = Watcher::attach(&session, A, card);
    assert_eq!(session.size(), started, "attaching does not resize");

    // A child an agent started has no size of a client's: the first terminal to
    // report one gets the program laid out for it, without typing.
    session.resize(A, card).unwrap();
    assert_eq!(session.size(), card);
    assert_eq!(
        session.pty_size(),
        Some(card),
        "the pty took the card's size"
    );
    assert_eq!(session.with_screen(|screen| screen.size()), Some(card));

    // Once a client has typed, only its resizes apply.
    let large = TermSize::new(132, 50);
    let _b = Watcher::attach(&session, B, large);
    session.input(B, b"hello\r").unwrap();
    assert_eq!(session.size(), large);
    session.resize(A, card).unwrap();
    assert_eq!(session.size(), large, "A's report waits until A types");

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn a_client_that_reconnects_has_its_first_resize_applied_without_typing() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let small = TermSize::new(80, 24);
    let session = fx.start(&folder, &[], small);
    let mut a = Watcher::attach(&session, A, small);
    session.input(A, b"first\r").unwrap();
    a.wait_for_text("echo: first");

    // The window's connection drops while it was the one that typed last, and
    // it comes back as a new client: every connection is one.
    session.detach(A);
    let again = ClientId(3);
    let _again = Watcher::attach(&session, again, small);
    let wide = TermSize::new(132, 50);
    session.resize(again, wide).unwrap();
    assert_eq!(session.size(), wide, "the new connection's size is applied");
    assert_eq!(session.pty_size(), Some(wide));
    assert_eq!(session.with_screen(|screen| screen.size()), Some(wide));

    // Detaching a client that did not type last leaves the typist as it is.
    let _b = Watcher::attach(&session, B, small);
    session.detach(B);
    session.input(again, b"mine\r").unwrap();
    let _a = Watcher::attach(&session, A, small);
    session.detach(A);
    session.resize(B, small).unwrap();
    assert_eq!(session.size(), wide, "a client gone is not the one typing");

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn a_watching_client_gets_the_screen_and_output_but_sets_no_size_and_types_nothing() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let started = TermSize::new(120, 32);
    // Nobody has typed: a size reported by an ordinary client would apply.
    let session = fx.start_for(&folder, &[], started, None);
    let mut typist = Watcher::attach(&session, A, started);
    session.input(A, b"first\r").unwrap();
    typist.wait_for_text("echo: first");

    // The watcher is sent the screen as it is, and live output after it.
    let mut watcher = Watcher::watch(&session, B);
    assert!(
        String::from_utf8_lossy(&watcher.redraw).contains("echo: first"),
        "the watcher is given the current screen"
    );

    // Its keys reach nothing, and it does not become the one that typed
    // last.
    session.input(B, b"stolen\r").unwrap();
    session.resize(B, TermSize::new(40, 10)).unwrap();
    assert_eq!(session.size(), started, "a watcher's size is not taken");
    assert_eq!(session.pty_size(), Some(started));

    session.input(A, b"later\r").unwrap();
    typist.wait_for_text("echo: later");
    watcher.wait_for_text("echo: later");
    assert!(!typist.has("stolen"), "the program was typed into");
    assert!(!watcher.has("stolen"));
    assert_eq!(session.size(), started);

    // A's size still applies as the typist's: B's report changed nothing for
    // A either.
    let wide = TermSize::new(132, 50);
    session.resize(A, wide).unwrap();
    assert_eq!(session.size(), wide);
    watcher.wait_for("told of the size", |w| {
        w.events.contains(&SessionOutput::Resized(wide))
    });

    // Attached to type, the same client is an ordinary one.
    let _b = Watcher::attach(&session, B, TermSize::new(90, 30));
    session.input(B, b"mine\r").unwrap();
    assert_eq!(session.size(), TermSize::new(90, 30));

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn a_size_a_watching_client_takes_reaches_the_program_and_is_given_back() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let desk = TermSize::new(132, 50);
    let phone = TermSize::new(45, 60);
    let session = fx.start(&folder, &[], desk);
    let mut a = Watcher::attach(&session, A, desk);
    session.input(A, b"first\r").unwrap();
    a.wait_for_text("echo: first");
    let sizes = |session: &Session| {
        (
            session.size(),
            session.pty_size(),
            session.with_screen(|screen| screen.size()),
        )
    };
    let all = |size: TermSize| (size, Some(size), Some(size));

    let _b = Watcher::watch(&session, B);
    session.take_size(B, phone, &[]).unwrap();
    assert_eq!(sizes(&session), all(phone));
    a.wait_for("A told of the new size", |w| {
        w.events.contains(&SessionOutput::Resized(phone))
    });
    assert_eq!(*session.typing().borrow(), 1, "nobody typed for it");

    // A's terminal answers the program as it draws afresh, then falls behind
    // and is caught up: the size stands, and A's own is not lost.
    session.input(A, b"\x1b[12;40R").unwrap();
    let _a = again(&session, A, a.number);
    assert_eq!(sizes(&session), all(phone));
    // B's stream is opened again.
    session.detach(B);
    let _b = Watcher::watch(&session, B);
    assert_eq!(sizes(&session), all(phone));
    session.give_size(B, &[]).unwrap();
    assert_eq!(sizes(&session), all(desk));

    // Its connection ending gives it back too, and so does A typing.
    session.take_size(B, phone, &[]).unwrap();
    session.client_left(B);
    assert_eq!(sizes(&session), all(desk));
    session.take_size(B, phone, &[]).unwrap();
    session.input(A, b"x").unwrap();
    assert_eq!(sizes(&session), all(desk));

    // B typed last and detaches: the session is not left at its size.
    let _b = Watcher::attach(&session, B, phone);
    session.input(B, b"y").unwrap();
    assert_eq!(sizes(&session), all(phone));
    session.detach(B);
    assert_eq!(sizes(&session), all(desk));

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
    assert!(session.take_size(B, phone, &[]).is_err(), "it has ended");
}

#[test]
fn a_watching_client_caught_up_stays_a_watcher() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start_for(&folder, &[], size, None);
    let watcher = Watcher::watch(&session, B);
    let _again = again(&session, B, watcher.number);
    session.input(B, b"stolen\r").unwrap();
    session.resize(B, TermSize::new(40, 10)).unwrap();
    assert_eq!(session.size(), size);
    assert!(session.typing().borrow().eq(&0), "nothing was typed");

    // One that typed stays one.
    let a = Watcher::attach(&session, A, size);
    let _again = again(&session, A, a.number);
    session.input(A, b"typed\r").unwrap();
    assert_eq!(*session.typing().borrow(), 1);

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn a_client_that_was_away_is_given_what_it_missed_and_its_terminal_is_the_sessions_again() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(40, 10);
    let session = fx.start(&folder, &[], size);
    let mut a = Watcher::attach(&session, A, size);
    session.input(A, b"first\r").unwrap();
    a.wait_for_text("echo: first");

    let (mut b, view) = Watcher::follow(&session, B, None);
    assert_eq!(view.fill, TerminalFillKind::Whole);
    settle(&session, &mut [&mut a, &mut b]);
    let mut terminal = b.replay(size);
    let left = TerminalPosition {
        offset: view.position.offset + b.data.len() as u64,
        ..view.position
    };
    session.detach(B);
    assert!(session.keeps_output());

    let away = "\x1b[31mred\x1b[0m\r\nmore\r\n\x1b[1;5Hmoved\x1b[8;1Hlast one\r\n";
    session
        .input(A, format!("/print {}\r", hex(away.as_bytes())).as_bytes())
        .unwrap();
    a.wait_for_text("last one");

    // The same connection or another: a position is not a client's.
    let (mut again, view) = Watcher::follow(&session, ClientId(3), Some(left.clone()));
    assert_eq!(view.fill, TerminalFillKind::Missed);
    assert!(!again.redraw.is_empty());
    assert_eq!(
        view.position.offset,
        left.offset + again.redraw.len() as u64,
        "it is sent what it missed and nothing else"
    );
    terminal.feed(&again.redraw);
    session
        .with_screen(|host| {
            again.pump();
            terminal.feed(&again.data);
            assert_same_screen(host, &mut terminal);
        })
        .expect("the session still has its screen");

    // After a size change no bytes make its terminal the session's.
    let here = TerminalPosition {
        offset: view.position.offset + again.data.len() as u64,
        ..view.position
    };
    session.resize(A, TermSize::new(60, 12)).unwrap();
    session.resize(A, size).unwrap();
    let (_, view) = Watcher::follow(&session, ClientId(3), Some(here));
    assert_eq!(view.fill, TerminalFillKind::Whole);

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
    assert!(!session.keeps_output(), "nobody can come back to it");
}

#[test]
fn one_client_attached_to_type_answers_the_program_a_computer_before_a_phone() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let session = fx.start_for(&folder, &[], TermSize::new(80, 24), None);
    let (phone, tablet, desk, old_desk) = (ClientId(1), ClientId(2), ClientId(3), ClientId(4));
    let how = |phone: bool, watching: bool, follows: bool| Attaching {
        watching,
        phone,
        follow: follows.then(TerminalFollow::default),
    };
    let answers = |view: Option<View>| view.expect("it follows").answers;

    // One that watches, and a phone that is not told, answer nothing.
    let (_watching, view) = Watcher::attach_as(&session, tablet, how(true, true, true));
    assert!(!answers(view));
    let _old_phone = Watcher::attach_as(&session, ClientId(5), how(true, false, false));
    let (mut p, view) = Watcher::attach_as(&session, phone, how(true, false, true));
    assert!(answers(view));
    let (mut t, view) = Watcher::attach_as(&session, tablet, how(true, false, true));
    assert!(!answers(view), "another phone answers already");

    let (mut d, view) = Watcher::attach_as(&session, desk, how(false, false, true));
    assert!(answers(view));
    assert_eq!(p.told_answers(), [false]);
    // A computer that follows nothing answers by itself.
    let _old = Watcher::attach_as(&session, old_desk, how(false, false, false));
    assert_eq!(d.told_answers(), [false]);
    assert_eq!(p.told_answers(), [false; 0]);
    session.detach(old_desk);
    assert_eq!(d.told_answers(), [true]);

    session.client_left(desk);
    assert_eq!(p.told_answers(), [true]);
    // Caught up, it is still the one.
    assert!(answers(again(&session, phone, p.number).view));
    session.detach(phone);
    assert_eq!(t.told_answers(), [true]);

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn an_attachment_that_was_replaced_neither_takes_the_output_back_nor_keeps_the_answering() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let session = fx.start_for(&folder, &[], TermSize::new(80, 24), None);
    let (desk, phone) = (ClientId(1), ClientId(2));
    let how = |phone: bool| Attaching {
        phone,
        follow: Some(TerminalFollow::default()),
        ..Attaching::default()
    };
    let (mut p, _) = Watcher::attach_as(&session, phone, how(true));
    let (old, _) = Watcher::attach_as(&session, desk, how(false));
    let (mut new, _) = Watcher::attach_as(&session, desk, how(false));
    assert_eq!(p.told_answers(), [false]);

    // Credit for the old one, or its end, does nothing to the new one.
    assert!(session.reattach(desk, old.number).unwrap().is_none());
    session.detach_from(desk, old.number);
    new.pump();
    assert!(!new.closed);
    assert_eq!(p.told_answers(), [false; 0]);
    // The new one's end is the client's.
    session.detach_from(desk, new.number);
    assert_eq!(p.told_answers(), [true]);

    // One that only stopped listening is let go of by the next output.
    drop(Watcher::attach_as(&session, desk, how(false)));
    assert_eq!(p.told_answers(), [false]);
    session.resize(phone, TermSize::new(70, 20)).unwrap();
    assert_eq!(p.told_answers(), [true]);

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn a_program_that_asks_is_given_one_answer_whoever_is_attached() {
    const ASKED: &str = "what colour?";
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let session = fx.start_for(&folder, &[], TermSize::new(80, 24), None);
    let how = |phone: bool, watching: bool| Attaching {
        watching,
        phone,
        follow: Some(TerminalFollow::default()),
    };
    // Each as its terminal is: it answers what it is sent while it was last
    // told that it does.
    let mut clients: Vec<(ClientId, Watcher, bool)> = Vec::new();
    for (id, how) in [
        (1, how(true, true)),
        (2, how(true, false)),
        (3, how(false, false)),
        (4, how(false, false)),
        (5, how(true, false)),
    ] {
        let (watcher, view) = Watcher::attach_as(&session, ClientId(id), how);
        clients.push((ClientId(id), watcher, view.expect("it follows").answers));
    }
    let mut asked = 0;
    // The computers go one by one, and then the first phone.
    for leaves in [None, Some(3), Some(4), Some(2)] {
        if let Some(leaves) = leaves {
            clients.retain(|(id, ..)| id.0 != leaves);
            session.detach(ClientId(leaves));
        }
        asked += 1;
        let ask = format!("{ASKED} {asked}\r\n");
        let ask = format!("/print {}\r", hex(ask.as_bytes()));
        session
            .type_for_parent(ask.as_bytes(), Over::Anybody)
            .unwrap();
        for (id, watcher, answers) in &mut clients {
            watcher.wait_for_text(&format!("{ASKED} {asked}"));
            if let Some(told) = watcher.told_answers().last() {
                *answers = *told;
            }
            if *answers {
                // In words: a Windows pseudoconsole takes in some replies.
                session
                    .input(*id, format!("red, says {}\r", id.0).as_bytes())
                    .unwrap();
            }
        }
        session
            .type_for_parent(format!("that was {asked}\r").as_bytes(), Over::Anybody)
            .unwrap();
        let record = fx.agent.wait_for_record(session.pid(), PATIENCE, |record| {
            record
                .input
                .iter()
                .any(|line| line.contains(&format!("that was {asked}")))
        });
        let answers = record
            .input
            .iter()
            .filter(|line| line.contains("red, says"))
            .count();
        assert_eq!(answers, asked, "{:?}", record.input);
    }

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn of_two_computers_that_answer_by_themselves_the_one_typed_on_last_is_heard() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start_for(&folder, &[], size, None);
    let _a = Watcher::attach(&session, A, size);
    let _b = Watcher::attach(&session, B, size);
    let heard = || (session.takes_answers_of(A), session.takes_answers_of(B));
    assert_eq!(heard(), (true, false));
    // An answer is no typing, and one that is dropped takes no size.
    session.resize(A, TermSize::new(100, 30)).unwrap();
    session.resize(B, TermSize::new(60, 20)).unwrap();
    session.resize(A, TermSize::new(100, 30)).unwrap();
    session.input(B, b"\x1b[12;40R").unwrap();
    assert_eq!(session.size(), TermSize::new(100, 30));
    assert_eq!(heard(), (true, false));
    session.input(B, b"x").unwrap();
    assert_eq!(heard(), (false, true));
    session.detach(B);
    assert_eq!(heard(), (true, false));

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn a_client_types_through_its_latest_attachment_alone() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start_for(&folder, &[], size, None);
    let watching = Watcher::watch(&session, A);
    let typing = Watcher::attach(&session, A, size);
    session.input_from(A, watching.number, b"x").unwrap();
    assert_eq!(*session.typing().borrow(), 0);
    assert!(!session.person_typed_after(0));
    session.input_from(A, typing.number, b"x").unwrap();
    assert_eq!(*session.typing().borrow(), 1);
    session.detach_from(A, typing.number);
    session.input_from(A, watching.number, b"x").unwrap();
    assert_eq!(*session.typing().borrow(), 1);

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn what_a_phones_terminal_answers_by_itself_takes_no_size() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let session = fx.start_for(&folder, &[], TermSize::new(80, 24), None);
    let how = Attaching {
        phone: true,
        follow: Some(TerminalFollow::default()),
        ..Attaching::default()
    };
    let _phone = Watcher::attach_as(&session, B, how);
    let wide = TermSize::new(132, 50);
    let _desk = Watcher::attach(&session, A, wide);
    session.resize(A, wide).unwrap();
    // Whole, or in the pieces its credit allowed, while the size is another's.
    let asked = TermSize::new(45, 60);
    session.take_size(A, asked, &[]).unwrap();
    for pieces in [
        &[&b"\x1b[12;40R"[..]][..],
        &[b"\x1b", b"[12;40R"],
        &[b"\x1b[12;", b"4", b"0R"],
    ] {
        for piece in pieces {
            session.input(B, piece).unwrap();
            assert_eq!(session.size(), asked, "{pieces:?}");
        }
    }
    session.input(B, b"x").unwrap();
    assert_eq!(session.size(), TermSize::new(80, 24), "a key does");

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn only_a_clients_keys_mark_a_person_typed_and_a_parents_text_and_a_terminals_replies_do_not() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start(&folder, &[], size);
    let _a = Watcher::attach(&session, A, size);
    assert!(!session.person_typed_after(0));

    // A parent's text is not a person typing.
    session
        .type_for_parent(b"from the parent\r", Over::NobodyAfter(0))
        .unwrap();
    assert!(!session.person_typed_after(0));
    // Nor is what a client's terminal answers its program with.
    session.input(A, b"\x1b[12;40R\x1b[?62;4c\x1b[I").unwrap();
    assert!(!session.person_typed_after(0));
    // Nor is the key that answers its prompt for a client.
    let before = session.touched();
    assert_eq!((before.count, before.at_ms), (0, None));
    assert!(before.input_at_ms.is_some(), "the parent's text");
    assert!(session.press_untouched(b"y", before.count).unwrap());
    let pressed = session.touched();
    assert_eq!((pressed.count, pressed.at_ms), (0, None));
    assert!(pressed.input_at_ms >= before.input_at_ms);
    // The mouse is no typing, and holds back an answer meant for before it.
    session.input(A, b"\x1b[<0;10;5M").unwrap();
    assert!(!session.person_typed_after(0));
    let clicked = session.touched();
    assert_eq!(clicked.count, 1);
    assert!(clicked.at_ms.is_some());
    assert!(!session.press_untouched(b"y", before.count).unwrap());
    // A key is, until the session's turn ends.
    session.input(A, b"x").unwrap();
    assert!(session.person_typed_after(0));
    // What a parent types over nobody is held back from then on.
    assert!(!session.type_for_parent(b"y", Over::NobodyAfter(0)).unwrap());
    assert!(session.type_for_parent(b"y", Over::Anybody).unwrap());
    session.turn_ended(None);
    assert!(!session.person_typed_after(0));
    // It holds back an answer meant for what was there before it, even then.
    assert_eq!(session.touched().count, 2);
    assert!(!session.press_untouched(b"y", clicked.count).unwrap());

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn the_typing_watch_moves_for_a_persons_keys_and_never_for_what_a_terminal_sends_by_itself() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start(&folder, &[], size);
    let _a = Watcher::attach(&session, A, size);
    let mut typing = session.typing();
    typing.borrow_and_update();

    for reply in [
        &b"\x1b[I"[..],
        b"\x1b[O",
        b"\x1b[<0;12;3M",
        b"\x1b[<0;12;3m",
        b"\x1b[12;40R",
        b"\x1b[?62;4c",
        b"\x1b[0n",
        b"\x1b]11;rgb:0000/0000/0000\x07",
        b"\x1b]10;rgb:ffff/ffff/ffff\x1b\\",
    ] {
        session.input(A, reply).unwrap();
        assert!(
            !typing.has_changed().unwrap(),
            "{:?} moved the typing watch",
            String::from_utf8_lossy(reply)
        );
    }

    session.input(A, b"x").unwrap();
    assert!(typing.has_changed().unwrap(), "a key moves it");

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn a_person_typed_mark_is_spent_by_an_idle_that_began_after_the_key_however_brief_the_turn() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start(&folder, &[], size);
    let _a = Watcher::attach(&session, A, size);

    // Idle since before the key: the key has not been answered.
    session.input(A, b"x").unwrap();
    session.rested_since(1);
    assert!(session.person_typed_after(0));
    // Idle since after it: a turn began and ended since, though no pass saw
    // the session working.
    session.rested_since(u64::MAX);
    assert!(!session.person_typed_after(0));
    // Nothing typed, nothing to spend.
    assert!(!session.rested_since(u64::MAX));
    assert!(!session.person_typed_after(0));

    // What was typed is nothing to a message sent after it, and holds back
    // one sent before.
    session.input(A, b"x").unwrap();
    assert!(session.person_typed_after(1));
    assert!(!session.type_for_parent(b"y", Over::NobodyAfter(1)).unwrap());
    assert!(!session.person_typed_after(u64::MAX));
    assert!(
        session
            .type_for_parent(b"y", Over::NobodyAfter(u64::MAX))
            .unwrap()
    );
    assert!(session.person_typed_after(0), "it is not spent by that");

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn the_turn_a_parents_message_gave_is_spent_by_its_end_or_by_an_idle_that_began_after_it() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start(&folder, &[], size);
    assert!(!session.given_a_turn());

    // An idle that began before the message: its turn has not ended.
    session.give_a_turn();
    assert!(!session.rested_since(1));
    assert!(session.given_a_turn());
    // One that began after it has, though no pass saw the session working.
    assert!(session.rested_since(u64::MAX));
    assert!(!session.given_a_turn());
    // A turn seen to end spends it too, and says so once.
    // But not the end of the turn before it, seen only after it was entered.
    session.give_a_turn();
    assert!(!session.turn_ended(Some(1)));
    assert!(session.given_a_turn());
    assert!(session.turn_ended(Some(u64::MAX)));
    assert!(!session.given_a_turn());
    session.give_a_turn();
    assert!(session.turn_ended(None));
    assert!(!session.turn_ended(None));
    // Neither is a person typing.
    assert!(!session.person_typed_after(0));
    // A lapse takes it as over, once, and never a later message's.
    let first = session.give_a_turn();
    assert!(session.lapse_given_turn(first));
    assert!(!session.given_a_turn());
    assert!(!session.lapse_given_turn(first));
    let first = session.give_a_turn();
    let mut later = session.give_a_turn();
    while later == first {
        later = session.give_a_turn();
    }
    assert!(!session.lapse_given_turn(first));
    assert!(session.given_a_turn());
    assert!(session.lapse_given_turn(later));

    session.end_now().unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
}

#[test]
fn s18_when_the_program_exits_clients_get_its_code_its_row_records_it_and_its_pty_and_screen_go() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start(&folder, &[], size);
    let mut a = Watcher::attach(&session, A, size);
    let mut b = Watcher::attach(&session, B, size);
    assert_eq!(fx.row(session.id()).status, "running");

    session.input(A, b"/exit 7\r").unwrap();
    for watcher in [&mut a, &mut b] {
        watcher.wait_for("the exit", |w| w.closed);
        assert_eq!(
            watcher.events.last(),
            Some(&SessionOutput::Exited(SessionExit {
                code: 7,
                signal: None
            })),
            "the exit is the last thing a client is sent"
        );
        assert_eq!(watcher.exit().map(|exit| exit.code), Some(7));
    }

    let row = fx.row(session.id());
    assert_eq!(row.status, "exited");
    assert_eq!(row.exit_code, Some(7));
    assert!(row.ended_at.is_some(), "{row:?}");
    assert!(row.duration_ms.is_some_and(|ms| ms >= 0), "{row:?}");

    assert!(session.released(), "the pty and the screen were kept");
    assert_eq!(session.exit().map(|exit| exit.code), Some(7));
    assert!(fx.host.get(session.id()).is_none());
    assert!(fx.host.list().is_empty());
    // Gone from the list before the exit is recorded, which is when the
    // clients hear of it: a client told of an exit that lists again never
    // finds the session still running.
    assert_eq!(
        *fx.ledger.listed_at_exit.lock().unwrap(),
        [(session.id(), false)]
    );
    assert!(session.attach(A, size).is_err());
    assert!(session.input(A, b"x").is_err());
    assert_eq!(Native.is_alive(session.pid()), Knowable::Known(false));
}

#[test]
fn ending_a_session_now_ends_its_whole_process_tree() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let session = fx.start(&folder, &["--fake-child"], TermSize::new(80, 24));
    let record = fx.agent.wait_for_record(session.pid(), PATIENCE, |record| {
        !record.children.is_empty()
    });
    let child = record.children[0];
    assert_eq!(Native.is_alive(child), Knowable::Known(true));

    session.end_now().unwrap();
    assert!(
        session.wait_exit(PATIENCE).is_some(),
        "the session did not end"
    );
    wait_until("the agent's child to end", || {
        Native.is_alive(child) == Knowable::Known(false)
    });
    let row = fx.row(session.id());
    assert_eq!(row.status, "exited");
}

#[test]
fn closing_a_session_ends_its_program_and_children_within_the_grace() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let session = fx.start(&folder, &["--fake-child"], TermSize::new(80, 24));
    let record = fx.agent.wait_for_record(session.pid(), PATIENCE, |record| {
        !record.children.is_empty()
    });
    let child = record.children[0];

    // The agent takes the polite ending; what follows when one does not is
    // stepped below, rather than waited out.
    session.close();
    assert!(
        session.wait_exit(PATIENCE).is_some(),
        "the session did not end"
    );
    wait_until("the agent's child to end", || {
        Native.is_alive(child) == Knowable::Known(false)
    });
}

#[test]
fn a_session_floti_ends_for_a_reason_ends_on_it_before_its_clients_hear_the_end() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start(&folder, &[], size);
    let mut watcher = Watcher::attach(&session, A, size);
    session.close_saying("Floti ended this session.".into());
    watcher.wait_for("the exit", |w| w.closed);
    assert!(watcher.has("\r\nFloti ended this session.\r\n"));
    assert!(matches!(
        watcher.events.last(),
        Some(SessionOutput::Exited(_))
    ));
}

#[test]
fn a_closed_session_still_running_after_the_grace_is_ended_outright() {
    let mut waited = None;
    let mut forced = false;
    end_after_grace(
        |grace| {
            waited = Some(grace);
            false
        },
        || forced = true,
    );
    assert_eq!(waited, Some(GRACE));
    assert!(forced);
}

#[test]
fn a_closed_session_that_ends_within_the_grace_is_not_ended_outright() {
    let mut forced = false;
    end_after_grace(|_| true, || forced = true);
    assert!(!forced);
}

#[test]
fn a_session_outlives_its_clients() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let size = TermSize::new(80, 24);
    let session = fx.start(&folder, &[], size);
    let a = Watcher::attach(&session, A, size);
    session.detach(A);
    drop(a);
    session.input(A, b"still here\r").unwrap();
    fx.agent.wait_for_record(session.pid(), PATIENCE, |record| {
        record.input.iter().any(|line| line == "still here")
    });
    let shows = |text: &str| {
        let redraw = session.with_screen(Screen::redraw).unwrap_or_default();
        redraw
            .windows(text.len())
            .any(|window| window == text.as_bytes())
    };
    wait_until("the answer on the session's screen", || {
        shows("echo: still here")
    });
    assert!(session.exit().is_none());
    assert_eq!(fx.host.list().len(), 1);

    let mut b = Watcher::attach(&session, B, size);
    assert!(
        b.redraw
            .windows(16)
            .any(|window| window == b"echo: still here"),
        "a client attaching later is sent the screen with what was typed while none was"
    );
    session.end_now().unwrap();
    b.wait_for("the exit", |w| w.exit().is_some());
}

// ---------------------------------------------------------------------------
// What a program reports about itself (OSC 7501)
// ---------------------------------------------------------------------------

fn b64(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}

/// Whether `bytes` hold `part` as one unbroken run.
fn holds(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

#[test]
fn a_programs_reports_are_kept_as_sent_and_every_byte_reaches_the_clients_untouched() {
    let fx = Fixture::new();
    let folder = fx.dirs.folder("project");
    let trigger = fx.dirs.folder("trigger").join("second half");
    let size = TermSize::new(120, 30);
    let changes = Arc::new(Mutex::new(0_u32));
    let counted = Arc::clone(&changes);
    fx.host
        .on_status_change(move || *counted.lock().unwrap() += 1);

    // One report written in two writes: the first half at start, the rest
    // once the trigger file is there.
    let report = b"\x1b]7501;state=working:app=build:progress=40\x1b\\";
    let (first, second) = report.split_at(17);
    let print_first = format!("--fake-print={}", hex(first));
    let print_on = format!("--fake-print-on={}", trigger.display());
    let launch_folder = LaunchFolder::create(&fx.dirs.data).expect("create a launch folder");
    let backend = fx.agent.backend([print_first.as_str(), print_on.as_str()]);
    let spec = backend
        .launch(
            &LaunchRequest {
                folder: folder.clone(),
                ..LaunchRequest::default()
            },
            &launch_folder,
        )
        .unwrap()
        .spec;
    let (session, attachment) = fx
        .host
        .start_attached(
            StartSession {
                spec,
                name: "reports".into(),
                size,
                client: Some(A),
                conversation_id: None,
                backend: backend.id().clone(),
                origin: Default::default(),
                opened_by: None,
                opened_as: None,
            },
            A,
        )
        .expect("start the session");
    let mut client = Watcher {
        number: 0,
        redraw: attachment.redraw,
        output: attachment.output,
        data: Vec::new(),
        events: Vec::new(),
        closed: false,
    };
    assert_eq!(session.reported_status(), None);
    let partial = trigger.with_extension("partial");
    std::fs::write(&partial, hex(second)).unwrap();
    std::fs::rename(&partial, &trigger).unwrap();
    wait_until("the split report", || session.reported_status().is_some());
    let kept = session.reported_status().unwrap();
    assert_eq!(kept.report.state, ReportState::Working);
    assert_eq!(kept.report.app, "build");
    assert_eq!(kept.report.progress, Some(40));

    // Screen text that looks like a status, a report with a state the
    // protocol does not have, a malformed one, a child's, and then the
    // latest root report, with a message longer than is kept.
    let long = "m".repeat(MAX_MESSAGE_CHARS + 40);
    let error = format!(
        "\x1b]7501;state=error:kind=permission:msg={}\x07",
        b64(&long)
    );
    let noise: [&[u8]; 4] = [
        b"working | Waiting for permission | error | ",
        b"\x1b]7501;state=sleeping\x1b\\",
        b"\x1b]7501;state=idle:broken\x07",
        b"\x1b]7501;state=idle:id=child/1\x07",
    ];
    for bytes in noise {
        session
            .input(A, format!("/print {}\r", hex(bytes)).as_bytes())
            .unwrap();
    }
    settle(&session, &mut [&mut client]);
    assert_eq!(
        session.reported_status().map(|kept| kept.report.state),
        Some(ReportState::Working),
        "screen text, an unknown state, a malformed report and a child's change nothing"
    );
    session
        .input(A, format!("/print {}\r", hex(error.as_bytes())).as_bytes())
        .unwrap();
    wait_until("the error", || {
        session
            .reported_status()
            .is_some_and(|kept| kept.report.state == ReportState::Error)
    });
    let kept = session.reported_status().unwrap();
    assert_eq!(
        kept.report.kind,
        Some(BlockedKind::Permission),
        "as the program sent it"
    );
    assert_eq!(kept.report.message, "m".repeat(MAX_MESSAGE_CHARS));
    assert_eq!(kept.report.app, "", "the latest report's alone");

    let clear = b"\x1b]7501;state=clear\x1b\\";
    session
        .input(A, format!("/print {}\r", hex(clear)).as_bytes())
        .unwrap();
    wait_until("the clear", || session.reported_status().is_none());
    // A change is told after its status can be read.
    wait_until("each change to be told", || *changes.lock().unwrap() >= 3);

    // Every report reached the client as the program wrote it. Plain text
    // is left out: a Windows pseudoconsole draws text again its own way,
    // before the host reads anything.
    client.wait_for("the clear", |client| holds(&client.data, clear));
    assert!(
        holds(&client.data, report),
        "the split report, whole and in order"
    );
    assert!(holds(&client.data, error.as_bytes()));
    for bytes in noise.into_iter().skip(1) {
        assert!(
            holds(&client.data, bytes),
            "{:?}",
            String::from_utf8_lossy(bytes)
        );
    }

    // Output is read on one thread, so once something printed now has
    // arrived, everything told for the reports above has been told. The
    // earlier barrier's text is dropped so that it does not answer this one.
    client.data.clear();
    settle(&session, &mut [&mut client]);
    let told = *changes.lock().unwrap();
    assert_eq!(told, 3, "only the changes were told");

    session
        .input(A, format!("/print {}\r", hex(error.as_bytes())).as_bytes())
        .unwrap();
    wait_until("the error again", || session.reported_status().is_some());
    session.input(A, b"/exit 0\r").unwrap();
    assert!(session.wait_exit(PATIENCE).is_some());
    assert_eq!(session.reported_status(), None, "it goes with the program");
}
