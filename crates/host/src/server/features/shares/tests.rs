//! What is shared and when, stepped look by look on ports, answers and a
//! sharer made here; and what a real server on loopback is taken for.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use floti_protocol::channels::sessions::{SessionPort, SessionResources};
use floti_protocol::channels::shares::{
    ShareAsker, SharePhase, ShareScope, ShareSource, SharesState,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::book::Book;
use super::page::{self, Answer};
use super::stopped::Stopped;
use super::{Ask, Checked, Held, NotShared, ShareLink, Sharer, Shown, link_in, lock};
use crate::testkit::TestDirs;

const NAME: &str = "computer.example.ts.net";

// ---------------------------------------------------------------------------
// The world a book is kept in
// ---------------------------------------------------------------------------

struct World {
    /// Where what is stopped is kept.
    dirs: TestDirs,
    checked: Mutex<Option<Checked>>,
    checks: Mutex<u32>,
    /// What is shared now, by its address's port.
    shared: Arc<Mutex<BTreeMap<u16, SocketAddr>>>,
    /// What the next shares come to, instead of being shared.
    refuses: Mutex<Vec<NotShared>>,
    /// Ports something else on the computer listens on.
    busy: Mutex<BTreeSet<u16>>,
    ports: Mutex<Vec<SessionResources>>,
    passes: Mutex<u32>,
    answers: Mutex<BTreeMap<u16, Answer>>,
    asked: Mutex<Vec<(u16, String)>>,
    /// Every state clients were told.
    told: Mutex<Vec<SharesState>>,
    /// The command behind each share has ended by itself.
    broken: Arc<AtomicBool>,
}

struct Share {
    port: u16,
    shared: Arc<Mutex<BTreeMap<u16, SocketAddr>>>,
    broken: Arc<AtomicBool>,
}

impl Held for Share {
    fn alive(&mut self) -> bool {
        !self.broken.load(Ordering::SeqCst)
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        lock(&self.shared).remove(&self.port);
    }
}

impl Sharer for World {
    fn check(&self, ours: &[u16]) -> Checked {
        *lock(&self.checks) += 1;
        assert_eq!(ours, lock(&self.shared).keys().copied().collect::<Vec<_>>());
        lock(&self.checked).clone().unwrap_or_else(|| ready(&[]))
    }

    fn share(&self, port: u16, target: SocketAddr) -> Result<Box<dyn Held>, NotShared> {
        if let Some(why) = lock(&self.refuses).pop() {
            return Err(why);
        }
        let before = lock(&self.shared).insert(port, target);
        assert_eq!(before, None, "port {port} was already shared");
        Ok(Box::new(Share {
            port,
            shared: Arc::clone(&self.shared),
            broken: Arc::clone(&self.broken),
        }))
    }

    fn free(&self, port: u16) -> bool {
        !lock(&self.busy).contains(&port)
    }
}

fn ready(taken: &[u16]) -> Checked {
    Checked::Ready {
        name: NAME.to_owned(),
        taken: taken.to_vec(),
    }
}

fn book(world: &Arc<World>) -> (Book, Arc<Shown>) {
    let telling = Arc::clone(world);
    let shown = Arc::new(Shown {
        state: Mutex::default(),
        name: Mutex::default(),
        told: Box::new(move |state| lock(&telling.told).push(state.clone())),
    });
    let (ports, answers) = (Arc::clone(world), Arc::clone(world));
    let book = Book::new(
        Arc::clone(world) as Arc<dyn Sharer>,
        Box::new(move || {
            *lock(&ports.passes) += 1;
            let seen = lock(&ports.ports).clone();
            Box::pin(async move { seen })
        }),
        Box::new(move |target, host| {
            lock(&answers.asked).push((target.port(), host));
            let answer = lock(&answers.answers)
                .get(&target.port())
                .copied()
                .unwrap_or(Answer::Page);
            Box::pin(async move { answer })
        }),
        Stopped::load(world.dirs.data.join(super::stopped::FILE)),
        Arc::clone(&shown),
    );
    (book, shown)
}

/// Session `id` with a server on each `(port, pid, address)`.
fn session(id: u64, servers: &[(u16, u32, &str)]) -> SessionResources {
    SessionResources {
        id,
        root_pid: 1,
        processes: Some(Vec::new()),
        root_seen: true,
        ports: Some(
            servers
                .iter()
                .map(|(port, pid, address)| SessionPort {
                    port: *port,
                    pid: *pid,
                    process: "node".into(),
                    addresses: vec![(*address).to_owned()],
                })
                .collect(),
        ),
        opaque: 0,
        at_ms: 0,
    }
}

impl World {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            dirs: TestDirs::new(),
            checked: Mutex::default(),
            checks: Mutex::default(),
            shared: Arc::default(),
            refuses: Mutex::default(),
            busy: Mutex::default(),
            ports: Mutex::default(),
            passes: Mutex::default(),
            answers: Mutex::default(),
            asked: Mutex::default(),
            told: Mutex::default(),
            broken: Arc::default(),
        })
    }

    fn serve(&self, sessions: Vec<SessionResources>) {
        *lock(&self.ports) = sessions;
    }

    fn answer(&self, port: u16, answer: Answer) {
        lock(&self.answers).insert(port, answer);
    }

    fn shared(&self) -> Vec<(u16, String)> {
        lock(&self.shared)
            .iter()
            .map(|(port, target)| (*port, target.to_string()))
            .collect()
    }

    fn times_asked(&self, port: u16) -> usize {
        lock(&self.asked)
            .iter()
            .filter(|(on, _)| *on == port)
            .count()
    }
}

