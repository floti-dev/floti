//! What is shared now, and what a look changes.
//!
//! A look reads the sessions' ports, forgets the servers that are gone and
//! ends their shares. Everything that waits on something else (a server
//! saying what it is, the sharer's commands) runs beside it and is taken in
//! by [`Book::apply`] when it is done, so nothing slow puts off the next
//! look. Everything timed is counted in looks, so a test steps them.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use floti_protocol::channels::sessions::SessionResources;
use floti_protocol::channels::shares::{
    Share, ShareAsker, SharePhase, ShareScope, ShareSource, SharesState,
};
use tokio::task::JoinSet;

use super::page::{Answer, Found};
use super::stopped::Stopped;
use super::{Ask as Wish, Checked, Held, Later, NotShared, Sharer, Shown, Target, lock};
use crate::platform::process_table::PortRow;
use crate::server::features::forwards::loopback_target;
use crate::server::features::resources::Pass;

/// Looks between two checks of the sharer while it can share (a minute), and
/// after a share that failed.
const CHECK_EVERY: u64 = 16;
/// Looks between two checks while it cannot, so that what the user puts right
/// is seen soon.
const RECHECK_EVERY: u64 = 6;
/// How often a server that did not answer yet is asked again, and no more:
/// one still building its first page.
const TRIES: u32 = 3;
/// Looks in a row that may fail to see whose a port is before its share ends.
const BLIND: u32 = 2;
/// Looks a share may take to be listed.
const LISTED_WITHIN: u32 = 3;
/// How long it is before it is looked again whether a share is listed.
const LIST_EVERY: Duration = Duration::from_millis(100);
/// How long a pass may take before the look goes without it.
const PASS_WITHIN: Duration = Duration::from_secs(4);
/// What is added to the port of a server the tailnet already reaches, for the
/// address it is shared at.
const BESIDE: u32 = 10_000;
/// The lowest port such an address takes.
const LOWEST: u32 = 10_000;

/// A session's row id and a port of it.
pub(super) type Key = (u64, u16);

type Ports = Box<dyn Fn() -> Later<Pass> + Send>;
type Ask = Box<dyn Fn(SocketAddr, String) -> Later<Found> + Send>;

pub(super) struct Book {
    sharer: Arc<dyn Sharer>,
    ports: Ports,
    ask: Ask,
    shown: Arc<Shown>,
    standing: Standing,
    /// It could share nothing at the last try, and is trying again: that is
    /// told until one share stands.
    doubt: bool,
    /// Ports something of the user's own is served at.
    taken: Vec<u16>,
    /// Every listener on this computer, as the last pass had them.
    listening: Arc<[PortRow]>,
    /// How many looks there have been.
    looks: u64,
    /// The look from which the sharer is checked again.
    check_at: u64,
    servers: BTreeMap<Key, Server>,
    /// Ports not to be shared by themselves.
    stopped: Stopped,
    /// The last number a server was given.
    numbers: u64,
    /// What is being found out. Dropped, it is of no use to anybody.
    asking: JoinSet<Learnt>,
    checking: bool,
    listing: bool,
    /// The shares being started and ended. Never dropped with one in it while
    /// sharing goes off: what was started is ended first.
    moving: JoinSet<Moved>,
    /// How many of those are ending.
    ending: usize,
}

/// Something that ran beside the looks and is done.
pub(super) enum Done {
    Learnt(Learnt),
    Moved(Moved),
    /// It failed outright, saying nothing.
    Broke,
}

pub(super) enum Learnt {
    Checked(Checked),
    /// What the server of this number said it is.
    Said(Key, u64, Found),
    /// The ports commands share at, or `None` when that could not be read.
    Listed(Option<Vec<u16>>),
}

