//! What is shared now, and what a look changes.
//!
//! A look reads the sessions' ports, asks each server it has not asked
//! before whether it is a page, ends the shares of servers that are gone and
//! shares what is to be shared. Everything timed is counted in looks, so a
//! test steps them.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use floti_protocol::channels::sessions::SessionResources;
use floti_protocol::channels::shares::{
    Share, ShareAsker, SharePhase, ShareScope, ShareSource, SharesState,
};
use tokio::task::JoinSet;

use super::page::Answer;
use super::{Ask as Wish, Checked, Held, Later, NotShared, Sharer, Shown, lock};
use crate::server::features::forwards::loopback_target;

/// Looks between two checks of the sharer while it can share (a minute), and
/// after a share that failed.
const CHECK_EVERY: u32 = 15;
/// Looks between two checks while it cannot, so that what the user puts right
/// is seen soon.
const RECHECK_EVERY: u32 = 5;
/// How often a server that did not answer yet is asked again, and no more:
/// one still building its first page.
const TRIES: u32 = 3;
/// What is added to the port of a server the tailnet already reaches, for the
/// address it is shared at.
const BESIDE: u32 = 10_000;
/// The lowest port such an address takes.
const LOWEST: u32 = 10_000;

/// A session's row id and a port of it.
type Key = (u64, u16);

type Ports = Box<dyn Fn() -> Later<Vec<SessionResources>> + Send>;
type Ask = Box<dyn Fn(SocketAddr, String) -> Later<Answer> + Send>;

pub(super) struct Book {
    sharer: Arc<dyn Sharer>,
    ports: Ports,
    ask: Ask,
    shown: Arc<Shown>,
    standing: Standing,
    /// Ports something of the user's own is served at.
    taken: Vec<u16>,
    /// Looks until the sharer is checked again.
    check_in: u32,
    servers: BTreeMap<Key, Server>,
    /// Ports not to be shared by themselves: stopped, for as long as their
    /// session runs, so that a server started again is not shared again.
    stopped: BTreeSet<Key>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Standing {
    Unchecked,
    Ready(String),
    Cannot(String),
}

/// A server a session runs.
struct Server {
    at: Seen,
    said: Said,
    /// Who asked for it.
    asked: Option<ShareAsker>,
    /// Whether the last try to share it failed.
    failed: bool,
    /// Looks to wait before it is asked, or shared, again.
    wait: u32,
    /// The port of its address, and what holds it there.
    held: Option<(u16, Box<dyn Held>)>,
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
    fn new(at: Seen) -> Self {
        Self {
            at,
            said: UNASKED,
            asked: None,
            failed: false,
            wait: 0,
            held: None,
        }
    }

    /// Whether it is to be shared: a page unless it was `stopped`, any other
    /// server when somebody asked for it.
    fn wanted(&self, stopped: bool) -> bool {
        match self.said {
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
        if self.held.is_some() {
            Some(SharePhase::Shared)
        } else if self.wanted(stopped) {
            Some(if self.failed {
                SharePhase::Failed
            } else {
                SharePhase::Starting
            })
        } else {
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
}

impl Book {
    pub fn new(sharer: Arc<dyn Sharer>, ports: Ports, ask: Ask, shown: Arc<Shown>) -> Self {
        Self {
            sharer,
            ports,
            ask,
            shown,
            standing: Standing::Unchecked,
            taken: Vec::new(),
            check_in: 0,
            servers: BTreeMap::new(),
            stopped: BTreeSet::new(),
        }
    }

    /// Ends every share and forgets every server, the state saying it is off.
    pub async fn close(&mut self) {
        let held = std::mem::take(&mut self.servers)
            .into_values()
            .filter_map(|server| server.held)
            .collect();
        end(held).await;
        self.standing = Standing::Unchecked;
        self.taken.clear();
        self.stopped.clear();
        self.check_in = 0;
        self.shown.show(SharesState::default(), None);
    }

    /// Takes a wish, after a look that saw the port if it is there, and does
    /// it in another.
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
                format!(
                    "Nothing of this session listens on port {port} at an address of this computer's own."
                )
            })?;
        let users = self.is_the_users(port);
        let server = self.servers.get_mut(&key).expect("just found");
        if let Some(by) = wish.share {
            if server.held.is_none() {
                if server.said == Said::Debugger {
                    return Err(format!(
                        "Port {port} is a debugger's, which is never shared: whoever opens it can run code on this computer."
                    ));
                }
                if users {
                    return Err(format!(
                        "Port {port} is already shared outside Floti, which leaves it as it is."
                    ));
                }
                // Asked again what it is: it may have been set right since.
                server.said = UNASKED;
                server.wait = 0;
                server.failed = false;
                server.asked = Some(by);
            }
            self.stopped.remove(&key);
        } else {
            server.asked = None;
            self.stopped.insert(key);
        }
        self.look().await;
        Ok(())
    }