/// Each share clients see: its session, port, phase and address.
fn seen(shown: &Shown) -> Vec<(u64, u16, SharePhase, Option<String>)> {
    lock(&shown.state)
        .shares
        .iter()
        .map(|share| {
            assert_eq!(share.scope, ShareScope::Tailnet);
            let ShareSource::SessionPort { session, port } = share.source;
            (session, port, share.phase, share.address.clone())
        })
        .collect()
}

fn at(port: u16) -> Option<String> {
    Some(format!("https://{NAME}:{port}"))
}

// ---------------------------------------------------------------------------
// The book
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_page_is_shared_until_its_server_ends_and_is_asked_once() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "::1")])]);
    for _ in 0..4 {
        book.look().await;
    }
    assert_eq!(world.shared(), [(5173, "[::1]:5173".to_owned())]);
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Shared, at(5173))]);
    assert_eq!(
        *lock(&world.asked),
        [(5173, format!("{NAME}:5173"))],
        "asked once, as a visitor would"
    );
    // On its way it was said to be.
    let phases: Vec<Option<SharePhase>> = lock(&world.told)
        .iter()
        .map(|state| state.shares.first().map(|share| share.phase))
        .collect();
    assert_eq!(
        phases,
        [Some(SharePhase::Starting), Some(SharePhase::Shared)]
    );

    // Another server took the port: what is known of the first says nothing
    // of it.
    world.answer(5173, Answer::Other);
    world.serve(vec![session(3, &[(5173, 41, "::1")])]);
    book.look().await;
    assert_eq!(world.shared(), []);
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Private, None)]);

    world.serve(vec![session(3, &[])]);
    book.look().await;
    assert_eq!(seen(&shown), []);
}

#[tokio::test]
async fn ports_that_could_not_be_read_end_nothing_and_a_session_that_ended_ends_its_shares() {
    let world = World::new();
    let (mut book, _) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    book.look().await;
    world.serve(vec![SessionResources {
        ports: None,
        ..session(3, &[])
    }]);
    book.look().await;
    assert_eq!(world.shared().len(), 1);
    world.serve(Vec::new());
    book.look().await;
    assert_eq!(world.shared(), []);
}

