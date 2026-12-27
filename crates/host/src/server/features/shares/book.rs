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
    PublicLink, Share, ShareAsker, SharePhase, ShareScope, ShareSource, SharesState,
};
use tokio::task::JoinSet;

use super::page::{Answer, Found};
use super::pages::{Fronts, Pages, Pending, TAILNET_PORT, TAILNET_PORTS};
use super::stopped::Stopped;
use super::{
    ArtifactAsk, Ask as Wish, Checked, Did, Held, Later, NotShared, PublicPorts, Reach, Sharer,
    Shown, Target, Want, lock,
};
use crate::platform::process_table::PortRow;
use crate::server::features::artifacts::Door;
use crate::server::features::forwards::loopback_target;
use crate::server::features::resources::Pass;

/// Looks between two checks of the sharer while it can share (a minute), and
/// after a share that failed.
pub(super) const CHECK_EVERY: u64 = 16;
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

/// Looks for which a new public link may not open yet: its name takes up to a
/// minute to be known everywhere.
pub(super) const SETTLES: u64 = 15;

const PUBLIC_IS_OFF: &str = "Public links are off in your tailnet.";
const PUBLIC_IS_FULL: &str = "All public ports are in use.";

/// A session's row id and a port of it.
pub(super) type Key = (u64, u16);

/// Whose a link is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    /// A session's server.
    Server(Key),
    /// Every artifact linked for its reach.
    Artifacts,
}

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
    /// The artifacts' links.
    fronts: Fronts,
    /// Ports not to be shared by themselves.
    stopped: Stopped,
    /// The last number a server was given.
    numbers: u64,
    /// The links whose command is being started, or ended for having failed:
    /// one that is no longer wanted too, until it is gone.
    under_way: Vec<(Owner, Reach)>,
    /// When the public link of a port was last stopped, by an ask's count.
    called_off: BTreeMap<u16, u64>,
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
    /// Where commands share, or `None` when that could not be read.
    Listed(Option<Vec<(u16, Reach)>>),
}

pub(super) enum Moved {
    /// A start, by its number, and the port it was at.
    Started(Owner, Reach, u64, u16, Result<Box<dyn Held>, NotShared>),
    /// One that was never listed has ended.
    Failed(Owner, Reach, u16, NotShared),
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
    /// Its link on the tailnet.
    link: Link,
    public: Public,
}

/// A server's public link. It is made for one ask, by somebody: whatever ends
/// it ends the ask, so that it never comes back by itself.
#[derive(Default)]
struct Public {
    /// Who asked for it, while it stands or is being made.
    asked: Option<ShareAsker>,
    /// The agents' asks it is there for, by their count: it goes once all of
    /// them are taken back. None is, if the user asked.
    asks: Vec<u64>,
    /// The ports it may have.
    ports: Vec<u16>,
    link: Link,
    /// The look at which it was up.
    up_at: u64,
    /// Why it is not, after an ask that came to nothing or has ended.
    over: Option<Over>,
}

pub(super) struct Over {
    pub asked: ShareAsker,
    pub phase: SharePhase,
    pub problem: Option<String>,
    pub allow_at: Option<String>,
}

impl Over {
    /// An ask by `asked` where the user's account lets no public link be made.
    fn not_allowed(asked: ShareAsker, page: Option<&String>) -> Self {
        Self {
            asked,
            phase: SharePhase::Failed,
            problem: Some(PUBLIC_IS_OFF.to_owned()),
            allow_at: page.cloned(),
        }
    }
}

impl Public {
    /// The ask is over, with why.
    fn end(&mut self, phase: SharePhase, problem: Option<&str>) {
        if let Some(asked) = self.asked.take() {
            self.over = Some(Over {
                asked,
                phase,
                problem: problem.map(str::to_owned),
                allow_at: None,
            });
        }
    }

    fn is_up(&self) -> bool {
        matches!(self.link, Link::Up(..))
    }

    fn told(&self, name: &str, looks: u64) -> Option<PublicLink> {
        if let Some(asked_by) = self.asked {
            let address = self.link.address(name);
            return Some(PublicLink {
                phase: if address.is_some() {
                    SharePhase::Shared
                } else {
                    SharePhase::Starting
                },
                settling: address.is_some() && looks < self.up_at + SETTLES,
                address,
                asked_by,
                problem: None,
                allow_at: None,
            });
        }
        let over = self.over.as_ref()?;
        Some(PublicLink {
            phase: over.phase,
            address: None,
            asked_by: over.asked,
            problem: over.problem.clone(),
            allow_at: over.allow_at.clone(),
            settling: false,
        })
    }
}

/// A command that leads to a listener of the host's, which stays open until
/// the command has ended: nobody else gets its port while visitors are led
/// there.
struct Leading {
    held: Box<dyn Held>,
    /// Dropped after it.
    _to: Arc<Door>,
}