    pub async fn look(&mut self) {
        self.check().await;
        if let Standing::Ready(name) = self.standing.clone() {
            self.settle((self.ports)().await).await;
            self.ask_servers(&name).await;
            // Those to be shared are told as such while that is done, unless
            // it could share nothing before: it may still not.
            if lock(&self.shown.state).problem.is_none() {
                self.tell();
            }
            self.share().await;
        }
        if let Standing::Cannot(_) = self.standing {
            self.end_where(|_, _| true).await;
        }
        self.tell();
    }

    /// Asks the sharer how it stands, when that is due.
    async fn check(&mut self) {
        if self.check_in > 0 {
            self.check_in -= 1;
            return;
        }
        let ours: Vec<u16> = self.held_ports();
        let sharer = Arc::clone(&self.sharer);
        let checked = tokio::task::spawn_blocking(move || sharer.check(&ours))
            .await
            .unwrap_or_else(|err| Checked::NoAnswer(err.to_string()));
        self.standing = match checked {
            Checked::Ready { name, taken } => {
                self.taken = taken;
                if self.standing != Standing::Ready(name.clone()) {
                    // Under another name, each address is another.
                    self.end_where(|_, _| true).await;
                }
                Standing::Ready(name)
            }
            Checked::Cannot(why) => Standing::Cannot(why),
            Checked::NoAnswer(why) if self.standing == Standing::Unchecked => Standing::Cannot(why),
            Checked::NoAnswer(_) => self.standing.clone(),
        };
        self.check_in = match self.standing {
            Standing::Ready(_) => CHECK_EVERY,
            _ => RECHECK_EVERY,
        };
        // What the user serves at a port of ours is theirs from now on.
        let taken = self.taken.clone();
        self.end_where(|_, server| {
            server
                .held
                .as_ref()
                .is_some_and(|(port, _)| taken.contains(port))
        })
        .await;
    }

    fn held_ports(&self) -> Vec<u16> {
        self.servers
            .values()
            .filter_map(|server| server.held.as_ref().map(|(port, _)| *port))
            .collect()
    }

    /// Takes the servers a pass saw: the ones gone go, and so does what was
    /// known of a port another process has now. A session whose ports could
    /// not be read keeps what it had.
    async fn settle(&mut self, pass: Vec<SessionResources>) {
        let mut seen: BTreeMap<Key, Seen> = BTreeMap::new();
        let mut unread: Vec<u64> = Vec::new();
        self.stopped
            .retain(|(session, _)| pass.iter().any(|running| running.id == *session));
        for session in pass {
            match servers_of(&session) {
                Some(servers) => {
                    seen.extend(servers.map(|(port, at)| ((session.id, port), at)));
                }
                None => unread.push(session.id),
            }
        }
        let same = |key: &Key, server: &Server| match seen.get(key) {
            Some(now) => {
                now.target == server.at.target
                    && now.beyond == server.at.beyond
                    && now.pids.iter().any(|pid| server.at.pids.contains(pid))
            }
            None => unread.contains(&key.0),
        };
        let gone: Vec<Key> = self
            .servers
            .iter()
            .filter(|(key, server)| !same(key, server))
            .map(|(key, _)| *key)
            .collect();
        let held = gone
            .iter()
            .filter_map(|key| self.servers.remove(key)?.held)
            .collect();
        end(held).await;
        for (key, at) in seen {
            self.servers
                .entry(key)
                .and_modify(|server| server.at.pids.clone_from(&at.pids))
                .or_insert_with(|| Server::new(at));
        }
    }

    /// Asks each server that has not said what it is, all at once.
    async fn ask_servers(&mut self, name: &str) {
        let mut asking = JoinSet::new();
        for (key, server) in &mut self.servers {
            let Said::Nothing { tries, .. } = server.said else {
                continue;
            };
            if tries >= TRIES {
                continue;
            }
            if server.wait > 0 {
                server.wait -= 1;
                continue;
            }
            let key = *key;
            let answer = (self.ask)(server.at.target, format!("{name}:{}", key.1));
            asking.spawn(async move { (key, answer.await) });
        }
        while let Some(answered) = asking.join_next().await {
            let Ok((key, answer)) = answered else {
                continue;
            };
            let Some(server) = self.servers.get_mut(&key) else {
                continue;
            };
            server.said = match (answer, server.said) {
                (Answer::Page, _) => Said::Page,
                (Answer::Refuses, _) => Said::Refuses,
                (Answer::Other, _) => Said::Other,
                (Answer::Debugger, _) => Said::Debugger,
                (Answer::NotYet | Answer::Silent, Said::Nothing { tries, .. }) => {
                    server.wait = 2 << tries;
                    Said::Nothing {
                        tries: tries + 1,
                        safe: answer == Answer::NotYet,
                    }
                }
                (Answer::NotYet | Answer::Silent, said) => said,
            };
        }
    }

