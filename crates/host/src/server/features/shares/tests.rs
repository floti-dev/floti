//! What is shared and when, stepped look by look on ports, answers and a
//! sharer made here; and what a real server on loopback is taken for.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use floti_protocol::channels::sessions::{SessionPort, SessionResources};
use floti_protocol::channels::shares::{
    PublicLink, ShareAsker, SharePhase, ShareScope, ShareSource, SharesState,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Notify, broadcast, watch};
use tokio_rustls::TlsAcceptor;

use super::book::Book;
use super::page::{self, Answer, Found};
use super::pages::Pages;
use super::stopped::Stopped;
use super::{
    ArtifactAsk, Ask, Checked, Did, Held, Later, LinkWish, NotShared, PublicPorts, Reach,
    ShareLink, ShareOf, Sharer, Shares, Shown, Target, Want, link_in, lock,
};
use crate::platform::process_table::PortRow;
use crate::server::features::artifacts::{ArtifactLink, Door};
use crate::server::features::resources::Pass;
use crate::server::records::ExitNotice;
use crate::testkit::{TestDirs, tls_config};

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
    shared: Arc<Mutex<BTreeMap<u16, Target>>>,
    /// Which of them anybody can open.
    public: Mutex<BTreeSet<u16>>,
    /// How many shares were started.
    started: Mutex<u32>,
    /// What the next shares come to, instead of being shared.
    refuses: Mutex<Vec<NotShared>>,
    /// While set, the next start, or question of public links, waits until
    /// this closes.
    gate: Mutex<Option<mpsc::Receiver<()>>>,
    /// Told when a start waits.
    waits: Notify,
    /// A start that waits is past asking whether it is still wanted.
    too_late: AtomicBool,
    /// Nothing that is started comes to be listed.
    unlisted: AtomicBool,
    /// What programs of no session listen on.
    others: Mutex<Vec<PortRow>>,
    /// A pass does not end.
    stuck: AtomicBool,
    ports: Mutex<Vec<SessionResources>>,
    passes: Mutex<u32>,
    answers: Mutex<BTreeMap<u16, Answer>>,
    /// Ports whose servers speak TLS.
    secure: Mutex<BTreeSet<u16>>,
    asked: Mutex<Vec<(u16, String)>>,
    /// Every state clients were told.
    told: Mutex<Vec<SharesState>>,
    /// The command behind each share has ended by itself.
    broken: Arc<AtomicBool>,
    /// The artifacts' links, kept as a host keeps them.
    links: Mutex<Vec<ArtifactLink>>,
    links_moved: watch::Sender<()>,
    /// No link can be taken away.
    stuck_links: AtomicBool,
    /// Links made ever, for the next one's id.
    made: AtomicU64,
}

/// Every artifact but `none` is there, and each reach is served at an address
/// of its own.
impl Pages for World {
    fn moved(&self) -> watch::Receiver<()> {
        self.links_moved.subscribe()
    }

    fn links(&self) -> Result<Vec<ArtifactLink>, String> {
        Ok(lock(&self.links).clone())
    }

    fn has(&self, artifact: &str) -> Result<(), String> {
        if artifact == "none" {
            return Err("There is no artifact none.".to_owned());
        }
        Ok(())
    }

    fn link(&self, artifact: &str, reach: Reach, port: u16, by: ShareAsker) -> Result<(), String> {
        let mut links = lock(&self.links);
        if !(links.iter()).any(|link| link.artifact == artifact && link.reach == reach) {
            links.push(ArtifactLink {
                artifact: artifact.to_owned(),
                reach,
                id: format!("k{}", self.made.fetch_add(1, Ordering::SeqCst) + 1),
                port,
                by,
            });
        }
        drop(links);
        self.links_moved.send_replace(());
        Ok(())
    }

    fn unlink(&self, artifact: &str, reach: Option<Reach>) -> Result<bool, String> {
        if self.stuck_links.load(Ordering::SeqCst) {
            return Err("The link could not be stopped, and still opens.".to_owned());
        }
        self.has(artifact)?;
        let had = lock(&self.links).len();
        lock(&self.links).retain(|link| {
            link.artifact != artifact || reach.is_some_and(|reach| link.reach != reach)
        });
        self.links_moved.send_replace(());
        Ok(lock(&self.links).len() < had)
    }

    fn open(&self, reach: Reach, name: &str) -> std::io::Result<Door> {
        assert_eq!(name, NAME);
        Ok(Door::new(door(reach), tokio::spawn(async {})))
    }
}

/// Where the artifacts for `reach` are served in this world.
fn door(reach: Reach) -> SocketAddr {
    let port = match reach {
        Reach::Tailnet => 50_001,
        Reach::Public => 50_002,
    };
    ([127, 0, 0, 1], port).into()
}

struct Share {
    port: u16,
    shared: Arc<Mutex<BTreeMap<u16, Target>>>,
    broken: Arc<AtomicBool>,
}

impl Held for Share {
    fn alive(&mut self) -> bool {
        !self.broken.load(Ordering::SeqCst)
    }

    fn why(&mut self) -> NotShared {
        NotShared::This("it was not listed".into())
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
        let ours: BTreeSet<u16> = ours.iter().copied().collect();
        assert_eq!(ours, lock(&self.shared).keys().copied().collect());
        lock(&self.checked).clone().unwrap_or_else(|| ready(&[]))
    }

    fn start(
        &self,
        port: u16,
        target: Target,
        reach: Reach,
        wanted: &dyn Fn() -> bool,
    ) -> Result<Box<dyn Held>, NotShared> {
        if let Some(why) = lock(&self.refuses).pop() {
            return Err(why);
        }
        let too_late = self.too_late.load(Ordering::SeqCst);
        let gate = lock(&self.gate).take();
        if let Some(gate) = gate {
            self.waits.notify_one();
            let _ = gate.recv();
        }
        if !too_late && !wanted() {
            return Err(NotShared::This("not wanted".into()));
        }
        let before = lock(&self.shared).insert(port, target);
        assert_eq!(before, None, "port {port} was already shared");
        match reach {
            Reach::Tailnet => lock(&self.public).remove(&port),
            Reach::Public => lock(&self.public).insert(port),
        };
        *lock(&self.started) += 1;
        Ok(Box::new(Share {
            port,
            shared: Arc::clone(&self.shared),
            broken: Arc::clone(&self.broken),
        }))
    }

    fn listed(&self) -> Option<Vec<(u16, Reach)>> {
        let listed = !self.unlisted.load(Ordering::SeqCst);
        let public = lock(&self.public).clone();
        let reach = |port: &u16| {
            let reach = if public.contains(port) {
                Reach::Public
            } else {
                Reach::Tailnet
            };
            (*port, reach)
        };
        listed.then(|| lock(&self.shared).keys().map(reach).collect())
    }

    fn public(&self) -> PublicPorts {
        let gate = lock(&self.gate).take();
        if let Some(gate) = gate {
            self.waits.notify_one();
            let _ = gate.recv();
        }
        PublicPorts::Allowed(vec![443, 8443, 10000])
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
        moved: Notify::new(),
    });
    let book = Book::new(
        Arc::clone(world) as Arc<dyn Sharer>,
        ports_of(world),
        answers_of(world),
        Stopped::load(world.dirs.data.join(super::stopped::FILE)),
        Arc::clone(world) as Arc<dyn Pages>,
        Arc::clone(&shown),
    );
    (book, shown)
}