impl Held for Leading {
    fn alive(&mut self) -> bool {
        self.held.alive()
    }

    fn why(&mut self) -> NotShared {
        self.held.why()
    }
}

/// How far a link is, with the port of its address.
#[derive(Default)]
pub(super) enum Link {
    #[default]
    None,
    /// Its command is being started, by this number, for as long as somebody
    /// holds the last.
    Starting(
        u16,
        u64,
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
            Self::Starting(port, ..)
            | Self::Unlisted(port, ..)
            | Self::Up(port, _)
            | Self::Failing(port) => Some(*port),
        }
    }

    /// Where it opens, once it is up.
    pub fn address(&self, name: &str) -> Option<String> {
        match self {
            Self::Up(443, _) => Some(format!("https://{name}")),
            Self::Up(port, _) => Some(format!("https://{name}:{port}")),
            _ => None,
        }
    }

    fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// Whether it is up from now on, being `listed` for `reach` at last.
    fn is_listed_in(&mut self, listed: &[(u16, Reach)], reach: Reach) -> bool {
        match std::mem::take(self) {
            Self::Unlisted(port, held, _) if listed.contains(&(port, reach)) => {
                *self = Self::Up(port, held);
                true
            }
            other => {
                *self = other;
                false
            }
        }
    }

    /// Whether its command has ended by itself.
    fn has_ended(&mut self) -> bool {
        match self {
            Self::Unlisted(_, held, _) | Self::Up(_, held) => !held.alive(),
            _ => false,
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
            public: Public::default(),
        }
    }

    fn link_mut(&mut self, reach: Reach) -> &mut Link {
        match reach {
            Reach::Tailnet => &mut self.link,
            Reach::Public => &mut self.public.link,
        }
    }

    /// Whether it may be opened from elsewhere once somebody asked for that:
    /// one that takes too long to answer is, once it has had its tries.
    fn may_be_asked_for(&self) -> bool {
        self.is_known()
            && match self.said {
                Said::Page | Said::Other => true,
                Said::Nothing { tries, safe } => safe && tries >= TRIES,
                Said::Refuses | Said::Debugger => false,
            }
    }

    /// Why a public link that was asked for is not to be, if that is known.
    fn never_public(&self) -> Option<(SharePhase, Option<&'static str>)> {
        if self.contested {
            return Some((
                SharePhase::Failed,
                Some("Another program answers at this port."),
            ));
        }
        if !self.is_known() {
            return Some((
                SharePhase::Failed,
                Some("It ended: Floti could not see whose this port is."),
            ));
        }
        match self.said {
            Said::Refuses => Some((SharePhase::Refused, None)),
            Said::Debugger => Some((SharePhase::Debugger, None)),
            Said::Nothing { tries, safe: false } if tries >= TRIES => {
                Some((SharePhase::Failed, Some("Its server did not answer.")))
            }
            _ => None,
        }
    }

    /// Whether its port is known to lead to it and to no other program.
    fn is_known(&self) -> bool {
        !self.contested && self.blind < BLIND
    }

    /// Whether it is to be shared: a page unless it was `stopped`, any other
    /// server when somebody asked for it.
    fn wanted(&self, stopped: bool) -> bool {
        self.may_be_asked_for()
            && if self.said == Said::Page {
                !stopped
            } else {
                self.asked.is_some()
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
        pages: Arc<dyn Pages>,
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
            fronts: Fronts::new(pages),
            stopped,
            numbers: 0,
            under_way: Vec::new(),
            called_off: BTreeMap::new(),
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
            self.end(server.public.link);
        }
        // What is linked is kept, for when it is on again.
        let mut fronts = Fronts::new(Arc::clone(&self.fronts.kept));
        fronts.made = std::mem::take(&mut self.fronts.made);
        let fronts = std::mem::replace(&mut self.fronts, fronts);
        self.end(fronts.tailnet.link);
        self.end(fronts.public.link);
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
        self.under_way.clear();
        self.called_off.clear();
        self.shown.show(SharesState::default(), None);
    }

    /// Tells clients, while sharing is off, which artifacts are to be shared
    /// once it is on: what is not stopped by then.
    pub async fn show_off(&mut self) {
        match self.kept(|kept| kept.links()).await {
            Ok(links) => self.fronts.follow(links),
            Err(why) => log_line!("floti host: the shared artifacts are not known: {why}"),
        }
        let artifacts = self.fronts.told(None, self.looks);
        self.shown.show(
            SharesState {
                artifacts,
                ..SharesState::default()
            },
            None,
        );
    }

    /// Takes a wish, after a look that saw the port if it is there. What is
    /// to be shared is so later. What is to end has ended once a stop
    /// answers, whatever it answers: a start it overtook too.
    pub async fn ask(&mut self, wish: &Wish) -> Result<Did, String> {
        self.look().await;
        let taken = self.take(wish);
        let stops = |reach| match wish.want {
            Want::Stop(which) => which.is_none_or(|which| which == reach),
            Want::Withdraw(_) => reach == Reach::Public,
            _ => false,
        };
        if taken.is_err() && !matches!(wish.want, Want::Stop(_) | Want::Withdraw(_)) {
            return taken;
        }
        self.act();
        self.ended(|(owner, reach)| match owner {
            Owner::Server((session, port)) => {
                *port == wish.port && wish.sessions.contains(session) && stops(*reach)
            }
            Owner::Artifacts => false,
        })
        .await;
        self.tell();
        taken
    }

    /// Waits until whatever is ending has ended, and every start that `of_it`
    /// picks is over.
    async fn ended(&mut self, of_it: impl Fn(&(Owner, Reach)) -> bool) {
        while self.ending > 0 || (!self.moving.is_empty() && self.under_way.iter().any(&of_it)) {
            let done = self.next().await;
            self.apply(done);
        }
    }

    /// Takes a wish for an artifact, after a look. A link that is stopped
    /// opens nothing once this answers.
    pub async fn ask_artifact(&mut self, wish: &ArtifactAsk) -> Result<(), String> {
        self.look().await;
        if !matches!(wish.want, Want::Stop(_) | Want::Withdraw(_)) {
            self.link_artifact(wish).await?;
        }
        self.relink().await;
        let unwanted = Reach::BOTH.map(|reach| self.fronts.of(reach).port.is_none());
        self.ended(|(owner, reach)| {
            *owner == Owner::Artifacts && unwanted[usize::from(*reach == Reach::Public)]
        })
        .await;
        self.tell();
        Ok(())
    }

    /// Stops a link of an artifact, or both, or takes an ask for a public one
    /// back, whether anything can be shared now or not: what is stopped is so
    /// for good. Says whether there was anything to stop.
    pub async fn call_off(&mut self, wish: &ArtifactAsk) -> Result<Did, String> {
        let which = match wish.want {
            Want::Stop(which) => which,
            Want::Withdraw(ask) => return self.withdraw(&wish.artifact, ask).await,
            Want::Share(_) | Want::Publish(..) => return Ok(Did::Done),
        };
        let mut pending = None;
        if which != Some(Reach::Tailnet) {
            let last = self
                .fronts
                .called_off
                .entry(wish.artifact.clone())
                .or_default();
            *last = wish.begun.max(*last);
            self.fronts.refused.remove(&wish.artifact);
            pending = self.fronts.pending.remove(&wish.artifact);
        }
        let artifact = wish.artifact.clone();
        let had = self.kept(move |kept| kept.unlink(&artifact, which)).await?;
        if which != Some(Reach::Tailnet) {
            self.fronts.made.remove(&wish.artifact);
        }
        Ok(Did::of(had || pending.is_some()))
    }

    /// Takes back the public ask `ask` for an artifact. Its link goes unless
    /// it was there before, or is somebody else's too.
    async fn withdraw(&mut self, artifact: &str, ask: u64) -> Result<Did, String> {
        if let Some(pending) = self.fronts.pending.get_mut(artifact)
            && pending.asks.contains(&ask)
        {
            pending.asks.retain(|of| *of != ask);
            if pending.asks.is_empty() {
                self.fronts.pending.remove(artifact);
            }
            return Ok(Did::Done);
        }
        let Some(made) = self.fronts.made.get(artifact) else {
            return Ok(Did::Nothing);
        };
        if !made.contains(&ask) {
            return Ok(Did::Nothing);
        }
        if *made == [ask] {
            let unlinked = artifact.to_owned();
            self.kept(move |kept| kept.unlink(&unlinked, Some(Reach::Public)))
                .await?;
            self.fronts.made.remove(artifact);
        } else if let Some(made) = self.fronts.made.get_mut(artifact) {
            made.retain(|of| *of != ask);
        }
        Ok(Did::Done)
    }

    /// Keeps the public links agents asked for, once visitors are led to
    /// them. Not to be dropped while it waits: what it writes would stay.
    pub async fn keep_pending(&mut self) {
        if !matches!(self.fronts.public.link, Link::Up(..)) || self.fronts.pending.is_empty() {
            return;
        }
        for (artifact, Pending { by, port, asks }) in std::mem::take(&mut self.fronts.pending) {
            let of = artifact.clone();
            let linked = self
                .kept(move |kept| kept.link(&of, Reach::Public, port, by))
                .await;
            match linked {
                Ok(()) => {
                    self.fronts.made.insert(artifact, asks);
                }
                Err(why) => {
                    let over = Over {
                        asked: by,
                        phase: SharePhase::Failed,
                        problem: Some(why),
                        allow_at: None,
                    };
                    self.fronts.refused.insert(artifact, over);
                }
            }
        }
        self.relink().await;
    }

    /// Keeps the link a wish asks for, or says why there is none.
    async fn link_artifact(&mut self, wish: &ArtifactAsk) -> Result<(), String> {
        if let Standing::Cannot(why) = &self.standing {
            return Err(why.clone());
        }
        let artifact = wish.artifact.clone();
        self.kept(move |kept| kept.has(&artifact)).await?;
        // The links as they are now, which a stop may just have changed.
        self.relink().await;
        let artifact = wish.artifact.clone();
        let (by, reach, port) = match &wish.want {
            Want::Stop(_) | Want::Withdraw(_) => return Ok(()),
            Want::Share(by) => {
                let port = match self.fronts.tailnet.port {
                    Some(port) => port,
                    None => self.tailnet_port().ok_or("No port is free.")?,
                };
                (*by, Reach::Tailnet, port)
            }
            Want::Publish(by, ports) => {
                if self.fronts.called_off.get(&artifact) > Some(&wish.begun) {
                    return Err("It is not public: it was stopped meanwhile.".to_owned());
                }
                let linked = self.fronts.has(&artifact, Reach::Public);
                let port = match (ports, self.fronts.public.port) {
                    (_, Some(port)) if linked => Ok(port),
                    (PublicPorts::Unknown(why), _) => return Err(why.clone()),
                    (PublicPorts::NotAllowed(page), _) => {
                        Err(Over::not_allowed(*by, page.as_ref()))
                    }
                    (PublicPorts::Allowed(_), Some(port)) => Ok(port),
                    (PublicPorts::Allowed(ports), None) => self
                        .public_port(ports, &self.ports_not_free())
                        .ok_or_else(|| Over {
                            asked: *by,
                            phase: SharePhase::Failed,
                            problem: Some(PUBLIC_IS_FULL.to_owned()),
                            allow_at: None,
                        }),
                };
                match port {
                    Ok(port) => {
                        self.fronts.refused.remove(&artifact);
                        if *by == ShareAsker::Agent && !linked {
                            let pending = self.fronts.pending.entry(artifact);
                            let pending = pending.or_insert_with(|| Pending {
                                by: *by,
                                port,
                                asks: Vec::new(),
                            });
                            pending.asks.push(wish.begun);
                            self.fronts.public.try_again();
                            return Ok(());
                        }
                        if let Some(asks) = self.fronts.made.get_mut(&artifact) {
                            asks.push(wish.begun);
                        }
                        if *by == ShareAsker::User {
                            // It is the user's from now on, whoever made it.
                            self.fronts.pending.remove(&artifact);
                            self.fronts.made.remove(&artifact);
                        }
                        (*by, Reach::Public, port)
                    }
                    Err(over) => {
                        self.fronts.refused.insert(artifact, over);
                        return Ok(());
                    }
                }
            }
        };
        self.kept(move |kept| kept.link(&artifact, reach, port, by))
            .await?;
        self.fronts.of(reach).try_again();
        Ok(())
    }

    /// Takes what is linked now, and does what follows from it.
    pub async fn relink(&mut self) {
        match self.kept(|kept| kept.links()).await {
            Ok(links) => self.fronts.follow(links),
            Err(why) => log_line!("floti host: the shared artifacts are not known: {why}"),
        }
        self.act();
        self.tell();
    }

    /// Heard whenever what is linked may be other than before.
    pub fn links_moved(&self) -> tokio::sync::watch::Receiver<()> {
        self.fronts.kept.moved()
    }

    /// What `ask` learns from the artifacts, off the runtime's workers. The
    /// answer borrows nothing: the book cannot be shared between threads.
    fn kept<T, F>(&self, ask: F) -> impl Future<Output = Result<T, String>> + Send + use<T, F>
    where
        T: Send + 'static,
        F: FnOnce(&dyn Pages) -> Result<T, String> + Send + 'static,
    {
        let kept = Arc::clone(&self.fronts.kept);
        async move {
            tokio::task::spawn_blocking(move || ask(kept.as_ref()))
                .await
                .unwrap_or_else(|err| Err(err.to_string()))
        }
    }

    /// Takes down what a wish asks for, or why it cannot be.
    fn take(&mut self, wish: &Wish) -> Result<Did, String> {
        if let Want::Stop(None | Some(Reach::Public)) = wish.want {
            let last = self.called_off.entry(wish.port).or_default();
            *last = wish.begun.max(*last);
        }
        if let Want::Withdraw(ask) = wish.want {
            return Ok(self.take_back(wish, ask));
        }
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
        match &wish.want {
            Want::Share(by) => {
                if self.servers[&key].link.is_none() {
                    self.may_ask(key)?;
                    if self.is_the_users(port) {
                        return Err(format!(
                            "Port {port} is already shared outside Floti, which leaves it as it is."
                        ));
                    }
                    let server = self.asked_again(key);
                    server.failed = false;
                    server.asked = Some(*by);
                }
                self.stopped.remove(&key);
            }
            Want::Publish(..) if self.called_off.get(&port) > Some(&wish.begun) => {
                return Err(format!(
                    "Port {port} is not public: it was stopped meanwhile."
                ));
            }
            Want::Publish(by, ports) => {
                if self.servers[&key].public.asked.is_none() {
                    self.may_ask(key)?;
                    if let PublicPorts::Unknown(why) = ports {
                        return Err(why.clone());
                    }
                    let public = &mut self.asked_again(key).public;
                    public.over = None;
                    public.asked = Some(*by);
                    public.asks.clear();
                    match ports {
                        PublicPorts::Allowed(ports) => public.ports.clone_from(ports),
                        PublicPorts::NotAllowed(page) => {
                            public.asked = None;
                            public.over = Some(Over::not_allowed(*by, page.as_ref()));
                        }
                        PublicPorts::Unknown(_) => {}
                    }
                    if *by == ShareAsker::Agent {
                        public.asks.push(wish.begun);
                    }
                } else {
                    let asks = &mut self.servers.get_mut(&key).expect("just found").public.asks;
                    if *by == ShareAsker::User {
                        asks.clear();
                    } else if !asks.is_empty() {
                        asks.push(wish.begun);
                    }
                }
            }
            Want::Withdraw(_) => {}
            Want::Stop(which) => {
                let server = self.servers.get_mut(&key).expect("just found");
                if *which != Some(Reach::Tailnet) {
                    server.public.asked = None;
                    server.public.over = None;
                }
                if *which != Some(Reach::Public) {
                    server.asked = None;
                    self.stopped.insert(key);
                }
            }
        }
        Ok(Did::Done)
    }

    /// Takes back the public ask `ask` for a server's port, which ends the
    /// link once nobody else asked for it.
    fn take_back(&mut self, wish: &Wish, ask: u64) -> Did {
        for session in &wish.sessions {
            let Some(server) = self.servers.get_mut(&(*session, wish.port)) else {
                continue;
            };
            let public = &mut server.public;
            if public.asked.is_none() || !public.asks.contains(&ask) {
                continue;
            }
            public.asks.retain(|of| *of != ask);
            if public.asks.is_empty() {
                public.asked = None;
                public.over = None;
            }
            return Did::Done;
        }
        Did::Nothing
    }

    /// Whether the server `key` may be asked for, or why not.
    fn may_ask(&self, key: Key) -> Result<(), String> {
        let (server, port) = (&self.servers[&key], key.1);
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
        Ok(())
    }

    /// The server `key`, to be asked again what it is, as it may have been set
    /// right since: not while a link of it stands on what it said.
    fn asked_again(&mut self, key: Key) -> &mut Server {
        let server = self.servers.get_mut(&key).expect("a server that is there");
        if server.link.is_none() && server.public.asked.is_none() {
            server.said = UNASKED;
            server.not_before = 0;
        }
        server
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
            Done::Moved(Moved::Started(owner, reach, number, port, started)) => {
                self.is_over(owner, reach);
                self.started(owner, reach, number, port, started);
            }
            Done::Moved(Moved::Failed(owner, reach, port, why)) => {
                self.is_over(owner, reach);
                if let Some(link) = self.link_of(owner, reach)
                    && matches!(link, Link::Failing(_))
                {
                    *link = Link::None;
                    self.failed(owner, reach, port, why);
                }
            }
            Done::Moved(Moved::Ended) => self.ending -= 1,
            Done::Broke => {
                self.checking = false;
                self.listing = false;
                self.ending = self.ending.min(self.moving.len());
                if self.moving.is_empty() {
                    self.under_way.clear();
                }
                for server in self.servers.values_mut() {
                    server.being_asked = false;
                }
            }
        }
        self.act();
        self.tell();
    }

    /// A start of `owner`'s link, or its end for having failed, is over.
    fn is_over(&mut self, owner: Owner, reach: Reach) {
        if let Some(at) = self.under_way.iter().position(|of| *of == (owner, reach)) {
            self.under_way.swap_remove(at);
        }
    }

    /// `owner`'s link for `reach`, unless its server is gone.
    fn link_of(&mut self, owner: Owner, reach: Reach) -> Option<&mut Link> {
        match owner {
            Owner::Server(key) => self
                .servers
                .get_mut(&key)
                .map(|server| server.link_mut(reach)),
            Owner::Artifacts => Some(&mut self.fronts.of(reach).link),
        }
    }

    /// Takes how the sharer stands.
    fn checked(&mut self, checked: Checked) {
        self.standing = match checked {
            Checked::Ready { name, taken } => {
                self.taken = taken;
                if self.standing != Standing::Ready(name.clone()) {
                    // Under another name, each address is another.
                    self.end_all();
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
            self.end_all();
        }
    }

    /// The ports shares of ours have, or are getting.
    fn ports_of_ours(&self) -> Vec<u16> {
        self.servers
            .values()
            .flat_map(|server| [server.link.port(), server.public.link.port()])
            .chain([
                self.fronts.tailnet.link.port(),
                self.fronts.public.link.port(),
            ])
            .flatten()
            .collect()
    }

    /// Those, and the ones the artifacts' addresses name while they are not
    /// up.
    fn ports_not_free(&self) -> Vec<u16> {
        let mut ports = self.ports_of_ours();
        ports.extend(self.fronts.ports());
        ports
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
                self.end(server.public.link);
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
                server.number = self.numbers;
                server.being_asked = false;
                server.said = UNASKED;
                server.not_before = 0;
            }
            server.contested = contested;
        }
    }

    /// Gives up on the commands that go on without their share being listed.
    fn count_unlisted(&mut self) {
        for reach in Reach::BOTH {
            let servers = self
                .servers
                .iter_mut()
                .map(|(key, server)| (Owner::Server(*key), server.link_mut(reach)));
            let front = (Owner::Artifacts, &mut self.fronts.of(reach).link);
            for (owner, link) in servers.chain([front]) {
                if let Link::Unlisted(_, _, looks) = link {
                    *looks += 1;
                    if *looks > LISTED_WITHIN {
                        self.under_way.push((owner, reach));
                        fail(&mut self.moving, owner, reach, link);
                    }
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

    fn listed(&mut self, listed: &[(u16, Reach)]) {
        for reach in Reach::BOTH {
            let front = self.fronts.of(reach);
            if front.link.is_listed_in(listed, reach) {
                front.failed = false;
                front.up_at = self.looks;
            }
        }
        for server in self.servers.values_mut() {
            for reach in Reach::BOTH {
                if !server.link_mut(reach).is_listed_in(listed, reach) {
                    continue;
                }
                match reach {
                    Reach::Tailnet => server.failed = false,
                    Reach::Public => server.public.up_at = self.looks,
                }
            }
        }
    }

    fn started(
        &mut self,
        owner: Owner,
        reach: Reach,
        number: u64,
        port: u16,
        started: Result<Box<dyn Held>, NotShared>,
    ) {
        let link = self
            .link_of(owner, reach)
            .filter(|link| matches!(link, Link::Starting(_, of, _) if *of == number));
        match (link, started) {
            (Some(link), Ok(held)) => *link = Link::Unlisted(port, held, 0),
            (Some(link), Err(why)) => {
                *link = Link::None;
                self.failed(owner, reach, port, why);
            }
            // Nobody wants it any more.
            (None, Ok(held)) => self.end(Link::Up(port, held)),
            (None, Err(_)) => {}
        }
    }

    /// The share of `owner` at `port` came to nothing.
    fn failed(&mut self, owner: Owner, reach: Reach, port: u16, why: NotShared) {
        match why {
            NotShared::Nothing(why) => {
                self.standing = Standing::Cannot(why);
                self.doubt = true;
                self.check_at = self.looks + RECHECK_EVERY;
                self.end_all();
            }
            NotShared::Taken => self.taken.push(port),
            NotShared::This(why) => {
                let Owner::Server(key) = owner else {
                    self.fronts.of(reach).fail(self.looks);
                    log_line!("floti host: the artifacts were not shared: {why}");
                    return;
                };
                if let Some(server) = self.servers.get_mut(&key) {
                    match reach {
                        Reach::Tailnet => {
                            server.failed = true;
                            server.not_before = self.looks + CHECK_EVERY;
                        }
                        Reach::Public => server.public.end(SharePhase::Failed, None),
                    }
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
            if let Some((phase, problem)) = server.never_public() {
                server.public.end(phase, problem);
            }
            for reach in Reach::BOTH {
                let wanted = match reach {
                    Reach::Tailnet => server.wanted(self.stopped.has(key)),
                    Reach::Public => server.public.asked.is_some(),
                };
                let link = server.link_mut(reach);
                // One that fails is ending already.
                if !wanted && !matches!(link, Link::Failing(_)) {
                    over.push(std::mem::take(link));
                }
                let ended = link.has_ended();
                match link {
                    Link::Unlisted(..) if ended => {
                        let owner = Owner::Server(*key);
                        self.under_way.push((owner, reach));
                        fail(&mut self.moving, owner, reach, link);
                    }
                    Link::Up(..) if ended => {
                        over.push(std::mem::take(link));
                        match reach {
                            // Not again at once: it could end as soon as it is up.
                            Reach::Tailnet => server.not_before = self.looks + 1,
                            Reach::Public => {
                                server
                                    .public
                                    .end(SharePhase::Failed, Some("It ended by itself."));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for reach in Reach::BOTH {
            let looks = self.looks;
            let front = self.fronts.of(reach);
            let link = &mut front.link;
            let ended = link.has_ended();
            let moved =
                front.port.is_none() || link.port().is_some_and(|at| front.port != Some(at));
            match link {
                Link::Failing(_) => {}
                _ if moved => over.push(std::mem::take(link)),
                Link::Unlisted(..) if ended => {
                    self.under_way.push((Owner::Artifacts, reach));
                    fail(&mut self.moving, Owner::Artifacts, reach, link);
                }
                Link::Up(..) if ended => {
                    over.push(std::mem::take(link));
                    // Not again at once: it could end as soon as it is up.
                    front.not_before = looks + 1;
                }
                _ => {}
            }
            if front.port.is_none() {
                front.door = None;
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
        self.start_fronts(&name);
        self.start();
        let unlisted = self
            .servers
            .values()
            .flat_map(|server| [&server.link, &server.public.link])
            .chain([&self.fronts.tailnet.link, &self.fronts.public.link])
            .any(|link| matches!(link, Link::Unlisted(..)));
        if !self.listing && unlisted {
            self.listing = true;
            let sharer = Arc::clone(&self.sharer);
            self.asking.spawn(async move {
                tokio::time::sleep(LIST_EVERY).await;
                let listed = tokio::task::spawn_blocking(move || sharer.listed()).await;
                Learnt::Listed(listed.ok().flatten())
            });
        }
    }

    /// Starts the shares of the artifacts that are to be and are not, when
    /// [`Self::start`] would: their ports are nobody else's.
    fn start_fronts(&mut self, name: &str) {
        if self.checking || self.ending > 0 {
            return;
        }
        for reach in Reach::BOTH {
            let front = self.fronts.of(reach);
            let (Some(port), true) = (front.port, front.link.is_none()) else {
                continue;
            };
            let in_use = self.is_the_users(port)
                || self.is_reached_from_elsewhere(port)
                || self.servers.values().any(|server| {
                    [&server.link, &server.public.link]
                        .iter()
                        .any(|link| link.port() == Some(port))
                });
            let looks = self.looks;
            let front = self.fronts.of(reach);
            if in_use {
                front.hold_up();
                // Seen again soon: a host that was just replaced may still be
                // listed.
                self.check_at = self.check_at.min(looks + RECHECK_EVERY);
                continue;
            }
            front.held_up = None;
            if looks < front.not_before {
                continue;
            }
            if front.door.is_none() {
                match self.fronts.kept.open(reach, name) {
                    Ok(door) => self.fronts.of(reach).door = Some(Arc::new(door)),
                    Err(err) => {
                        log_line!("floti host: the shared artifacts cannot be served: {err}");
                        self.fronts.of(reach).fail(looks);
                        continue;
                    }
                }
            }
            if let Some(door) = &self.fronts.of(reach).door {
                let target = Target {
                    at: door.at,
                    secure: false,
                };
                let door = Some(Arc::clone(door));
                self.begin(Owner::Artifacts, reach, port, target, door);
            }
        }
    }

    /// Sets going the share of `target` at `port` as `owner`'s link, with the
    /// listener of the host's own it leads to, if it does.
    fn begin(
        &mut self,
        owner: Owner,
        reach: Reach,
        port: u16,
        target: Target,
        door: Option<Arc<Door>>,
    ) {
        self.numbers += 1;
        let number = self.numbers;
        let still = Arc::new(());
        let wanted = Arc::downgrade(&still);
        let Some(link) = self.link_of(owner, reach) else {
            return;
        };
        *link = Link::Starting(port, number, still);
        self.under_way.push((owner, reach));
        let sharer = Arc::clone(&self.sharer);
        self.moving.spawn_blocking(move || {
            let started = sharer.start(port, target, reach, &|| wanted.strong_count() > 0);
            let started = started.map(|held| match door {
                Some(to) => Box::new(Leading { held, _to: to }) as Box<dyn Held>,
                None => held,
            });
            Moved::Started(owner, reach, number, port, started)
        });
    }

    /// Starts what is to be shared and is not. Not while the sharer is
    /// checked, which could not tell it from the user's own, or while another
    /// ends, whose port it may take.
    fn start(&mut self) {
        if self.checking || self.ending > 0 {
            return;
        }
        let mut wanted: Vec<(Key, Reach)> = Vec::new();
        for (key, server) in &self.servers {
            if server.link.is_none()
                && server.wanted(self.stopped.has(key))
                && self.looks >= server.not_before
                && !self.is_the_users(key.1)
            {
                wanted.push((*key, Reach::Tailnet));
            }
            if server.public.link.is_none()
                && server.public.asked.is_some()
                && server.may_be_asked_for()
            {
                wanted.push((*key, Reach::Public));
            }
        }
        for (key, reach) in wanted {
            let ours = self.ports_not_free();
            let server = &self.servers[&key];
            let target = Target {
                at: server.at.target,
                secure: server.secure,
            };
            let port = match reach {
                Reach::Tailnet => self.address_port(key.1, server.at.beyond, &ours),
                Reach::Public => self.public_port(&server.public.ports, &ours),
            };
            let Some(port) = port else {
                if let (Reach::Public, Some(server)) = (reach, self.servers.get_mut(&key)) {
                    server.public.end(SharePhase::Failed, Some(PUBLIC_IS_FULL));
                }
                continue;
            };
            self.begin(Owner::Server(key), reach, port, target, None);
        }
    }

    /// The first of `ports` for a public link that nothing has: neither a
    /// share, nor a program that is reached at it from elsewhere now.
    fn public_port(&self, ports: &[u16], ours: &[u16]) -> Option<u16> {
        ports.iter().copied().find(|port| {
            !ours.contains(port)
                && !self.taken.contains(port)
                && !self.is_reached_from_elsewhere(*port)
        })
    }

    /// The port for the artifacts on the tailnet.
    fn tailnet_port(&self) -> Option<u16> {
        let ours = self.ports_not_free();
        (TAILNET_PORT..TAILNET_PORT + TAILNET_PORTS).find(|port| self.is_free(*port, &ours))
    }

    /// Whether a program is reached at `port` from elsewhere now.
    fn is_reached_from_elsewhere(&self, port: u16) -> bool {
        let beyond = |row: &PortRow| {
            let address = row.address.as_deref().map(str::parse::<IpAddr>);
            !matches!(address, Some(Ok(address)) if address.is_loopback())
        };
        self.listening
            .iter()
            .any(|row| row.port == port && beyond(row))
    }

    /// Whether nothing has `port`: neither one of `ours`, nor the user, nor
    /// any program.
    fn is_free(&self, port: u16, ours: &[u16]) -> bool {
        !ours.contains(&port)
            && !self.taken.contains(&port)
            && !self.listening.iter().any(|row| row.port == port)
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
        let room = u32::from(u16::MAX) + 1 - LOWEST;
        (0..room)
            .filter_map(|step| {
                u16::try_from(LOWEST + (u32::from(port) + BESIDE - LOWEST + step) % room).ok()
            })
            .find(|port| self.is_free(*port, ours))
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

    /// Ends every share, and every ask for a public link with it.
    fn end_all(&mut self) {
        self.end_where(|_| true);
        for server in self.servers.values_mut() {
            server.public.end(SharePhase::Failed, None);
        }
        // The next is served by the name there is then.
        self.fronts.tailnet.door = None;
        self.fronts.public.door = None;
    }

    /// Ends the shares at the ports `which` picks.
    fn end_where(&mut self, which: impl Fn(u16) -> bool) {
        let mut over = Vec::new();
        for server in self.servers.values_mut() {
            for reach in Reach::BOTH {
                let link = server.link_mut(reach);
                if matches!(link, Link::Failing(_)) || !link.port().is_some_and(&which) {
                    continue;
                }
                over.push(std::mem::take(link));
                if reach == Reach::Public {
                    server.public.end(SharePhase::Failed, None);
                }
            }
        }
        for reach in Reach::BOTH {
            let link = &mut self.fronts.of(reach).link;
            if !matches!(link, Link::Failing(_)) && link.port().is_some_and(&which) {
                over.push(std::mem::take(link));
            }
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
                let on_the_tailnet = server.phase(self.stopped.has(key))
                    == Some(SharePhase::Starting)
                    && !self.is_the_users(key.1);
                on_the_tailnet || (server.public.asked.is_some() && !server.public.is_up())
            }) || self.fronts.tailnet.is_starting()
                || self.fronts.public.is_starting();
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
                    let public = server.public.told(name, self.looks);
                    let users = server.link.is_none() && self.is_the_users(*port);
                    let phase = match server.phase(self.stopped.has(key)) {
                        Some(phase) if !users => phase,
                        // Told of all the same for its public link.
                        _ if public.is_some() => SharePhase::Private,
                        _ => return None,
                    };
                    Some(Share {
                        source: ShareSource::SessionPort {
                            session: *session,
                            port: *port,
                        },
                        scope: ShareScope::Tailnet,
                        phase,
                        address: server.link.address(name),
                        asked_by: server.asked,
                        public,
                    })
                })
                .collect()
        });
        self.shown.show(
            SharesState {
                on: true,
                problem,
                shares,
                artifacts: self.fronts.told(name.as_deref(), self.looks),
            },
            name,
        );
    }
}

/// Ends the command of a `link` that was not listed, to say why in
/// [`Moved::Failed`].
fn fail(moving: &mut JoinSet<Moved>, owner: Owner, reach: Reach, link: &mut Link) {
    let port = link.port().unwrap_or_default();
    if let Link::Unlisted(_, mut held, _) = std::mem::replace(link, Link::Failing(port)) {
        moving.spawn_blocking(move || Moved::Failed(owner, reach, port, held.why()));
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