pub(super) enum Moved {
    Started(Key, u64, u16, Result<Box<dyn Held>, NotShared>),
    /// One that was never listed has ended.
    Failed(Key, u16, NotShared),
    Ended,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Standing {
    Unchecked,
    Ready(String),
    Cannot(String),
}

/// A server a session runs.
struct Server {
    /// Another one whenever what is under way for it no longer counts.
    number: u64,
    at: Seen,
    /// Whether a program outside the session answers at its target.
    contested: bool,
    /// Looks in a row that could not see whose the port is.
    blind: u32,
    said: Said,
    /// Whether it speaks TLS.
    secure: bool,
    /// Whether it is being asked what it is.
    being_asked: bool,
    /// Who asked for it.
    asked: Option<ShareAsker>,
    /// Whether the last try to share it failed.
    failed: bool,
    /// The look from which it is asked, or shared, again.
    not_before: u64,
    link: Link,
}

/// How far the share of a server is, with the port of its address.
enum Link {
    None,
    /// Its command is being started, for as long as somebody holds this.
    Starting(
        u16,
        #[expect(dead_code, reason = "the start only asks whether it is still held")] Arc<()>,
    ),
    /// Its command runs, and is not listed yet, after this many looks.
    Unlisted(u16, Box<dyn Held>, u32),
    Up(u16, Box<dyn Held>),
    /// It was not listed, and is ending.
    Failing(u16),
}

impl Link {
    fn port(&self) -> Option<u16> {
        match self {
            Self::None => None,
            Self::Starting(port, _)
            | Self::Unlisted(port, ..)
            | Self::Up(port, _)
            | Self::Failing(port) => Some(*port),
        }
    }
}

/// Where a pass saw a server.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    pids: Vec<u32>,
    /// The loopback address it is reached at.
    target: SocketAddr,
    /// Whether it also listens past loopback, where the tailnet may reach it
    /// already.
    beyond: bool,
}

/// What a server is, as far as it has said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    /// Not yet, after this many tries. `safe` once it is known to be no
    /// debugger.
    Nothing {
        tries: u32,
        safe: bool,
    },
    Page,
    /// Something, but not under this computer's name.
    Refuses,
    /// Something else.
    Other,
    /// It is a debugger, whoever asks for it.
    Debugger,
}

const UNASKED: Said = Said::Nothing {
    tries: 0,
    safe: false,
};

impl Server {
    fn new(number: u64, at: Seen) -> Self {
        Self {
            number,
            at,
            contested: false,
            blind: 0,
            said: UNASKED,
            secure: false,
            being_asked: false,
            asked: None,
            failed: false,
            not_before: 0,
            link: Link::None,
        }
    }

    /// What is under way for it no longer counts: a start is called off, and
    /// what it was asked is asked again.
    fn renew(&mut self, number: u64) {
        self.number = number;
        self.being_asked = false;
        if let Link::Starting(..) = self.link {
            self.link = Link::None;
        }
    }

    /// Whether its port is known to lead to it and to no other program.
    fn is_known(&self) -> bool {
        !self.contested && self.blind < BLIND
    }

    /// Whether it is to be shared: a page unless it was `stopped`, any other
    /// server when somebody asked for it.
    fn wanted(&self, stopped: bool) -> bool {
        self.is_known()
            && match self.said {
                Said::Page => !stopped,
                // One that takes too long to answer is asked for all the same,
                // once it has had its tries.
                Said::Nothing { tries, safe } => self.asked.is_some() && safe && tries >= TRIES,
                Said::Other => self.asked.is_some(),
                Said::Refuses | Said::Debugger => false,
            }
    }

    /// How far it is, or nothing while it has not said what it is.
    fn phase(&self, stopped: bool) -> Option<SharePhase> {
        if let Link::Up(..) = self.link {
            return Some(SharePhase::Shared);
        }
        if self.wanted(stopped) {
            return Some(if self.failed {
                SharePhase::Failed
            } else {
                SharePhase::Starting
            });
        }
        if !self.is_known() {
            return Some(if stopped {
                SharePhase::Stopped
            } else {
                SharePhase::Failed
            });
        }
        match self.said {
            Said::Nothing { tries, .. } if tries < TRIES => {
                self.asked.map(|_| SharePhase::Starting)
            }
            Said::Page => Some(SharePhase::Stopped),
            Said::Refuses => Some(SharePhase::Refused),
            Said::Debugger => Some(SharePhase::Debugger),
            Said::Nothing { .. } | Said::Other => Some(SharePhase::Private),
        }
    }
}