fn ports_of(world: &Arc<World>) -> Box<dyn Fn() -> Later<Pass> + Send> {
    let world = Arc::clone(world);
    Box::new(move || {
        *lock(&world.passes) += 1;
        let pass = world.pass();
        let stuck = world.stuck.load(Ordering::SeqCst);
        Box::pin(async move {
            if stuck {
                std::future::pending::<()>().await;
            }
            pass
        })
    })
}

fn answers_of(world: &Arc<World>) -> Box<dyn Fn(SocketAddr, String) -> Later<Found> + Send> {
    let world = Arc::clone(world);
    Box::new(move |target, host| {
        lock(&world.asked).push((target.port(), host));
        let answer = lock(&world.answers)
            .get(&target.port())
            .copied()
            .unwrap_or(Answer::Page);
        let secure = lock(&world.secure).contains(&target.port());
        Box::pin(async move { Found { answer, secure } })
    })
}

/// The feature on `world`, on, with a page of session 3 on 5173 shared on the
/// tailnet.
async fn sharing(world: &Arc<World>) -> (Shares, broadcast::Sender<ExitNotice>) {
    let (exits, exited) = broadcast::channel(1);
    let shares = Shares::keep(
        Arc::clone(world) as Arc<dyn Sharer>,
        ports_of(world),
        answers_of(world),
        Box::new(|_| {}),
        Stopped::load(world.dirs.data.join(super::stopped::FILE)),
        Arc::clone(world) as Arc<dyn Pages>,
        exited,
    );
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    shares.switch(true);
    share_again(&shares).await;
    (shares, exits)
}

async fn share_again(shares: &Shares) {
    let shared = shares
        .link(vec![3], ShareOf::Port(5173), LinkWish::Tailnet)
        .await;
    assert_eq!(shared, ShareLink::Known(SharePhase::Shared, at(5173)));
}

/// One look, and all that follows from it but the next.
async fn step(book: &mut Book) {
    book.look().await;
    settle(book).await;
}

async fn settle(book: &mut Book) {
    loop {
        while book.is_busy() {
            let done = book.next().await;
            book.apply(done);
        }
        book.keep_pending().await;
        if !book.is_busy() {
            return;
        }
    }
}

/// An ask, and all that follows from it.
async fn wish(book: &mut Book, ask: &Ask) -> Result<Did, String> {
    let asked = book.ask(ask).await;
    settle(book).await;
    asked
}

fn listener(pid: u32, port: u16, address: &str) -> PortRow {
    PortRow {
        pid,
        port,
        address: Some(address.to_owned()),
    }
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
            public: Mutex::default(),
            started: Mutex::default(),
            gate: Mutex::default(),
            waits: Notify::new(),
            too_late: AtomicBool::default(),
            unlisted: AtomicBool::default(),
            others: Mutex::default(),
            stuck: AtomicBool::default(),
            secure: Mutex::default(),
            ports: Mutex::default(),
            passes: Mutex::default(),
            answers: Mutex::default(),
            asked: Mutex::default(),
            told: Mutex::default(),
            broken: Arc::default(),
            links: Mutex::default(),
            links_moved: watch::Sender::new(()),
            stuck_links: AtomicBool::default(),
            made: AtomicU64::default(),
        })
    }

    fn serve(&self, sessions: Vec<SessionResources>) {
        *lock(&self.ports) = sessions;
    }

    /// What a pass sees now: the sessions, and every listener.
    fn pass(&self) -> Pass {
        let sessions = lock(&self.ports).clone();
        let listening = sessions
            .iter()
            .flat_map(|session| session.ports.iter().flatten())
            .flat_map(|port| {
                let row = |address: &String| listener(port.pid, port.port, address);
                port.addresses.iter().map(row).collect::<Vec<_>>()
            })
            .chain(lock(&self.others).iter().cloned())
            .collect();
        Pass {
            sessions,
            listening: Some(listening),
        }
    }

    /// Has the next start wait until what this answers is dropped.
    fn hold_the_next_start(&self) -> mpsc::Sender<()> {
        let (gate, held) = mpsc::channel();
        *lock(&self.gate) = Some(held);
        gate
    }

    fn answer(&self, port: u16, answer: Answer) {
        lock(&self.answers).insert(port, answer);
    }

    fn shared(&self) -> Vec<(u16, String)> {
        lock(&self.shared)
            .iter()
            .map(|(port, target)| (*port, target.at.to_string()))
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

#[tokio::test(start_paused = true)]
async fn a_page_is_shared_until_its_server_ends_and_is_asked_once() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "::1")])]);
    for _ in 0..4 {
        step(&mut book).await;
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
        [None, Some(SharePhase::Starting), Some(SharePhase::Shared)]
    );

    // Another server took the port: what is known of the first says nothing
    // of it.
    world.answer(5173, Answer::Other);
    world.serve(vec![session(3, &[(5173, 41, "::1")])]);
    step(&mut book).await;
    assert_eq!(world.shared(), []);
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Private, None)]);

    world.serve(vec![session(3, &[])]);
    step(&mut book).await;
    assert_eq!(seen(&shown), []);
}

#[tokio::test(start_paused = true)]
async fn a_share_ends_at_the_second_look_in_a_row_that_cannot_read_the_ports_or_takes_too_long() {
    let page = || vec![session(3, &[(5173, 40, "127.0.0.1")])];
    let unread = || {
        vec![SessionResources {
            ports: None,
            ..session(3, &[])
        }]
    };
    for stuck in [false, true] {
        let world = World::new();
        let (mut book, shown) = book(&world);
        let blind = |blind: bool| {
            world.stuck.store(blind && stuck, Ordering::SeqCst);
            world.serve(if blind && !stuck { unread() } else { page() });
        };
        blind(false);
        step(&mut book).await;
        // One at a time ends nothing.
        for _ in 0..2 {
            blind(true);
            step(&mut book).await;
            assert_eq!(world.shared().len(), 1);
            blind(false);
            step(&mut book).await;
        }
        assert_eq!(*lock(&world.started), 1);
        blind(true);
        step(&mut book).await;
        step(&mut book).await;
        assert_eq!(world.shared(), []);
        assert_eq!(seen(&shown), [(3, 5173, SharePhase::Failed, None)]);
        // Seen again, it is shared again.
        blind(false);
        step(&mut book).await;
        assert_eq!(seen(&shown), [(3, 5173, SharePhase::Shared, at(5173))]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_session_that_ended_ends_its_shares() {
    let world = World::new();
    let (mut book, _) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    step(&mut book).await;
    assert_eq!(world.shared().len(), 1);
    world.serve(Vec::new());
    step(&mut book).await;
    assert_eq!(world.shared(), []);
}

#[tokio::test(start_paused = true)]
async fn a_port_another_program_answers_at_is_not_shared_and_its_share_ends() {
    // The session's server, another program's listener, and whether that one
    // is who a connection to the server's loopback address comes to.
    for (own, other, takes_it) in [
        ("0.0.0.0", "127.0.0.1", true),
        ("::", "::1", true),
        ("::", "127.0.0.1", false),
        ("::", "0.0.0.0", false),
        ("127.0.0.1", "0.0.0.0", false),
        ("::1", "::", false),
        ("0.0.0.0", "::1", false),
        ("0.0.0.0", "192.0.2.1", false),
    ] {
        let world = World::new();
        let (mut book, shown) = book(&world);
        let case = format!("{other} beside {own}");
        world.serve(vec![session(3, &[(3000, 40, own)])]);
        step(&mut book).await;
        assert_eq!(world.shared().len(), 1, "{case}");

        // It comes while the page is shared.
        lock(&world.others).push(listener(900, 3000, other));
        step(&mut book).await;
        assert_eq!(world.shared().is_empty(), takes_it, "{case}");
        if !takes_it {
            continue;
        }
        assert_eq!(seen(&shown), [(3, 3000, SharePhase::Failed, None)]);
        let refused = wish(&mut book, &ask(&[3], 3000, AGENT)).await.unwrap_err();
        assert!(refused.contains("another program answers"), "{refused}");
        assert_eq!(world.shared(), [], "{case}");

        lock(&world.others).clear();
        step(&mut book).await;
        assert_eq!(world.shared().len(), 1, "{case}");
        assert_eq!(world.times_asked(3000), 2, "asked again what it is");
    }
}

#[tokio::test(start_paused = true)]
async fn a_share_being_made_when_sharing_goes_off_or_its_server_ends_is_never_left_up() {
    for too_late in [false, true] {
        for off in [true, false] {
            let world = World::new();
            let (mut book, _) = book(&world);
            world.too_late.store(too_late, Ordering::SeqCst);
            let gate = world.hold_the_next_start();
            world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
            book.look().await;
            loop {
                tokio::select! {
                    () = world.waits.notified() => break,
                    done = book.next() => book.apply(done),
                }
            }
            if off {
                tokio::join!(book.close(), async { drop(gate) });
            } else {
                world.serve(vec![session(3, &[])]);
                book.look().await;
                drop(gate);
                settle(&mut book).await;
            }
            assert_eq!(world.shared(), []);
            assert_eq!(*lock(&world.started), u32::from(too_late));
        }
    }
}

#[tokio::test(start_paused = true)]
async fn one_that_is_never_listed_is_ended_and_said_to_have_failed() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.unlisted.store(true, Ordering::SeqCst);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    for _ in 0..8 {
        book.look().await;
        // Until it is given up on, it is looked for without end.
        if book.is_busy() {
            let done = book.next().await;
            book.apply(done);
        }
    }
    settle(&mut book).await;
    assert_eq!(world.shared(), []);
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Failed, None)]);
}