#[tokio::test]
async fn a_server_past_loopback_gets_another_port_as_its_own_is_open_to_the_tailnet_already() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    lock(&world.busy).insert(13000);
    world.serve(vec![
        session(3, &[(3000, 40, "0.0.0.0"), (60000, 41, "::")]),
        // The same port on another loopback address.
        session(4, &[(8000, 50, "127.0.0.1")]),
        session(5, &[(8000, 60, "::1")]),
    ]);
    book.look().await;
    assert_eq!(
        seen(&shown),
        [
            (3, 3000, SharePhase::Shared, at(13001)),
            (3, 60000, SharePhase::Shared, at(14464)),
            (4, 8000, SharePhase::Shared, at(8000)),
            (5, 8000, SharePhase::Shared, at(18000)),
        ]
    );
    assert_eq!(world.shared()[1], (13001, "127.0.0.1:3000".to_owned()));
}

fn ask(sessions: &[u64], port: u16, share: Option<ShareAsker>) -> Ask {
    Ask {
        sessions: sessions.to_vec(),
        port,
        share,
    }
}

const AGENT: Option<ShareAsker> = Some(ShareAsker::Agent);
const USER: Option<ShareAsker> = Some(ShareAsker::User);

#[tokio::test]
async fn a_server_that_is_no_page_is_shared_while_somebody_asks_and_a_debugger_never() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.answer(8080, Answer::Other);
    world.answer(9222, Answer::Page);
    world.answer(9229, Answer::Debugger);
    world.serve(vec![
        session(3, &[(8080, 40, "127.0.0.1"), (9229, 41, "127.0.0.1")]),
        session(4, &[(9222, 50, "127.0.0.1")]),
    ]);
    for _ in 0..3 {
        book.look().await;
    }
    let by_itself = [
        (3, 8080, SharePhase::Private, None),
        (3, 9229, SharePhase::Debugger, None),
        (4, 9222, SharePhase::Shared, at(9222)),
    ];
    assert_eq!(seen(&shown), by_itself);

    for by in [USER, AGENT] {
        let refused = book.ask(&ask(&[3], 9229, by)).await.unwrap_err();
        assert!(refused.contains("a debugger's"), "{refused}");
    }
    // Another session's, and one nothing listens on.
    for (sessions, port) in [(&[3][..], 9222), (&[3, 4], 1234)] {
        let refused = book.ask(&ask(sessions, port, AGENT)).await.unwrap_err();
        assert!(
            refused.contains(&format!("listens on port {port}")),
            "{refused}"
        );
    }
    assert_eq!(seen(&shown), by_itself);

    book.ask(&ask(&[4, 3], 8080, AGENT)).await.unwrap();
    assert_eq!(seen(&shown)[0], (3, 8080, SharePhase::Shared, at(8080)));
    assert_eq!(lock(&shown.state).shares[0].asked_by, AGENT);
    book.ask(&ask(&[3], 8080, None)).await.unwrap();
    assert_eq!(seen(&shown), by_itself);

    // An ask lasts as long as its server: the next on the port is another.
    book.ask(&ask(&[3], 8080, USER)).await.unwrap();
    world.answer(8080, Answer::Debugger);
    world.serve(vec![session(3, &[(8080, 77, "127.0.0.1")])]);
    book.look().await;
    assert_eq!(seen(&shown), [(3, 8080, SharePhase::Debugger, None)]);
    assert_eq!(world.shared(), []);
}

#[tokio::test]
async fn a_stopped_page_stays_so_past_its_servers_restart_until_it_is_asked_for() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    book.ask(&ask(&[3], 5173, None)).await.unwrap();
    let stopped = [(3, 5173, SharePhase::Stopped, None)];
    assert_eq!(seen(&shown), stopped);
    world.serve(vec![session(3, &[])]);
    book.look().await;
    world.serve(vec![session(3, &[(5173, 41, "127.0.0.1")])]);
    book.look().await;
    assert_eq!(seen(&shown), stopped);
    assert_eq!(world.shared(), []);

    // Past the host's own restart, and sharing being switched off, too.
    drop(book);
    let (mut book, shown) = self::book(&world);
    book.close().await;
    book.look().await;
    assert_eq!(seen(&shown), stopped);
    book.ask(&ask(&[3], 5173, USER)).await.unwrap();
    let shared = [(3, 5173, SharePhase::Shared, at(5173))];
    assert_eq!(seen(&shown), shared);

    // It goes with its session.
    book.ask(&ask(&[3], 5173, None)).await.unwrap();
    world.serve(Vec::new());
    book.look().await;
    world.serve(vec![session(3, &[(5173, 42, "127.0.0.1")])]);
    book.look().await;
    assert_eq!(seen(&shown), shared);
}