impl Book {
    pub fn new(
        sharer: Arc<dyn Sharer>,
        ports: Ports,
        ask: Ask,
        stopped: Stopped,
        shown: Arc<Shown>,
    ) -> Self {
        Self {
            sharer,
            ports,
            ask,
            shown,
            standing: Standing::Unchecked,
            doubt: false,
            taken: Vec::new(),
            listening: Arc::default(),
            looks: 0,
            check_at: 0,
            servers: BTreeMap::new(),
            stopped,
            numbers: 0,
            asking: JoinSet::new(),
            checking: false,
            listing: false,
            moving: JoinSet::new(),
            ending: 0,
        }
    }

    /// Ends every share, one being started too, and forgets every server, the
    /// state saying it is off.
    pub async fn close(&mut self) {
        self.asking = JoinSet::new();
        // A start under way is called off here, and one too far along is
        // ended as soon as it is there.
        for (_, server) in std::mem::take(&mut self.servers) {
            self.end(server.link);
        }
        while let Some(moved) = self.moving.join_next().await {
            if let Ok(Moved::Started(.., Ok(held))) = moved {
                self.end(Link::Up(0, held));
            }
        }
        self.standing = Standing::Unchecked;
        self.doubt = false;
        self.taken.clear();
        self.listening = Arc::default();
        self.check_at = 0;
        self.checking = false;
        self.listing = false;
        self.ending = 0;
        self.shown.show(SharesState::default(), None);
    }

    /// Takes a wish, after a look that saw the port if it is there. What is
    /// to be shared is so later, and what is to end has ended.
    pub async fn ask(&mut self, wish: &Wish) -> Result<(), String> {
        self.look().await;
        if let Standing::Cannot(why) = &self.standing {
            return Err(why.clone());
        }
        let port = wish.port;
        let key = wish
            .sessions
            .iter()
            .map(|session| (*session, port))
            .find(|key| self.servers.contains_key(key))
            .ok_or_else(|| {
                format!("No server of this session listens on port {port} on localhost.")
            })?;
        let users = self.is_the_users(port);
        let server = self.servers.get_mut(&key).expect("just found");
        if let Some(by) = wish.share {
            if let Link::None = server.link {
                if server.said == Said::Debugger {
                    return Err(format!(
                        "Port {port} is a debugger's, which is never shared: whoever opens it can run code on this computer."
                    ));
                }
                if server.contested {
                    return Err(format!(
                        "Port {port} is not shared: another program answers at it on localhost, in place of this session's server. Use another port."
                    ));
                }
                if users {
                    return Err(format!(
                        "Port {port} is already shared outside Floti, which leaves it as it is."
                    ));
                }
                // Asked again what it is: it may have been set right since.
                server.said = UNASKED;
                server.not_before = 0;
                server.failed = false;
                server.asked = Some(by);
            }
            self.stopped.remove(&key);
        } else {
            server.asked = None;
            self.stopped.insert(key);
        }
        self.act();
        while self.ending > 0 {
            let done = self.next().await;
            self.apply(done);
        }
        self.tell();
        Ok(())
    }

    /// Sees whose the ports are, and does what follows from it.
    pub async fn look(&mut self) {
        self.looks += 1;
        let due = self.looks >= self.check_at;
        if let Standing::Ready(_) = self.standing {
            // Not while a share starts or ends: what is listed could not be
            // told from the user's own.
            if due && !self.checking && self.moving.is_empty() {
                self.checking = true;
                let (sharer, ours) = (Arc::clone(&self.sharer), self.ports_of_ours());
                self.asking
                    .spawn_blocking(move || Learnt::Checked(sharer.check(&ours)));
            }
        } else if due {
            // Nothing is shared, so there is nothing to look after meanwhile.
            let sharer = Arc::clone(&self.sharer);
            let checked = tokio::task::spawn_blocking(move || sharer.check(&[]))
                .await
                .unwrap_or_else(|err| Checked::NoAnswer(err.to_string()));
            self.checked(checked);
        }
        if let Standing::Ready(_) = self.standing {
            let pass = tokio::time::timeout(PASS_WITHIN, (self.ports)()).await;
            self.settle(pass.ok());
            self.count_unlisted();
            self.act();
        }
        self.tell();
    }

    /// Whether something runs beside the looks.
    pub fn is_busy(&self) -> bool {
        !self.asking.is_empty() || !self.moving.is_empty()
    }