#[tokio::test(start_paused = true)]
async fn a_server_that_speaks_tls_is_shared_as_one() {
    let world = World::new();
    let (mut book, _) = book(&world);
    lock(&world.secure).insert(8443);
    world.serve(vec![session(
        3,
        &[(8443, 40, "127.0.0.1"), (5173, 41, "127.0.0.1")],
    )]);
    step(&mut book).await;
    let secure: Vec<(u16, bool)> = lock(&world.shared)
        .iter()
        .map(|(port, target)| (*port, target.secure))
        .collect();
    assert_eq!(secure, [(5173, false), (8443, true)]);
}

#[tokio::test(start_paused = true)]
async fn a_server_past_loopback_gets_another_port_as_its_own_is_open_to_the_tailnet_already() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    lock(&world.others).push(listener(900, 13000, "192.0.2.1"));
    world.serve(vec![
        session(3, &[(3000, 40, "0.0.0.0"), (60000, 41, "::")]),
        // The same port on another loopback address.
        session(4, &[(8000, 50, "127.0.0.1")]),
        session(5, &[(8000, 60, "::1")]),
    ]);
    step(&mut book).await;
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
        begun: 0,
        sessions: sessions.to_vec(),
        port,
        want: share.map_or(Want::Stop(None), Want::Share),
    }
}

/// An ask for a public link, which may be made at the three ports there are.
fn publish(port: u16) -> Ask {
    let ports = PublicPorts::Allowed(vec![443, 8443, 10000]);
    Ask {
        want: Want::Publish(ShareAsker::Agent, ports),
        ..ask(&[3], port, None)
    }
}

fn stop_public(port: u16) -> Ask {
    Ask {
        want: Want::Stop(Some(Reach::Public)),
        ..ask(&[3], port, None)
    }
}

/// The public link clients see of each port that has one: how far it is,
/// where it opens and why not.
fn public(shown: &Shown) -> Vec<(u16, SharePhase, Option<String>, Option<String>)> {
    let shares = lock(&shown.state).shares.clone();
    shares
        .into_iter()
        .filter_map(|share| {
            let ShareSource::SessionPort { port, .. } = share.source;
            let link = share.public?;
            Some((port, link.phase, link.address, link.problem))
        })
        .collect()
}

const AGENT: Option<ShareAsker> = Some(ShareAsker::Agent);
const USER: Option<ShareAsker> = Some(ShareAsker::User);

#[tokio::test(start_paused = true)]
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
        step(&mut book).await;
    }
    let by_itself = [
        (3, 8080, SharePhase::Private, None),
        (3, 9229, SharePhase::Debugger, None),
        (4, 9222, SharePhase::Shared, at(9222)),
    ];
    assert_eq!(seen(&shown), by_itself);

    for by in [USER, AGENT] {
        let refused = wish(&mut book, &ask(&[3], 9229, by)).await.unwrap_err();
        assert!(refused.contains("a debugger's"), "{refused}");
    }
    // Another session's, and one nothing listens on.
    for (sessions, port) in [(&[3][..], 9222), (&[3, 4], 1234)] {
        let refused = wish(&mut book, &ask(sessions, port, AGENT))
            .await
            .unwrap_err();
        assert!(
            refused.contains(&format!("listens on port {port}")),
            "{refused}"
        );
    }
    assert_eq!(seen(&shown), by_itself);

    wish(&mut book, &ask(&[4, 3], 8080, AGENT)).await.unwrap();
    assert_eq!(seen(&shown)[0], (3, 8080, SharePhase::Shared, at(8080)));
    assert_eq!(lock(&shown.state).shares[0].asked_by, AGENT);
    wish(&mut book, &ask(&[3], 8080, None)).await.unwrap();
    assert_eq!(seen(&shown), by_itself);

    // An ask lasts as long as its server: the next on the port is another.
    wish(&mut book, &ask(&[3], 8080, USER)).await.unwrap();
    world.answer(8080, Answer::Debugger);
    world.serve(vec![session(3, &[(8080, 77, "127.0.0.1")])]);
    step(&mut book).await;
    assert_eq!(seen(&shown), [(3, 8080, SharePhase::Debugger, None)]);
    assert_eq!(world.shared(), []);
}

#[tokio::test(start_paused = true)]
async fn a_stopped_page_stays_so_past_its_servers_restart_until_it_is_asked_for() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    wish(&mut book, &ask(&[3], 5173, None)).await.unwrap();
    let stopped = [(3, 5173, SharePhase::Stopped, None)];
    assert_eq!(seen(&shown), stopped);
    world.serve(vec![session(3, &[])]);
    step(&mut book).await;
    world.serve(vec![session(3, &[(5173, 41, "127.0.0.1")])]);
    step(&mut book).await;
    assert_eq!(seen(&shown), stopped);
    assert_eq!(world.shared(), []);

    // Past the host's own restart, and sharing being switched off, too.
    drop(book);
    let (mut book, shown) = self::book(&world);
    book.close().await;
    step(&mut book).await;
    assert_eq!(seen(&shown), stopped);
    wish(&mut book, &ask(&[3], 5173, USER)).await.unwrap();
    let shared = [(3, 5173, SharePhase::Shared, at(5173))];
    assert_eq!(seen(&shown), shared);

    // It goes with its session.
    wish(&mut book, &ask(&[3], 5173, None)).await.unwrap();
    world.serve(Vec::new());
    step(&mut book).await;
    world.serve(vec![session(3, &[(5173, 42, "127.0.0.1")])]);
    step(&mut book).await;
    assert_eq!(seen(&shown), shared);
}