#[tokio::test]
async fn one_that_refuses_the_name_is_not_shared_and_is_asked_again_when_asked_for() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.answer(8080, Answer::Refuses);
    world.serve(vec![session(3, &[(8080, 40, "127.0.0.1")])]);
    book.ask(&ask(&[3], 8080, AGENT)).await.unwrap();
    assert_eq!(seen(&shown), [(3, 8080, SharePhase::Refused, None)]);
    world.answer(8080, Answer::Page);
    book.ask(&ask(&[3], 8080, AGENT)).await.unwrap();
    assert_eq!(seen(&shown), [(3, 8080, SharePhase::Shared, at(8080))]);
}

#[tokio::test]
async fn a_slow_server_asked_for_is_shared_after_its_tries_unless_it_may_be_a_debugger() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.answer(7000, Answer::NotYet);
    world.answer(8000, Answer::Silent);
    world.serve(vec![session(
        3,
        &[(7000, 40, "127.0.0.1"), (8000, 41, "127.0.0.1")],
    )]);
    for port in [7000, 8000] {
        book.ask(&ask(&[3], port, AGENT)).await.unwrap();
    }
    assert!(
        seen(&shown)
            .iter()
            .all(|share| share.2 == SharePhase::Starting)
    );
    for _ in 0..20 {
        book.look().await;
    }
    assert_eq!(
        seen(&shown),
        [
            (3, 7000, SharePhase::Shared, at(7000)),
            (3, 8000, SharePhase::Private, None)
        ]
    );
}

#[tokio::test]
async fn a_server_that_does_not_answer_yet_is_asked_three_times_ever_further_apart() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.answer(5173, Answer::NotYet);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    let mut asked = Vec::new();
    for look in 0..40 {
        let before = world.times_asked(5173);
        book.look().await;
        if world.times_asked(5173) > before {
            asked.push(look);
        }
    }
    assert_eq!(asked, [0, 3, 8]);
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Private, None)]);
}

#[tokio::test]
async fn a_port_the_user_shares_themselves_is_left_to_them() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    *lock(&world.checked) = Some(ready(&[5173, 13000]));
    world.serve(vec![session(
        3,
        &[(3000, 41, "0.0.0.0"), (5173, 40, "127.0.0.1")],
    )]);
    book.look().await;
    assert_eq!(seen(&shown), [(3, 3000, SharePhase::Shared, at(13001))]);

    let refused = book.ask(&ask(&[3], 5173, AGENT)).await.unwrap_err();
    assert!(refused.contains("shared outside Floti"), "{refused}");

    // They take the port of ours later: ours goes, and another is found.
    *lock(&world.checked) = Some(ready(&[13001]));
    for _ in 0..20 {
        book.look().await;
    }
    assert_eq!(
        seen(&shown),
        [
            (3, 3000, SharePhase::Shared, at(13000)),
            (3, 5173, SharePhase::Shared, at(5173))
        ]
    );
}