    /// What is done next of what runs beside the looks. Nothing is lost when
    /// this is dropped while it waits.
    pub async fn next(&mut self) -> Done {
        tokio::select! {
            Some(moved) = self.moving.join_next() => moved.map_or(Done::Broke, Done::Moved),
            Some(learnt) = self.asking.join_next() => learnt.map_or(Done::Broke, Done::Learnt),
            else => std::future::pending().await,
        }
    }

    /// Takes in what is done, and does what follows from it.
    pub fn apply(&mut self, done: Done) {
        match done {
            Done::Learnt(Learnt::Checked(checked)) => {
                self.checking = false;
                self.checked(checked);
            }
            Done::Learnt(Learnt::Said(key, number, found)) => self.said(key, number, found),
            Done::Learnt(Learnt::Listed(ports)) => {
                self.listing = false;
                self.listed(&ports.unwrap_or_default());
            }
            Done::Moved(Moved::Started(key, number, port, started)) => {
                self.started(key, number, port, started);
            }
            Done::Moved(Moved::Failed(key, port, why)) => {
                if let Some(server) = self.servers.get_mut(&key)
                    && matches!(server.link, Link::Failing(_))
                {
                    server.link = Link::None;
                    self.failed(key, port, why);
                }
            }
            Done::Moved(Moved::Ended) => self.ending -= 1,
            Done::Broke => {
                self.checking = false;
                self.listing = false;
                self.ending = self.ending.min(self.moving.len());
                for server in self.servers.values_mut() {
                    server.being_asked = false;
                }
            }
        }
        self.act();
        self.tell();
    }

    /// Takes how the sharer stands.
    fn checked(&mut self, checked: Checked) {
        self.standing = match checked {
            Checked::Ready { name, taken } => {
                self.taken = taken;
                if self.standing != Standing::Ready(name.clone()) {
                    // Under another name, each address is another.
                    self.end_where(|_| true);
                }
                Standing::Ready(name)
            }
            Checked::Cannot(why) => Standing::Cannot(why),
            Checked::NoAnswer(why) if self.standing == Standing::Unchecked => Standing::Cannot(why),
            Checked::NoAnswer(_) => self.standing.clone(),
        };
        if let Standing::Ready(_) = self.standing {
            self.check_at = self.looks + CHECK_EVERY;
            // What the user serves at a port of ours is theirs from now on.
            let taken = self.taken.clone();
            self.end_where(|port| taken.contains(&port));
        } else {
            self.doubt = false;
            self.check_at = self.looks + RECHECK_EVERY;
            self.end_where(|_| true);
        }
    }

    /// The ports shares of ours have, or are getting.
    fn ports_of_ours(&self) -> Vec<u16> {
        self.servers
            .values()
            .filter_map(|server| server.link.port())
            .collect()
    }

    /// Takes the servers a pass saw, or did not see in time: the ones gone
    /// go, and so does what was known of a port another process has now. One
    /// whose port could not be read keeps what it had, for a look.
    fn settle(&mut self, pass: Option<Pass>) {
        let Some(Pass {
            sessions,
            listening,
        }) = pass
        else {
            for server in self.servers.values_mut() {
                server.blind += 1;
            }
            return;
        };
        let running: Vec<u64> = sessions.iter().map(|session| session.id).collect();
        self.stopped.keep(&running);
        let mut seen: BTreeMap<Key, Seen> = BTreeMap::new();
        let mut unread: Vec<u64> = Vec::new();
        for session in &sessions {
            match listening.as_ref().and_then(|_| servers_of(session)) {
                Some(servers) => {
                    seen.extend(servers.map(|(port, at)| ((session.id, port), at)));
                }
                None => unread.push(session.id),
            }
        }
        if let Some(listening) = listening {
            self.listening = listening;
        }
        for (key, mut server) in std::mem::take(&mut self.servers) {
            let same = match seen.remove(&key) {
                Some(now)
                    if now.target == server.at.target
                        && now.beyond == server.at.beyond
                        && now.pids.iter().any(|pid| server.at.pids.contains(pid)) =>
                {
                    server.at = now;
                    server.blind = 0;
                    true
                }
                Some(now) => {
                    seen.insert(key, now);
                    false
                }
                None => {
                    server.blind += 1;
                    unread.contains(&key.0)
                }
            };
            if same {
                self.servers.insert(key, server);
            } else {
                self.end(server.link);
            }
        }
        for (key, at) in seen {
            self.numbers += 1;
            self.servers.insert(key, Server::new(self.numbers, at));
        }
        for server in self.servers.values_mut() {
            let contested = another_answers(&server.at, &self.listening);
            if contested {
                // What answered may have been the other program.
                self.numbers += 1;
                server.renew(self.numbers);
                server.said = UNASKED;
                server.not_before = 0;
            }
            server.contested = contested;
        }
    }