#[tokio::test(start_paused = true)]
async fn one_that_refuses_the_name_is_not_shared_and_is_asked_again_when_asked_for() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.answer(8080, Answer::Refuses);
    world.serve(vec![session(3, &[(8080, 40, "127.0.0.1")])]);
    wish(&mut book, &ask(&[3], 8080, AGENT)).await.unwrap();
    assert_eq!(seen(&shown), [(3, 8080, SharePhase::Refused, None)]);
    world.answer(8080, Answer::Page);
    wish(&mut book, &ask(&[3], 8080, AGENT)).await.unwrap();
    assert_eq!(seen(&shown), [(3, 8080, SharePhase::Shared, at(8080))]);
}

#[tokio::test(start_paused = true)]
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
        wish(&mut book, &ask(&[3], port, AGENT)).await.unwrap();
    }
    assert!(
        seen(&shown)
            .iter()
            .all(|share| share.2 == SharePhase::Starting)
    );
    for _ in 0..20 {
        step(&mut book).await;
    }
    assert_eq!(
        seen(&shown),
        [
            (3, 7000, SharePhase::Shared, at(7000)),
            (3, 8000, SharePhase::Private, None)
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_server_that_does_not_answer_yet_is_asked_three_times_ever_further_apart() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.answer(5173, Answer::NotYet);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    let mut asked = Vec::new();
    for look in 0..40 {
        let before = world.times_asked(5173);
        step(&mut book).await;
        if world.times_asked(5173) > before {
            asked.push(look);
        }
    }
    assert_eq!(asked, [0, 3, 8]);
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Private, None)]);
}

#[tokio::test(start_paused = true)]
async fn a_port_the_user_shares_themselves_is_left_to_them() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    *lock(&world.checked) = Some(ready(&[5173, 13000]));
    world.serve(vec![session(
        3,
        &[(3000, 41, "0.0.0.0"), (5173, 40, "127.0.0.1")],
    )]);
    step(&mut book).await;
    assert_eq!(seen(&shown), [(3, 3000, SharePhase::Shared, at(13001))]);

    let refused = wish(&mut book, &ask(&[3], 5173, AGENT)).await.unwrap_err();
    assert!(refused.contains("shared outside Floti"), "{refused}");

    // They take the port of ours later: ours goes, and another is found.
    *lock(&world.checked) = Some(ready(&[13001]));
    for _ in 0..20 {
        step(&mut book).await;
    }
    assert_eq!(
        seen(&shown),
        [
            (3, 3000, SharePhase::Shared, at(13000)),
            (3, 5173, SharePhase::Shared, at(5173))
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn why_it_can_share_nothing_is_said_and_it_shares_again_once_that_is_put_right() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    step(&mut book).await;
    assert_eq!(world.shared().len(), 1);

    *lock(&world.checked) = Some(Checked::Cannot("It is off.".into()));
    for _ in 0..20 {
        step(&mut book).await;
    }
    assert_eq!(world.shared(), []);
    assert_eq!(lock(&shown.state).problem.as_deref(), Some("It is off."));
    assert_eq!(seen(&shown), []);
    assert_eq!(*lock(&shown.name), None, "sessions are told no name");

    // Allowed to look but not to share: one problem once it has tried, said
    // once however often it tries again.
    *lock(&world.checked) = Some(ready(&[]));
    *lock(&world.refuses) = vec![NotShared::Nothing("Not allowed.".into()); 3];
    lock(&world.told).clear();
    for _ in 0..12 {
        step(&mut book).await;
    }
    let told: Vec<Option<String>> = lock(&world.told)
        .iter()
        .map(|state| state.problem.clone())
        .collect();
    assert_eq!(told, [None, Some("Not allowed.".to_owned())]);

    lock(&world.refuses).clear();
    for _ in 0..7 {
        step(&mut book).await;
    }
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Shared, at(5173))]);
    assert_eq!(world.times_asked(5173), 1);
}

#[tokio::test(start_paused = true)]
async fn one_that_failed_is_tried_again_and_one_that_broke_is_shared_again() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    *lock(&world.refuses) = vec![NotShared::This("no".into())];
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    step(&mut book).await;
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Failed, None)]);
    for _ in 0..16 {
        step(&mut book).await;
    }
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Shared, at(5173))]);

    world.broken.store(true, Ordering::SeqCst);
    step(&mut book).await;
    assert_eq!(world.shared(), [], "not again at once");
    world.broken.store(false, Ordering::SeqCst);
    step(&mut book).await;
    assert_eq!(*lock(&world.started), 2);
    assert_eq!(seen(&shown), [(3, 5173, SharePhase::Shared, at(5173))]);
}

#[tokio::test(start_paused = true)]
async fn closed_it_shares_nothing_says_it_is_off_and_forgets_what_was_asked_of_it() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    step(&mut book).await;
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

#[tokio::test(start_paused = true)]
async fn a_public_link_is_made_only_when_asked_for_and_stands_beside_the_one_on_the_tailnet() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.answer(8080, Answer::Other);
    let on = |port| (port, 40, "127.0.0.1");
    world.serve(vec![session(3, &[on(5173), on(5174), on(5175), on(8080)])]);
    for _ in 0..4 {
        step(&mut book).await;
    }
    assert_eq!(public(&shown), []);

    let up = |port, address: &str| (port, SharePhase::Shared, Some(address.to_owned()), None);
    let first = format!("https://{NAME}");
    wish(&mut book, &publish(5173)).await.unwrap();
    // One that is no page is public alone.
    wish(&mut book, &publish(8080)).await.unwrap();
    let stands = [up(5173, &first), up(8080, &at(8443).unwrap())];
    assert_eq!(public(&shown), stands);
    assert_eq!(seen(&shown)[0], (3, 5173, SharePhase::Shared, at(5173)));
    assert_eq!(seen(&shown)[3], (3, 8080, SharePhase::Private, None));
    assert_eq!(world.shared()[0], (443, "127.0.0.1:5173".to_owned()));

    // New, it may not open yet.
    let settling = || {
        let shares = lock(&shown.state).shares.clone();
        shares[0].public.as_ref().unwrap().settling
    };
    assert!(settling());
    for _ in 0..16 {
        step(&mut book).await;
    }
    assert!(!settling());

    // There is room for three.
    wish(&mut book, &publish(5174)).await.unwrap();
    wish(&mut book, &publish(5175)).await.unwrap();
    let full = public(&shown);
    assert_eq!(full[1], up(5174, &at(10000).unwrap()));
    assert_eq!((full[2].0, full[2].1), (5175, SharePhase::Failed));
    assert!(full[2].3.as_ref().unwrap().contains("in use"), "{full:?}");

    // Each link is stopped by itself, and both by who knows of one.
    wish(&mut book, &stop_public(5173)).await.unwrap();
    assert_eq!(seen(&shown)[0], (3, 5173, SharePhase::Shared, at(5173)));
    assert_eq!(public(&shown).len(), 3);
    let tailnet = Ask {
        want: Want::Stop(Some(Reach::Tailnet)),
        ..ask(&[3], 5174, None)
    };
    wish(&mut book, &tailnet).await.unwrap();
    assert_eq!(seen(&shown)[1], (3, 5174, SharePhase::Stopped, None));
    assert_eq!(public(&shown)[0], up(5174, &at(10000).unwrap()));
    wish(&mut book, &ask(&[3], 5174, None)).await.unwrap();
    wish(&mut book, &ask(&[3], 8080, None)).await.unwrap();
    assert_eq!(world.shared().len(), 2, "5173 and 5175 on the tailnet");
}