#[tokio::test]
async fn why_it_can_share_nothing_is_said_and_it_shares_again_once_that_is_put_right() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    book.look().await;
    assert_eq!(world.shared().len(), 1);

    *lock(&world.checked) = Some(Checked::Cannot("It is off.".into()));
    for _ in 0..20 {
        book.look().await;
    }
    assert_eq!(world.shared(), []);
    assert_eq!(lock(&shown.state).problem.as_deref(), Some("It is off."));
    assert_eq!(seen(&shown), []);
    assert_eq!(*lock(&shown.name), None, "sessions are told no name");

    // Allowed to look but not to share: one problem, said once, however often
    // it is tried.
    *lock(&world.checked) = Some(ready(&[]));
    *lock(&world.refuses) = vec![NotShared::Nothing("Not allowed.".into()); 3];
    lock(&world.told).clear();
    for _ in 0..12 {
        book.look().await;
    }
    let told: Vec<Option<String>> = lock(&world.told)
        .iter()
        .map(|state| state.problem.clone())
        .collect();
    assert_eq!(told, [Some("Not allowed.".to_owned())]);

    lock(&world.refuses).clear();
    for _ in 0..7 {
        book.look().await;
    }
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Shared, at(5173))]);
    assert_eq!(world.times_asked(5173), 1);
}

#[tokio::test]
async fn one_that_failed_is_tried_again_and_one_that_broke_is_shared_again() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    *lock(&world.refuses) = vec![NotShared::This("no".into())];
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    book.look().await;
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Failed, None)]);
    for _ in 0..16 {
        book.look().await;
    }
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Shared, at(5173))]);

    world.broken.store(true, Ordering::SeqCst);
    book.look().await;
    // The command that broke is gone, and another shares it.
    assert_eq!(world.shared().len(), 1);
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Shared, at(5173))]);
}

#[tokio::test]
async fn closed_it_shares_nothing_says_it_is_off_and_forgets_what_was_asked_of_it() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    book.look().await;
    assert_eq!(lock(&shown.name).as_deref(), Some(NAME));
    let (passes, checks) = (*lock(&world.passes), *lock(&world.checks));
    book.close().await;
    assert_eq!(world.shared(), []);
    assert_eq!(*lock(&shown.state), SharesState::default());
    assert_eq!(*lock(&shown.name), None);
    assert_eq!(
        (*lock(&world.passes), *lock(&world.checks)),
        (passes, checks)
    );
}

#[test]
fn an_agent_is_told_of_a_port_only_in_the_sessions_it_may_ask_about() {
    let share =
        |session, port, phase, address: Option<&str>| floti_protocol::channels::shares::Share {
            source: ShareSource::SessionPort { session, port },
            scope: ShareScope::Tailnet,
            phase,
            address: address.map(str::to_owned),
            asked_by: None,
        };
    let state = SharesState {
        on: true,
        problem: None,
        shares: vec![
            share(3, 5173, SharePhase::Shared, Some("https://a:5173")),
            share(4, 9229, SharePhase::Private, None),
        ],
    };
    assert_eq!(
        link_in(&state, &[2, 3], 5173),
        ShareLink::Known(SharePhase::Shared, Some("https://a:5173".into()))
    );
    assert_eq!(link_in(&state, &[4], 5173), ShareLink::Unknown);
    assert_eq!(
        link_in(&state, &[4], 9229),
        ShareLink::Known(SharePhase::Private, None)
    );
    assert_eq!(link_in(&SharesState::default(), &[3], 5173), ShareLink::Off);
    let problem = SharesState {
        problem: Some("It is off.".into()),
        ..state
    };
    assert_eq!(
        link_in(&problem, &[3], 5173),
        ShareLink::Problem("It is off.".into())
    );
}

// ---------------------------------------------------------------------------
// What a server answers
// ---------------------------------------------------------------------------

/// A server on loopback that answers each request, by its path and whether it
/// came under this computer's name, with what `answer` says, whole. What it
/// was asked is kept.
async fn server(
    answer: impl Fn(&str, bool) -> String + Send + Sync + 'static,
) -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&asked);
    let answer = Arc::new(answer);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let (answer, kept) = (Arc::clone(&answer), Arc::clone(&kept));
            tokio::spawn(async move {
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    if socket.read_buf(&mut request).await.unwrap_or(0) == 0 {
                        return;
                    }
                }
                let request = String::from_utf8_lossy(&request).to_lowercase();
                let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                lock(&kept).push(path.clone());
                let said = answer(&path, request.contains(NAME));
                let _ = socket.write_all(said.as_bytes()).await;
            });
        }
    });
    (at, asked)
}