    /// Gives up on the commands that go on without their share being listed.
    fn count_unlisted(&mut self) {
        for (key, server) in &mut self.servers {
            if let Link::Unlisted(_, _, looks) = &mut server.link {
                *looks += 1;
                if *looks > LISTED_WITHIN {
                    fail(&mut self.moving, *key, &mut server.link);
                }
            }
        }
    }

    fn said(&mut self, key: Key, number: u64, Found { answer, secure }: Found) {
        let looks = self.looks;
        let Some(server) = self
            .servers
            .get_mut(&key)
            .filter(|server| server.number == number)
        else {
            return;
        };
        server.being_asked = false;
        server.secure = secure;
        server.said = match (answer, server.said) {
            (Answer::Page, _) => Said::Page,
            (Answer::Refuses, _) => Said::Refuses,
            (Answer::Other, _) => Said::Other,
            (Answer::Debugger, _) => Said::Debugger,
            (Answer::NotYet | Answer::Silent, Said::Nothing { tries, .. }) => {
                server.not_before = looks + (2 << tries) + 1;
                Said::Nothing {
                    tries: tries + 1,
                    safe: answer == Answer::NotYet,
                }
            }
            (Answer::NotYet | Answer::Silent, said) => said,
        };
    }

    fn listed(&mut self, ports: &[u16]) {
        for server in self.servers.values_mut() {
            server.link = match std::mem::replace(&mut server.link, Link::None) {
                Link::Unlisted(port, held, _) if ports.contains(&port) => {
                    server.failed = false;
                    Link::Up(port, held)
                }
                link => link,
            };
        }
    }

    fn started(
        &mut self,
        key: Key,
        number: u64,
        port: u16,
        started: Result<Box<dyn Held>, NotShared>,
    ) {
        let server = self
            .servers
            .get_mut(&key)
            .filter(|server| server.number == number && matches!(server.link, Link::Starting(..)));
        match (server, started) {
            (Some(server), Ok(held)) => server.link = Link::Unlisted(port, held, 0),
            (Some(server), Err(why)) => {
                server.link = Link::None;
                self.failed(key, port, why);
            }
            // Nobody wants it any more.
            (None, Ok(held)) => self.end(Link::Up(port, held)),
            (None, Err(_)) => {}
        }
    }

    /// The share of `key` at `port` came to nothing.
    fn failed(&mut self, key: Key, port: u16, why: NotShared) {
        match why {
            NotShared::Nothing(why) => {
                self.standing = Standing::Cannot(why);
                self.doubt = true;
                self.check_at = self.looks + RECHECK_EVERY;
                self.end_where(|_| true);
            }
            NotShared::Taken => self.taken.push(port),
            NotShared::This(why) => {
                if let Some(server) = self.servers.get_mut(&key) {
                    server.failed = true;
                    server.not_before = self.looks + CHECK_EVERY;
                }
                log_line!("floti host: port {} was not shared: {why}", key.1);
            }
        }
    }