#[tokio::test(start_paused = true)]
async fn whatever_ends_a_public_link_it_does_not_come_back_by_itself() {
    let page = |pid| vec![session(3, &[(5173, pid, "0.0.0.0")])];
    type Change = fn(&World, bool);
    let causes: [(&str, Change); 5] = [
        ("its command ended", |world, now| {
            world.broken.store(now, Ordering::SeqCst);
        }),
        ("another program answers", |world, now| {
            *lock(&world.others) = if now {
                vec![listener(900, 5173, "127.0.0.1")]
            } else {
                Vec::new()
            };
        }),
        ("the ports cannot be read", |world, now| {
            world.stuck.store(now, Ordering::SeqCst);
        }),
        ("the user took its port", |world, now| {
            *lock(&world.checked) = now.then(|| ready(&[443]));
        }),
        ("nothing can be shared", |world, now| {
            *lock(&world.checked) = now.then(|| Checked::Cannot("It is off.".into()));
        }),
    ];
    for (cause, change) in causes {
        let world = World::new();
        let (mut book, shown) = book(&world);
        world.serve(page(40));
        wish(&mut book, &publish(5173)).await.unwrap();
        assert_eq!(world.shared().len(), 2, "{cause}");
        change(&world, true);
        for _ in 0..20 {
            step(&mut book).await;
        }
        change(&world, false);
        for _ in 0..20 {
            step(&mut book).await;
        }
        // The one on the tailnet is back, and it alone.
        assert_eq!(world.shared().len(), 1, "{cause}");
        assert_eq!(seen(&shown)[0].2, SharePhase::Shared, "{cause}");
        assert_eq!(public(&shown)[0].1, SharePhase::Failed, "{cause}");
        wish(&mut book, &publish(5173)).await.unwrap();
        assert_eq!(public(&shown)[0].1, SharePhase::Shared, "{cause}");
    }

    // Its server started again, and sharing switched off and on.
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(page(40));
    wish(&mut book, &publish(5173)).await.unwrap();
    world.serve(page(41));
    step(&mut book).await;
    assert_eq!(world.shared().len(), 1);
    assert_eq!(public(&shown), []);
    wish(&mut book, &publish(5173)).await.unwrap();
    book.close().await;
    assert_eq!(world.shared(), []);
    step(&mut book).await;
    assert_eq!(public(&shown), []);
}