    /// Shares what is to be shared and is not, and ends what is not to be.
    async fn share(&mut self) {
        let stopped = self.stopped.clone();
        self.end_where(|key, server| {
            !server.wanted(stopped.contains(key))
                || server.held.as_mut().is_some_and(|(_, held)| !held.alive())
        })
        .await;
        let wanted: Vec<Key> = self
            .servers
            .iter()
            .filter(|(key, server)| server.held.is_none() && server.wanted(stopped.contains(key)))
            .map(|(key, _)| *key)
            .collect();
        for key in wanted {
            if self.is_the_users(key.1) {
                continue;
            }
            let Some(server) = self.servers.get_mut(&key) else {
                continue;
            };
            if server.failed && server.wait > 0 {
                server.wait -= 1;
                continue;
            }
            let (target, beyond) = (server.at.target, server.at.beyond);
            let held_ports = self.held_ports();
            let Some(port) = self.address_port(key.1, beyond, &held_ports) else {
                continue;
            };
            let sharer = Arc::clone(&self.sharer);
            let shared = tokio::task::spawn_blocking(move || sharer.share(port, target))
                .await
                .unwrap_or_else(|err| Err(NotShared::This(err.to_string())));
            let server = self
                .servers
                .get_mut(&key)
                .expect("nothing took it out meanwhile");
            server.failed = shared.is_err();
            match shared {
                Ok(held) => server.held = Some((port, held)),
                Err(NotShared::Nothing(why)) => {
                    server.failed = false;
                    self.standing = Standing::Cannot(why);
                    self.check_in = RECHECK_EVERY;
                    return;
                }
                Err(NotShared::Taken) => {
                    server.failed = false;
                    self.taken.push(port);
                }
                Err(NotShared::This(why)) => {
                    server.wait = CHECK_EVERY;
                    log_line!("floti host: port {} was not shared: {why}", key.1);
                }
            }
        }
    }

    /// Whether the user serves `port` themselves.
    fn is_the_users(&self, port: u16) -> bool {
        self.taken.contains(&port)
    }

    /// The port a server on `port` is shared at: its own, unless it listens
    /// past loopback, where sharing would take the port from whoever opens it
    /// there now, or another of ours has it. Then the first free one from
    /// [`BESIDE`] above it.
    fn address_port(&self, port: u16, beyond: bool, held: &[u16]) -> Option<u16> {
        if !beyond && !held.contains(&port) {
            return Some(port);
        }
        let room = u32::from(u16::MAX) + 1 - LOWEST;
        (0..room)
            .filter_map(|step| {
                u16::try_from(LOWEST + (u32::from(port) + BESIDE - LOWEST + step) % room).ok()
            })
            .find(|port| {
                !held.contains(port) && !self.taken.contains(port) && self.sharer.free(*port)
            })
    }

    /// Ends the shares `which` picks.
    async fn end_where(&mut self, mut which: impl FnMut(&Key, &mut Server) -> bool) {
        let mut held = Vec::new();
        for (key, server) in &mut self.servers {
            if server.held.is_some() && which(key, server) {
                held.extend(server.held.take());
            }
        }
        end(held).await;
    }

    fn tell(&self) {
        let (name, problem) = match &self.standing {
            Standing::Unchecked => (None, None),
            Standing::Ready(name) => (Some(name), None),
            Standing::Cannot(why) => (None, Some(why.clone())),
        };
        let shares = name.map_or_else(Vec::new, |name| {
            self.servers
                .iter()
                .filter_map(|(key, server)| {
                    let (session, port) = key;
                    let phase = server.phase(self.stopped.contains(key))?;
                    if server.held.is_none() && self.is_the_users(*port) {
                        return None;
                    }
                    Some(Share {
                        source: ShareSource::SessionPort {
                            session: *session,
                            port: *port,
                        },
                        scope: ShareScope::Tailnet,
                        phase,
                        address: server
                            .held
                            .as_ref()
                            .map(|(at, _)| format!("https://{name}:{at}")),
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
            name.cloned(),
        );
    }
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

/// Ends shares, off the runtime's workers: each waits for a process.
async fn end(held: Vec<(u16, Box<dyn Held>)>) {
    if !held.is_empty() {
        let _ = tokio::task::spawn_blocking(move || drop(held)).await;
    }
}