    /// Sets going what is to be, as far as is known now: ends what is not to
    /// be shared, asks the servers that have not said what they are, and
    /// starts what is to be shared.
    fn act(&mut self) {
        let Standing::Ready(name) = self.standing.clone() else {
            return;
        };
        let mut over = Vec::new();
        for (key, server) in &mut self.servers {
            if !server.wanted(self.stopped.has(key)) {
                if let Link::Starting(..) = server.link {
                    self.numbers += 1;
                    server.renew(self.numbers);
                }
                if let Link::Unlisted(..) | Link::Up(..) = server.link {
                    over.push(std::mem::replace(&mut server.link, Link::None));
                }
            }
            let ended = match &mut server.link {
                Link::Unlisted(_, held, _) | Link::Up(_, held) => !held.alive(),
                _ => false,
            };
            match server.link {
                Link::Unlisted(..) if ended => {
                    fail(&mut self.moving, *key, &mut server.link);
                }
                Link::Up(..) if ended => {
                    // Not again at once: it could end as soon as it is up.
                    server.not_before = self.looks + 1;
                    over.push(std::mem::replace(&mut server.link, Link::None));
                }
                _ => {}
            }
        }
        for link in over {
            self.end(link);
        }
        for (key, server) in &mut self.servers {
            if let Said::Nothing { tries, .. } = server.said
                && tries < TRIES
                && !server.being_asked
                && server.is_known()
                && self.looks >= server.not_before
            {
                server.being_asked = true;
                let (key, number) = (*key, server.number);
                let found = (self.ask)(server.at.target, format!("{name}:{}", key.1));
                self.asking
                    .spawn(async move { Learnt::Said(key, number, found.await) });
            }
        }
        self.start();
        let unlisted = |server: &Server| matches!(server.link, Link::Unlisted(..));
        if !self.listing && self.servers.values().any(unlisted) {
            self.listing = true;
            let sharer = Arc::clone(&self.sharer);
            self.asking.spawn(async move {
                tokio::time::sleep(LIST_EVERY).await;
                let listed = tokio::task::spawn_blocking(move || sharer.listed()).await;
                Learnt::Listed(listed.ok().flatten())
            });
        }
    }

    /// Starts what is to be shared and is not. Not while the sharer is
    /// checked, which could not tell it from the user's own, or while another
    /// ends, whose port it may take.
    fn start(&mut self) {
        if self.checking || self.ending > 0 {
            return;
        }
        let wanted: Vec<Key> = self
            .servers
            .iter()
            .filter(|(key, server)| {
                matches!(server.link, Link::None)
                    && server.wanted(self.stopped.has(key))
                    && self.looks >= server.not_before
                    && !self.is_the_users(key.1)
            })
            .map(|(key, _)| *key)
            .collect();
        for key in wanted {
            let ours = self.ports_of_ours();
            let server = &self.servers[&key];
            let target = Target {
                at: server.at.target,
                secure: server.secure,
            };
            let Some(port) = self.address_port(key.1, server.at.beyond, &ours) else {
                continue;
            };
            let number = server.number;
            let still = Arc::new(());
            let wanted = Arc::downgrade(&still);
            if let Some(server) = self.servers.get_mut(&key) {
                server.link = Link::Starting(port, still);
            }
            let sharer = Arc::clone(&self.sharer);
            self.moving.spawn_blocking(move || {
                let started = sharer.start(port, target, &|| wanted.strong_count() > 0);
                Moved::Started(key, number, port, started)
            });
        }
    }

    /// Whether the user serves `port` themselves.
    fn is_the_users(&self, port: u16) -> bool {
        self.taken.contains(&port)
    }

    /// The port a server on `port` is shared at: its own, unless it listens
    /// past loopback, where sharing would take the port from whoever opens it
    /// there now, or another of `ours` has it. Then the first one from
    /// [`BESIDE`] above it that nothing listens on.
    fn address_port(&self, port: u16, beyond: bool, ours: &[u16]) -> Option<u16> {
        if !beyond && !ours.contains(&port) {
            return Some(port);
        }
        let free = |port: &u16| {
            !ours.contains(port)
                && !self.taken.contains(port)
                && !self.listening.iter().any(|row| row.port == *port)
        };
        let room = u32::from(u16::MAX) + 1 - LOWEST;
        (0..room)
            .filter_map(|step| {
                u16::try_from(LOWEST + (u32::from(port) + BESIDE - LOWEST + step) % room).ok()
            })
            .find(free)
    }

    /// Ends a share, off the runtime's workers: it waits for a process. One
    /// being started is called off.
    fn end(&mut self, link: Link) {
        if let Link::Unlisted(_, held, _) | Link::Up(_, held) = link {
            self.ending += 1;
            self.moving.spawn_blocking(move || {
                drop(held);
                Moved::Ended
            });
        }
    }