#[tokio::test(start_paused = true)]
async fn a_public_ask_a_stop_or_the_switch_overtook_comes_to_nothing_however_late_it_is_taken() {
    let world = World::new();
    let (shares, _exits) = sharing(&world).await;
    for goes_off in [false, true] {
        let gate = world.hold_the_next_start();
        let (became, ()) = tokio::join!(
            shares.link(vec![3], ShareOf::Port(5173), LinkWish::Public),
            async {
                // Tailscale is still being asked where it may be made.
                world.waits.notified().await;
                if goes_off {
                    shares.switch(false);
                    shares.switch(true);
                } else {
                    shares
                        .link(vec![3], ShareOf::Port(5173), LinkWish::Stop)
                        .await;
                }
                drop(gate);
            }
        );
        let says = if goes_off { "turned off" } else { "stopped" };
        assert!(
            matches!(&became, ShareLink::Refused(why) if why.contains(says)),
            "{became:?}"
        );
        share_again(&shares).await;
        assert_eq!(world.shared().len(), 1);
        assert!(lock(&world.public).is_empty());
    }
    // One asked since is made.
    let public = shares
        .link(vec![3], ShareOf::Port(5173), LinkWish::Public)
        .await;
    let first = Some(format!("https://{NAME}"));
    assert_eq!(public, ShareLink::Known(SharePhase::Shared, first));
    // Off and on again at once ends it too.
    shares.switch(false);
    shares.switch(true);
    share_again(&shares).await;
    assert_eq!(world.shared().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn an_agent_told_there_is_no_public_link_is_not_given_one_later() {
    let world = World::new();
    let (shares, _exits) = sharing(&world).await;
    world.unlisted.store(true, Ordering::SeqCst);
    let became = shares
        .link(vec![3], ShareOf::Port(5173), LinkWish::Public)
        .await;
    assert_eq!(became, ShareLink::CalledOff);
    assert_eq!(world.shared().len(), 1, "the one on the tailnet");
    let started = *lock(&world.started);
    world.unlisted.store(false, Ordering::SeqCst);
    tokio::time::sleep(std::time::Duration::from_secs(180)).await;
    assert_eq!(*lock(&world.started), started);
    assert_eq!(world.shared().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_stop_answers_once_the_start_it_overtook_has_ended_too() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.serve(vec![session(3, &[(5173, 40, "127.0.0.1")])]);
    step(&mut book).await;
    assert_eq!(world.shared().len(), 1);
    world.too_late.store(true, Ordering::SeqCst);
    let gate = world.hold_the_next_start();
    book.ask(&publish(5173)).await.unwrap();
    loop {
        tokio::select! {
            () = world.waits.notified() => break,
            done = book.next() => book.apply(done),
        }
    }
    let stop = stop_public(5173);
    let (then, ()) = tokio::join!(
        async {
            book.ask(&stop).await.unwrap();
            (*lock(&world.started), world.shared().len())
        },
        async { drop(gate) }
    );
    assert_eq!(then, (2, 1), "it came up, and was gone at the answer");
    assert_eq!(public(&shown), []);
}

#[tokio::test(start_paused = true)]
async fn why_there_is_no_public_link_is_said_and_the_users_own_are_left_alone() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    world.answer(9229, Answer::Debugger);
    world.answer(8080, Answer::Refuses);
    let on = |port| (port, 40, "127.0.0.1");
    world.serve(vec![session(3, &[on(5173), on(8080), on(9229)])]);
    step(&mut book).await;

    let refused = wish(&mut book, &publish(9229)).await.unwrap_err();
    assert!(refused.contains("a debugger's"), "{refused}");
    wish(&mut book, &publish(8080)).await.unwrap();
    assert_eq!(public(&shown), [(8080, SharePhase::Refused, None, None)]);

    // Where the account does not let them be made, with the page that does.
    let off = Ask {
        want: Want::Publish(
            ShareAsker::User,
            PublicPorts::NotAllowed(Some("https://a/allow".into())),
        ),
        ..ask(&[3], 5173, None)
    };
    wish(&mut book, &off).await.unwrap();
    let share = lock(&shown.state).shares[0].clone();
    let link = share.public.unwrap();
    assert_eq!(link.allow_at.as_deref(), Some("https://a/allow"));
    assert!(link.problem.unwrap().contains("off in your tailnet"));
    assert_eq!(world.shared().len(), 1, "on the tailnet");

    // Tailscale already serves the first port for the user, and a program is
    // reached at the second from elsewhere. One on loopback is in nobody's way.
    *lock(&world.checked) = Some(ready(&[443]));
    *lock(&world.others) = vec![
        listener(900, 8443, "0.0.0.0"),
        listener(901, 10000, "127.0.0.1"),
    ];
    for _ in 0..20 {
        step(&mut book).await;
    }
    wish(&mut book, &publish(5173)).await.unwrap();
    assert_eq!(public(&shown)[0].2, at(10000));
}

// ---------------------------------------------------------------------------
// The artifacts
// ---------------------------------------------------------------------------

fn of_artifact(artifact: &str, want: Want) -> ArtifactAsk {
    ArtifactAsk {
        begun: 0,
        artifact: artifact.to_owned(),
        want,
    }
}

fn on_the_tailnet(artifact: &str) -> ArtifactAsk {
    of_artifact(artifact, Want::Share(ShareAsker::User))
}

fn publicly(artifact: &str) -> ArtifactAsk {
    let ports = PublicPorts::Allowed(vec![443, 8443, 10000]);
    of_artifact(artifact, Want::Publish(ShareAsker::Agent, ports))
}

/// An ask for an artifact as the feature does it, and all that follows.
async fn wish_for(book: &mut Book, ask: &ArtifactAsk) -> Result<(), String> {
    book.call_off(ask).await?;
    let asked = book.ask_artifact(ask).await;
    settle(book).await;
    asked
}

type Seen = (String, Reach, SharePhase, Option<String>, Option<String>);

/// Each link of an artifact clients see: whose, for whom, how far it is,
/// where it opens and why not.
fn links(shown: &Shown) -> Vec<Seen> {
    let artifacts = lock(&shown.state).artifacts.clone();
    artifacts
        .into_iter()
        .flat_map(|share| {
            [
                (Reach::Tailnet, share.tailnet),
                (Reach::Public, share.public),
            ]
            .into_iter()
            .filter_map(move |(reach, link)| {
                let link = link?;
                Some((
                    share.artifact.clone(),
                    reach,
                    link.phase,
                    link.address,
                    link.problem,
                ))
            })
        })
        .collect()
}

/// A link of `artifact` that is up at `address` below this computer's name.
fn up(artifact: &str, reach: Reach, address: &str) -> Seen {
    let address = Some(format!("https://{NAME}{address}"));
    (
        artifact.to_owned(),
        reach,
        SharePhase::Shared,
        address,
        None,
    )
}

#[tokio::test(start_paused = true)]
async fn artifacts_share_one_link_each_way_which_ends_with_the_last_of_them() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    step(&mut book).await;
    assert!(world.shared().is_empty() && links(&shown).is_empty());
    let refused = wish_for(&mut book, &on_the_tailnet("none")).await;
    assert_eq!(refused.unwrap_err(), "There is no artifact none.");
    wish_for(&mut book, &on_the_tailnet("a")).await.unwrap();
    wish_for(&mut book, &on_the_tailnet("b")).await.unwrap();
    wish_for(&mut book, &publicly("a")).await.unwrap();
    // Asked for again, it is the same link.
    wish_for(&mut book, &on_the_tailnet("a")).await.unwrap();
    let (tailnet, internet) = (Reach::Tailnet, Reach::Public);
    let served = [
        (443, door(internet).to_string()),
        (7440, door(tailnet).to_string()),
    ];
    assert_eq!(world.shared(), served);
    assert_eq!(
        links(&shown),
        [
            up("a", tailnet, ":7440/k1/"),
            up("a", internet, "/k3/"),
            up("b", tailnet, ":7440/k2/"),
        ]
    );
    let by = lock(&shown.state).artifacts[0].public.clone().unwrap();
    assert!(by.asked_by == ShareAsker::Agent && by.settling);
    // A server beside them is told as before.
    assert!(lock(&shown.state).shares.is_empty());

    let stop = of_artifact("a", Want::Stop(Some(tailnet)));
    wish_for(&mut book, &stop).await.unwrap();
    assert_eq!(world.shared(), served, "b is still there");
    wish_for(&mut book, &of_artifact("a", Want::Stop(None)))
        .await
        .unwrap();
    assert_eq!(world.shared(), served[1..]);
    assert_eq!(links(&shown), [up("b", tailnet, ":7440/k2/")]);
    // One that is deleted is ended by what is said of the links.
    world.unlink("b", None).unwrap();
    book.relink().await;
    settle(&mut book).await;
    assert!(world.shared().is_empty() && links(&shown).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_link_comes_back_at_its_address_after_a_restart_and_after_it_ended_by_itself() {
    let world = World::new();
    let (tailnet, internet) = (Reach::Tailnet, Reach::Public);
    let (mut first, _) = book(&world);
    // The user has the first port for public links.
    *lock(&world.checked) = Some(ready(&[443]));
    step(&mut first).await;
    wish_for(&mut first, &on_the_tailnet("a")).await.unwrap();
    wish_for(&mut first, &publicly("a")).await.unwrap();
    wish_for(&mut first, &publicly("b")).await.unwrap();
    let stop = of_artifact("b", Want::Stop(None));
    wish_for(&mut first, &stop).await.unwrap();
    drop(first);
    assert!(world.shared().is_empty());

    // By now the user's is free, and a session has servers at both ports.
    *lock(&world.checked) = None;
    let servers = [(7440, 40, "127.0.0.1"), (8443, 41, "127.0.0.1")];
    world.serve(vec![session(3, &servers)]);
    let (mut book, shown) = book(&world);
    book.relink().await;
    step(&mut book).await;
    let same = [
        up("a", tailnet, ":7440/k1/"),
        up("a", internet, ":8443/k2/"),
    ];
    assert_eq!(links(&shown), same);
    let beside: Vec<u16> = world.shared().iter().map(|(port, _)| *port).collect();
    assert_eq!(beside, [7440, 8443, 17440, 18443]);
    // A server's public link gets another port than theirs.
    wish(&mut book, &publish(7440)).await.unwrap();
    assert_eq!(public(&shown).len(), 1);

    world.broken.store(true, Ordering::SeqCst);
    book.look().await;
    world.broken.store(false, Ordering::SeqCst);
    settle(&mut book).await;
    for _ in 0..3 {
        step(&mut book).await;
    }
    assert_eq!(links(&shown), same);
    // The server's does not.
    assert_eq!(public(&shown)[0].1, SharePhase::Failed);
}

#[tokio::test(start_paused = true)]
async fn a_port_that_was_taken_is_said_to_be_and_the_link_comes_back_once_it_is_free() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    step(&mut book).await;
    wish_for(&mut book, &on_the_tailnet("a")).await.unwrap();
    *lock(&world.checked) = Some(ready(&[7440]));
    for _ in 0..17 {
        step(&mut book).await;
    }
    assert!(world.shared().is_empty());
    let (_, _, phase, address, problem) = links(&shown).remove(0);
    assert_eq!((phase, address), (SharePhase::Failed, None));
    assert_eq!(problem.unwrap(), "Port 7440 is in use on this computer.");
    // Another one asked for joins it.
    wish_for(&mut book, &on_the_tailnet("b")).await.unwrap();
    assert_eq!(links(&shown)[1].2, SharePhase::Failed);
    *lock(&world.checked) = None;
    for _ in 0..7 {
        step(&mut book).await;
    }
    let tailnet = Reach::Tailnet;
    let both = [up("a", tailnet, ":7440/k1/"), up("b", tailnet, ":7440/k2/")];
    assert_eq!(links(&shown), both);
    // One that comes to nothing is tried again too.
    lock(&world.refuses).push(NotShared::This("no".into()));
    wish_for(&mut book, &publicly("a")).await.unwrap();
    assert_eq!(links(&shown)[1].2, SharePhase::Failed);
    for _ in 0..17 {
        step(&mut book).await;
    }
    assert_eq!(links(&shown)[1], up("a", Reach::Public, "/k3/"));
}

#[tokio::test(start_paused = true)]
async fn where_public_links_are_not_allowed_none_is_kept_and_the_page_that_allows_them_is_told() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    step(&mut book).await;
    let page = Some("https://login.example.com/f".to_owned());
    let not_allowed = Want::Publish(ShareAsker::User, PublicPorts::NotAllowed(page.clone()));
    wish_for(&mut book, &of_artifact("a", not_allowed))
        .await
        .unwrap();
    let told = lock(&shown.state).artifacts[0].public.clone().unwrap();
    assert_eq!((told.phase, told.allow_at), (SharePhase::Private, page));
    assert!(told.problem.is_some());
    assert!(lock(&world.links).is_empty() && world.shared().is_empty());
    wish_for(&mut book, &publicly("a")).await.unwrap();
    assert_eq!(links(&shown), [up("a", Reach::Public, "/k1/")]);
}

#[tokio::test(start_paused = true)]
async fn the_switch_ends_the_links_and_brings_them_back_but_for_what_was_stopped_meanwhile() {
    let world = World::new();
    let (shares, _exits) = sharing(&world).await;
    let link =
        |artifact: &str, wish| shares.link(vec![3], ShareOf::Artifact(artifact.to_owned()), wish);
    let shared = |address: &str| {
        ShareLink::Known(SharePhase::Shared, Some(format!("https://{NAME}{address}")))
    };
    assert_eq!(link("a", LinkWish::Public).await, shared("/k1/"));
    assert_eq!(link("b", LinkWish::Tailnet).await, shared(":7440/k2/"));
    shares.switch(false);
    assert_eq!(link("b", LinkWish::Tailnet).await, ShareLink::Off);
    assert!(world.shared().is_empty());
    // Off, clients see what comes back, a stop holds too, and a public ask
    // leaves nothing behind.
    once(&shares, |state| !state.on && !state.artifacts.is_empty()).await;
    let off = lock(&shares.shown.state).clone();
    let told: Vec<_> = off
        .artifacts
        .iter()
        .map(|share| share.artifact.as_str())
        .collect();
    assert_eq!((off.on, told), (false, vec!["a", "b"]));
    let public = off.artifacts[0].public.as_ref().unwrap();
    assert_eq!((public.phase, &public.address), (SharePhase::Failed, &None));
    assert_eq!(link("b", LinkWish::Stop).await, ShareLink::Stopped);
    assert_eq!(link("c", LinkWish::Public).await, ShareLink::Off);
    shares.switch(true);
    share_again(&shares).await;
    assert_eq!(link("a", LinkWish::Public).await, shared("/k1/"));
    let kept: Vec<String> = lock(&world.links)
        .iter()
        .map(|link| link.artifact.clone())
        .collect();
    assert_eq!(kept, ["a"]);
}

#[tokio::test(start_paused = true)]
async fn an_ask_made_right_after_the_switch_goes_on_is_taken_as_on() {
    let world = World::new();
    let (shares, _exits) = sharing(&world).await;
    shares
        .link(
            vec![3],
            ShareOf::Artifact("a".to_owned()),
            LinkWish::Tailnet,
        )
        .await;
    for _ in 0..50 {
        shares.switch(false);
        // Told once all that going off takes is done, so the task waits again.
        once(&shares, |state| !state.on && !state.artifacts.is_empty()).await;
        // The task has no turn between the two.
        shares.switch(true);
        share_again(&shares).await;
    }
}

#[tokio::test(start_paused = true)]
async fn an_agents_public_ask_that_comes_to_nothing_leaves_no_link_unless_there_was_one() {
    let world = World::new();
    let (shares, _exits) = sharing(&world).await;
    let ask = |artifact: &str| {
        shares.link(
            vec![3],
            ShareOf::Artifact(artifact.to_owned()),
            LinkWish::Public,
        )
    };
    world.unlisted.store(true, Ordering::SeqCst);
    assert_eq!(ask("a").await, ShareLink::CalledOff);
    assert!(lock(&world.links).is_empty());
    assert_eq!(world.shared().len(), 1, "the server's");
    // One the user made before, which is not up now, stays.
    world
        .link("b", Reach::Public, 443, ShareAsker::User)
        .unwrap();
    let became = ask("b").await;
    assert!(
        !matches!(
            became,
            ShareLink::Known(SharePhase::Shared, _) | ShareLink::CalledOff
        ),
        "{became:?}"
    );
    assert_eq!(lock(&world.links).len(), 1);
}

/// Waits until clients see what `seen` says of them.
async fn once(shares: &Shares, seen: impl Fn(&SharesState) -> bool) {
    loop {
        let moved = shares.shown.moved.notified();
        tokio::pin!(moved);
        moved.as_mut().enable();
        if seen(&lock(&shares.shown.state)) {
            return;
        }
        moved.await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_public_ask_whose_call_ends_before_its_answer_leaves_nothing() {
    let world = World::new();
    let (shares, _exits) = sharing(&world).await;
    world.unlisted.store(true, Ordering::SeqCst);
    let artifact = |id: &str| ShareOf::Artifact(id.to_owned());
    for of in [artifact("a"), ShareOf::Port(5173)] {
        let asked = |state: &SharesState| {
            state.artifacts.iter().any(|share| share.public.is_some())
                || state.shares.iter().any(|share| share.public.is_some())
        };
        // The call is dropped while its link is on its way, as a cancelled
        // one is.
        tokio::select! {
            became = shares.link(vec![3], of.clone(), LinkWish::Public) => panic!("{became:?}"),
            () = once(&shares, asked) => {}
        }
        assert!(
            lock(&world.links).is_empty(),
            "nothing is kept before it is up"
        );
        once(&shares, |state| !asked(state)).await;
        // Behind the end of it.
        share_again(&shares).await;
        assert_eq!(world.shared().len(), 1, "the one on the tailnet");
    }
    world.unlisted.store(false, Ordering::SeqCst);

    let ask = || shares.link(vec![3], artifact("b"), LinkWish::Public);
    let became = ask().await;
    assert!(
        matches!(became, ShareLink::Known(SharePhase::Shared, Some(_))),
        "{became:?}"
    );
    assert_eq!(lock(&world.links).len(), 1);
    // Up and answered, it stays past any later call.
    assert_eq!(ask().await, became);
    assert_eq!(lock(&world.links).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_public_ask_the_host_stops_during_is_never_kept() {
    let world = World::new();
    let (shares, exits) = sharing(&world).await;
    world.unlisted.store(true, Ordering::SeqCst);
    let of = ShareOf::Artifact("a".to_owned());
    tokio::select! {
        became = shares.link(vec![3], of, LinkWish::Public) => panic!("{became:?}"),
        () = once(&shares, |state| !state.artifacts.is_empty()) => {}
    }
    drop(exits);
    let keeping = lock(&shares.keeping).take().unwrap();
    keeping.await.unwrap();
    assert!(lock(&world.links).is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_user_keeps_a_public_link_an_agents_ask_began() {
    let world = World::new();
    let (mut book, shown) = book(&world);
    step(&mut book).await;
    let ports = PublicPorts::Allowed(vec![443]);
    let by = |begun, by| ArtifactAsk {
        begun,
        ..of_artifact("a", Want::Publish(by, ports.clone()))
    };
    let take_back = of_artifact("a", Want::Withdraw(1));
    // Asked by the user while the agent's is on its way.
    book.ask_artifact(&by(1, ShareAsker::Agent)).await.unwrap();
    wish_for(&mut book, &by(2, ShareAsker::User)).await.unwrap();
    assert_eq!(book.call_off(&take_back).await, Ok(Did::Nothing));
    // Or once the agent's is there.
    wish_for(&mut book, &of_artifact("a", Want::Stop(None)))
        .await
        .unwrap();
    wish_for(&mut book, &by(1, ShareAsker::Agent))
        .await
        .unwrap();
    wish_for(&mut book, &by(2, ShareAsker::User)).await.unwrap();
    assert_eq!(book.call_off(&take_back).await, Ok(Did::Nothing));
    assert_eq!(links(&shown), [up("a", Reach::Public, "/k2/")]);
    wish_for(&mut book, &of_artifact("a", Want::Stop(None)))
        .await
        .unwrap();
    // Two agents': it goes once both are taken back, also one that is up.
    book.ask_artifact(&by(3, ShareAsker::Agent)).await.unwrap();
    book.ask_artifact(&by(1, ShareAsker::Agent)).await.unwrap();
    let other = of_artifact("a", Want::Withdraw(3));
    wish_for(&mut book, &other).await.unwrap();
    assert_eq!(links(&shown), [up("a", Reach::Public, "/k3/")]);
    wish_for(&mut book, &take_back).await.unwrap();
    assert!(links(&shown).is_empty() && lock(&world.links).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_stop_of_an_artifact_says_what_it_came_to_whatever_can_be_shared_now() {
    let world = World::new();
    let (shares, _exits) = sharing(&world).await;
    let stop = |artifact: &str| {
        shares.link(
            vec![3],
            ShareOf::Artifact(artifact.to_owned()),
            LinkWish::Stop,
        )
    };
    let share = |artifact: &str| {
        shares.link(
            vec![3],
            ShareOf::Artifact(artifact.to_owned()),
            LinkWish::Tailnet,
        )
    };
    let none = ShareLink::Refused("There is no artifact none.".to_owned());
    for artifact in ["a", "b", "c"] {
        share(artifact).await;
    }
    assert_eq!(stop("a").await, ShareLink::Stopped);
    assert_eq!(stop("a").await, ShareLink::NotShared);
    assert_eq!(stop("none").await, none);
    world.stuck_links.store(true, Ordering::SeqCst);
    let stuck = stop("b").await;
    assert!(
        matches!(&stuck, ShareLink::Refused(why) if why.contains("still opens")),
        "{stuck:?}"
    );
    world.stuck_links.store(false, Ordering::SeqCst);

    // Tailscale is gone: the link is ended here all the same.
    *lock(&world.checked) = Some(Checked::Cannot("Tailscale is not running.".to_owned()));
    world.broken.store(true, Ordering::SeqCst);
    once(&shares, |state| state.problem.is_some()).await;
    assert_eq!(stop("b").await, ShareLink::Stopped);
    assert_eq!(stop("none").await, none);
    shares.switch(false);
    assert_eq!(stop("c").await, ShareLink::Stopped);
    assert_eq!(stop("c").await, ShareLink::NotShared);
    assert!(lock(&world.links).is_empty());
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
            public: None,
        };
    let state = SharesState {
        on: true,
        problem: None,
        shares: vec![
            share(3, 5173, SharePhase::Shared, Some("https://a:5173")),
            share(4, 9229, SharePhase::Private, None),
        ],
        artifacts: Vec::new(),
    };
    assert_eq!(
        link_in(&state, &[2, 3], 5173, Reach::Tailnet),
        ShareLink::Known(SharePhase::Shared, Some("https://a:5173".into()))
    );
    assert_eq!(
        link_in(&state, &[4], 5173, Reach::Tailnet),
        ShareLink::Unknown
    );
    assert_eq!(
        link_in(&state, &[4], 9229, Reach::Tailnet),
        ShareLink::Known(SharePhase::Private, None)
    );
    assert_eq!(
        link_in(&SharesState::default(), &[3], 5173, Reach::Tailnet),
        ShareLink::Off
    );
    let mut public = state.clone();
    let link = PublicLink {
        phase: SharePhase::Shared,
        address: Some("https://a".into()),
        asked_by: ShareAsker::Agent,
        problem: None,
        allow_at: None,
        settling: true,
    };
    let of = |state: &SharesState| link_in(state, &[3], 5173, Reach::Public);
    assert_eq!(of(&public), ShareLink::Unknown);
    public.shares[0].public = Some(link.clone());
    assert_eq!(
        of(&public),
        ShareLink::Known(SharePhase::Shared, Some("https://a".into()))
    );
    public.shares[0].public = Some(PublicLink {
        phase: SharePhase::Failed,
        address: None,
        problem: Some("They are off.".into()),
        allow_at: Some("https://b".into()),
        ..link
    });
    assert_eq!(
        of(&public),
        ShareLink::Refused("They are off. The user can allow them at https://b".into())
    );
    let problem = SharesState {
        problem: Some("It is off.".into()),
        ..state
    };
    assert_eq!(
        link_in(&problem, &[3], 5173, Reach::Tailnet),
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
    server_over(None, answer).await
}

/// [`server`], over TLS when it is given how.
async fn server_over(
    tls: Option<TlsAcceptor>,
    answer: impl Fn(&str, bool) -> String + Send + Sync + 'static,
) -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&asked);
    let answer = Arc::new(answer);
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let (answer, kept, tls) = (Arc::clone(&answer), Arc::clone(&kept), tls.clone());
            tokio::spawn(async move {
                match tls {
                    None => answer_one(socket, &*answer, &kept).await,
                    // What does not speak TLS is hung up on.
                    Some(tls) => {
                        if let Ok(socket) = tls.accept(socket).await {
                            answer_one(socket, &*answer, &kept).await;
                        }
                    }
                }
            });
        }
    });
    (at, asked)
}

async fn answer_one(
    mut socket: impl AsyncRead + AsyncWrite + Unpin,
    answer: &(impl Fn(&str, bool) -> String + ?Sized),
    kept: &Mutex<Vec<String>>,
) {
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        if socket.read_buf(&mut request).await.unwrap_or(0) == 0 {
            return;
        }
    }
    let request = String::from_utf8_lossy(&request).to_lowercase();
    let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
    lock(kept).push(path.clone());
    let said = answer(&path, request.contains(NAME));
    let _ = socket.write_all(said.as_bytes()).await;
    let _ = socket.shutdown().await;
}

fn http(status: &str, kind: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

const HTML: &str = "text/html; charset=utf-8";

async fn found(at: SocketAddr) -> Found {
    page::ask(at, format!("{NAME}:{}", at.port())).await
}

/// What a server of plain HTTP is.
async fn what(at: SocketAddr) -> Answer {
    let found = found(at).await;
    assert!(!found.secure);
    found.answer
}

#[tokio::test]
async fn a_server_that_speaks_tls_is_asked_the_same_over_it() {
    let tls = || Some(TlsAcceptor::from(tls_config()));
    let (page, asked) = server_over(tls(), |_, _| http("200 OK", HTML, "<p>hello")).await;
    let secure = |answer| Found {
        answer,
        secure: true,
    };
    assert_eq!(found(page).await, secure(Answer::Page));
    assert_eq!(*lock(&asked), ["/json/version", "/"]);
    let (debugger, _) = server_over(tls(), |_, _| {
        http(
            "200 OK",
            "application/json",
            r#"{ "Protocol-Version": "1.1" }"#,
        )
    })
    .await;
    assert_eq!(found(debugger).await, secure(Answer::Debugger));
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