fn http(status: &str, kind: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

const HTML: &str = "text/html; charset=utf-8";

async fn what(at: SocketAddr) -> Answer {
    page::ask(at, format!("{NAME}:{}", at.port())).await
}

#[tokio::test]
async fn a_page_answers_with_html_also_behind_a_redirect_of_its_own() {
    let (at, asked) = server(|path, _| match path {
        "/" => "HTTP/1.1 307 Go\r\nlocation: /app?a=1\r\ncontent-length: 0\r\n\r\n".into(),
        "/app?a=1" => http("200 OK", HTML, "<p>hello"),
        // As a single-page app answers every path.
        _ => http("200 OK", HTML, "<p>hello"),
    })
    .await;
    assert_eq!(what(at).await, Answer::Page);
    assert_eq!(*lock(&asked), ["/json/version", "/", "/app?a=1"]);

    let (away, asked) = server(|_, _| {
        "HTTP/1.1 302 Go\r\nlocation: https://example.com/\r\ncontent-length: 0\r\n\r\n".into()
    })
    .await;
    assert_eq!(what(away).await, Answer::Other);
    assert_eq!(*lock(&asked), ["/json/version", "/", "/"]);
}

#[tokio::test]
async fn debuggers_are_told_apart_and_apis_and_databases_are_no_page() {
    // A Node inspector.
    let (inspector, _) = server(|path, _| match path {
        "/json/version" => http(
            "200 OK",
            "application/json; charset=UTF-8",
            r#"{ "Browser": "node.js/v24.11.1", "Protocol-Version": "1.1" }"#,
        ),
        _ => http("400 Bad Request", HTML, "WebSockets request was expected"),
    })
    .await;
    assert_eq!(what(inspector).await, Answer::Debugger);

    // A browser's remote debugging, which refuses a name and answers localhost
    // with an empty page.
    let debugging = |path: &str, by_name: bool| match (by_name, path) {
        (true, _) => http(
            "500 Internal Server Error",
            "text/html",
            "Host header is specified and is not an IP address or localhost.",
        ),
        (false, "/json/version") => http(
            "200 OK",
            "application/json; charset=UTF-8",
            r#"{ "Browser": "Chrome/1", "webSocketDebuggerUrl": "ws://localhost/x" }"#,
        ),
        (false, _) => http("200 OK", HTML, ""),
    };
    let (browser, _) = server(debugging).await;
    assert_eq!(what(browser).await, Answer::Debugger);
    // And one told to take any name.
    let (open, _) = server(move |path, _| debugging(path, false)).await;
    assert_eq!(what(open).await, Answer::Debugger);

    let (api, _) = server(|_, _| http("200 OK", "application/json", "{}")).await;
    assert_eq!(what(api).await, Answer::Other);
    let (missing, _) = server(|_, _| http("404 Not Found", HTML, "Cannot GET /")).await;
    assert_eq!(what(missing).await, Answer::Other);
    // One that speaks something else.
    let (database, asked) = server(|_, _| "-ERR unknown command\r\n".into()).await;
    assert_eq!(what(database).await, Answer::Other);
    assert_eq!(asked.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_page_that_takes_no_other_name_refuses_and_one_in_trouble_is_not_yet() {
    let (vite, _) = server(|_, by_name| {
        if by_name {
            http("403 Forbidden", "text/plain", "Blocked request.")
        } else {
            http("200 OK", HTML, "<p>hello")
        }
    })
    .await;
    assert_eq!(what(vite).await, Answer::Refuses);
    let (api, _) = server(|_, by_name| {
        let status = if by_name { "403 Forbidden" } else { "200 OK" };
        http(status, "application/json", "{}")
    })
    .await;
    assert_eq!(what(api).await, Answer::Refuses);
    let (building, _) = server(|_, _| http("503 Later", HTML, "building")).await;
    assert_eq!(what(building).await, Answer::NotYet);
}