    /// Ends the shares at the ports `which` picks.
    fn end_where(&mut self, which: impl Fn(u16) -> bool) {
        let mut over = Vec::new();
        for server in self.servers.values_mut() {
            if matches!(server.link, Link::Failing(_)) || !server.link.port().is_some_and(&which) {
                continue;
            }
            self.numbers += 1;
            over.push(std::mem::replace(&mut server.link, Link::None));
            server.renew(self.numbers);
        }
        for link in over {
            self.end(link);
        }
    }

    /// Tells clients how it is now. Not while a share ends: it is said to be
    /// gone once it is.
    fn tell(&mut self) {
        if self.ending > 0 {
            return;
        }
        let (name, problem) = match &self.standing {
            Standing::Unchecked => (None, None),
            Standing::Ready(name) => (Some(name.clone()), None),
            Standing::Cannot(why) => (None, Some(why.clone())),
        };
        if name.is_some() && self.doubt {
            // Trying again: whether it can is known once one is up.
            let trying = self.servers.iter().any(|(key, server)| {
                server.phase(self.stopped.has(key)) == Some(SharePhase::Starting)
                    && !self.is_the_users(key.1)
            });
            if trying && lock(&self.shown.state).problem.is_some() {
                return;
            }
            self.doubt = false;
        }
        let shares = name.as_ref().map_or_else(Vec::new, |name| {
            self.servers
                .iter()
                .filter_map(|(key, server)| {
                    let (session, port) = key;
                    let phase = server.phase(self.stopped.has(key))?;
                    if matches!(server.link, Link::None) && self.is_the_users(*port) {
                        return None;
                    }
                    Some(Share {
                        source: ShareSource::SessionPort {
                            session: *session,
                            port: *port,
                        },
                        scope: ShareScope::Tailnet,
                        phase,
                        address: match &server.link {
                            Link::Up(at, _) => Some(format!("https://{name}:{at}")),
                            _ => None,
                        },
                        asked_by: server.asked,
                    })
                })
                .collect()
        });
        self.shown.show(
            SharesState {
                on: true,
                problem,
                shares,
            },
            name,
        );
    }
}

/// Ends the command of a `link` that was not listed, to say why in
/// [`Moved::Failed`].
fn fail(moving: &mut JoinSet<Moved>, key: Key, link: &mut Link) {
    let port = link.port().unwrap_or_default();
    if let Link::Unlisted(_, mut held, _) = std::mem::replace(link, Link::Failing(port)) {
        moving.spawn_blocking(move || Moved::Failed(key, port, held.why()));
    }
}

/// Whether a program that is not the server `at` answers at its target. A
/// connection goes to whoever is bound to that very address, and only
/// without one to who is bound to every address: Windows and macOS let two
/// programs listen on one port in those two ways.
fn another_answers(at: &Seen, listening: &[PortRow]) -> bool {
    let target = at.target.ip();
    let bound = |to: &dyn Fn(IpAddr) -> bool| -> Vec<u32> {
        listening
            .iter()
            .filter(|row| row.port == at.target.port())
            .filter(|row| {
                row.address
                    .as_deref()
                    .and_then(|address| address.parse::<IpAddr>().ok())
                    .is_some_and(|address| to(address.to_canonical()))
            })
            .map(|row| row.pid)
            .collect()
    };
    let mut answers = bound(&|address| address == target);
    if answers.is_empty() {
        answers =
            bound(&|address| address.is_unspecified() && address.is_ipv4() == target.is_ipv4());
    }
    answers.iter().any(|pid| !at.pids.contains(pid))
}

/// The servers of a session's own process tree that this computer's loopback
/// reaches, or `None` when its ports could not be read.
fn servers_of(session: &SessionResources) -> Option<impl Iterator<Item = (u16, Seen)> + use<>> {
    let mut held: BTreeMap<u16, (Vec<u32>, Vec<String>)> = BTreeMap::new();
    for port in session.ports.as_ref()? {
        let (pids, addresses) = held.entry(port.port).or_default();
        pids.push(port.pid);
        addresses.extend(port.addresses.iter().cloned());
    }
    Some(held.into_iter().filter_map(|(port, (pids, addresses))| {
        let target = loopback_target(&addresses, port)?;
        let beyond = addresses
            .iter()
            .filter_map(|address| address.parse::<IpAddr>().ok())
            .any(|address| !address.is_loopback());
        Some((
            port,
            Seen {
                pids,
                target,
                beyond,
            },
        ))
    }))
}
