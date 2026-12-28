//! What the host shares (`shares:state`): its sessions' servers
//! (`shares:ask`) and the artifacts it keeps (`artifacts:share`).
//!
//! While the `sharePages` setting is on, each web page a running
//! session's own process tree serves has an address on the user's tailnet
//! until its server ends, the session ends, somebody stops it, the setting
//! goes off or the host stops, a crash included. Any other server of a session
//! is shared when the user asks for its port from a client, or an agent of the
//! session's family by its tool. A debugger's port never is.
//!
//! A server can have a public link beside that one, which anybody on the
//! internet can open. It is only ever asked for, by the user or an agent, and
//! whatever ends it, it does not come back until it is asked for again.
//!
//! An artifact is shared only when it is asked for, on the tailnet, publicly or
//! both, and its link stays until it is stopped: the host keeps it and makes it
//! again after a restart ([`pages`]). One share for each reach leads to a
//! listener of the host's own that serves what is linked there and nothing
//! else.
//!
//! What is shared, and when, is [`Book`]'s to decide, on facts from three
//! places: the sessions' ports (the processes-and-ports pass), what a port
//! answers ([`page`]) and a [`Sharer`], which does the sharing. Tailscale
//! ([`tailscale`]) is the one there is, and nothing else here names it.
//!
//! With the setting off nothing here runs: no pass, no request to a port, no
//! sharer's command, and nothing in a session's environment.

mod book;
mod page;
mod pages;
mod stopped;
mod tailscale;

#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::future::Future;
use std::net::SocketAddr;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use floti_protocol::channel::Router;
use floti_protocol::channels::artifacts::{ArtifactShareRequest, ArtifactsShare};
use floti_protocol::channels::shares::{
    ShareAsker, SharePhase, ShareSource, SharesAsk, SharesAskRequest, SharesState,
    SharesStateChanged,
};
use tokio::sync::{Notify, broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::resources::Pass;
use super::{ArtifactBook, Caller, Feature, FeatureContext, ResourcesHandle};
use crate::server::records::ExitNotice;
use book::Book;
use pages::Pages;
use stopped::Stopped;
pub use tailscale::{TailscaleAt, TailscaleProgram};

/// How often the sessions' ports are looked at while sharing is on: a
/// server coming up or going is seen within it.
const LOOK_EVERY: Duration = Duration::from_secs(4);

/// How long an agent that asks for a link waits for it: a server's answer,
/// and then the share.
const SETTLES_WITHIN: Duration = Duration::from_secs(15);

/// The variable Vite takes one more host name from that its server answers
/// to.
const VITE_HOST: &str = "__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS";

/// Work that waits, boxed.
type Later<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// What shares a port of this computer.
///
/// Every call blocks. Nothing it shares may outlive this process, however the
/// process ends.
trait Sharer: Send + Sync {
    /// Whether it can share now, under which name, and which ports are taken
    /// by what is not `ours`.
    fn check(&self, ours: &[u16]) -> Checked;

    /// Starts sharing `target` as `https://<name>:<port>`, unless it is not
    /// `wanted` any more by then. It is shared once [`Self::listed`] has it.
    fn start(
        &self,
        port: u16,
        target: Target,
        reach: Reach,
        wanted: &dyn Fn() -> bool,
    ) -> Result<Box<dyn Held>, NotShared>;

    /// The ports what was started is shared at now, and for whom, or `None`
    /// when that cannot be read.
    fn listed(&self) -> Option<Vec<(u16, Reach)>>;

    /// Whether the user's account lets this computer make public links.
    fn public(&self) -> PublicPorts;
}

/// Who a link opens for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Tailnet,
    Public,
}

impl Reach {
    const BOTH: [Self; 2] = [Self::Tailnet, Self::Public];
}

/// Where this computer may make public links.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PublicPorts {
    /// At these ports.
    Allowed(Vec<u16>),
    /// Nowhere, and the page where the user can allow it, when it is known.
    NotAllowed(Option<String>),
    /// It did not say, as one sentence.
    Unknown(String),
}

/// Something started, shared until it is dropped, which blocks until it has
/// ended.
trait Held: Send {
    /// Whether it still runs. Does not block.
    fn alive(&mut self) -> bool;

    /// Ends it, and says why it was never listed. Blocks.
    fn why(&mut self) -> NotShared;
}

/// What is shared: a server on this computer's loopback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Target {
    at: SocketAddr,
    /// Whether it speaks TLS itself, with whatever certificate it has.
    secure: bool,
}

/// What a [`Sharer`] says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Checked {
    /// It can share under `name`; `taken` are the ports it already serves.
    Ready { name: String, taken: Vec<u16> },
    /// It cannot, as one sentence.
    Cannot(String),
    /// It did not answer in time, which says nothing new: the sentence is for
    /// one that never has.
    NoAnswer(String),
}

/// Why a port was not shared.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NotShared {
    /// It can share nothing, as one sentence.
    Nothing(String),
    /// The port already serves something that is not ours.
    Taken,
    /// This one only; the reason goes to the log.
    This(String),
}

/// To share a port of one of some sessions, or to stop.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ask {
    /// When it was begun, by [`Shares::begin`]: what is stopped or switched
    /// off later is not to come of it, however late it is taken.
    begun: u64,
    /// The sessions it may be of, the first that has the port coming first.
    sessions: Vec<u64>,
    port: u16,
    want: Want,
}

/// To share an artifact, or to stop.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ArtifactAsk {
    /// As [`Ask::begun`].
    begun: u64,
    artifact: String,
    want: Want,
}

/// An ask of either kind.
enum Order {
    Port(Ask),
    Artifact(ArtifactAsk),
}

impl Order {
    /// Whether it was begun before `count` and is not to be done any more.
    /// What stops an artifact's link always is: the link would come back.
    fn is_overtaken(&self, count: u64) -> bool {
        match self {
            Self::Port(ask) => ask.begun < count,
            Self::Artifact(ask) => ask.begun < count && !self.stops_an_artifact(),
        }
    }

    fn stops_an_artifact(&self) -> bool {
        matches!(self, Self::Artifact(ask) if matches!(ask.want, Want::Stop(_) | Want::Withdraw(_)))
    }
}

/// What a link is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareOf {
    /// A server's port, in the caller's own sessions.
    Port(u16),
    /// An artifact, by its id.
    Artifact(String),
}

/// What is wanted of a port, or of an artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Want {
    /// A link on the tailnet, for whom.
    Share(ShareAsker),
    /// A public link, for whom, where they may be made.
    Publish(ShareAsker, PublicPorts),
    /// The end of one of its links, or of both.
    Stop(Option<Reach>),
    /// That nothing comes of the public ask of this count, nor is left of it.
    /// A link that was there before is.
    Withdraw(u64),
}

/// What became of an ask that was not refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Did {
    Done,
    /// There was nothing to stop.
    Nothing,
}

impl Did {
    fn of(done: bool) -> Self {
        if done { Self::Done } else { Self::Nothing }
    }
}

/// What an agent wants of a port, or of an artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkWish {
    /// A link on the tailnet.
    Tailnet,
    /// A link for anybody.
    Public,
    /// The end of every link it has.
    Stop,
}

/// What became of what an agent asked to share, or to stop sharing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareLink {
    /// The setting is off.
    Off,
    /// The host can share nothing, with why.
    Problem(String),
    /// It was refused, with why.
    Refused(String),
    /// Nothing is known of it: it ended meanwhile.
    Unknown,
    /// It is this far.
    Known(SharePhase, Option<String>),
    /// Its public link did not come up in time, so it was called off.
    CalledOff,
    /// The artifact's links were stopped.
    Stopped,
    /// The artifact had none to stop.
    NotShared,
}

/// Whether the setting is on, and when it last went off, by
/// [`Shares::begin`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Switch {
    on: bool,
    off_at: u64,
}

/// What is asked of the task that keeps the shares, and where it answers once
/// it is done.
type Asked = (Order, oneshot::Sender<Result<Did, String>>);

/// The answer to an ask while the setting is off.
const IS_OFF: &str = "Sharing web pages is off.";

/// The answer to an ask from before it went off, once it is on again.
const WENT_OFF: &str = "Sharing web pages was turned off meanwhile.";

/// What the state goes to on every change.
type Told = Box<dyn Fn(&SharesState) + Send + Sync>;

/// The state clients and tools read, with the name sessions are told.
struct Shown {
    state: Mutex<SharesState>,
    name: Mutex<Option<String>>,
    told: Told,
    /// Woken on every change.
    moved: Notify,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shown {
    /// Waits until `of`, a port in one of `sessions`, is no longer on its way
    /// to being shared.
    async fn settled(&self, sessions: &[u64], of: &ShareOf, reach: Reach) {
        loop {
            let moved = self.moved.notified();
            tokio::pin!(moved);
            moved.as_mut().enable();
            let now = link_to(&lock(&self.state), sessions, of, reach);
            if !matches!(now, ShareLink::Known(SharePhase::Starting, _)) {
                return;
            }
            moved.await;
        }
    }

    fn show(&self, state: SharesState, name: Option<String>) {
        *lock(&self.name) = name;
        let mut now = lock(&self.state);
        if *now != state {
            (self.told)(&state);
            *now = state;
            self.moved.notify_waiters();
        }
    }
}

/// The feature, and the handle on it for the rest of the host.
#[derive(Clone)]
pub(crate) struct Shares {
    shown: Arc<Shown>,
    sharer: Arc<dyn Sharer>,
    on: watch::Sender<Switch>,
    /// Counts the asks, and the times it went off.
    count: Arc<AtomicU64>,
    asks: mpsc::UnboundedSender<Asked>,
    keeping: Arc<Mutex<Option<JoinHandle<()>>>>,
}

impl Shares {
    /// Serves `shares:state`, does as the settings say, and follows every
    /// change to them. Settings that cannot be read count as off. What is
    /// stopped is kept in `data`. Call it from inside a Tokio runtime.
    pub fn serve(
        context: &FeatureContext,
        resources: ResourcesHandle,
        tailscale: TailscaleAt,
        data: &Path,
        artifacts: &Arc<ArtifactBook>,
    ) -> crate::Result<Self> {
        let events = Arc::clone(&context.events);
        events.serve_state::<SharesStateChanged, _>(&SharesState::default())?;
        let shares = Self::keep(
            Arc::new(tailscale::Tailscale::new(tailscale)),
            Box::new(move || {
                let resources = resources.clone();
                Box::pin(async move { resources.one_look().await })
            }),
            Box::new(|target, host| Box::pin(page::ask(target, host))),
            Box::new(move |state| {
                if let Err(err) = events.set_state::<SharesStateChanged, _>(state) {
                    log_line!("floti host: what it shares could not be told: {err}");
                }
            }),
            Stopped::load(data.join(stopped::FILE)),
            Arc::new(Arc::downgrade(artifacts)),
            context.hosted.ledger().exits(),
        );
        let settings = &context.workspace.settings;
        if let Ok(now) = settings.read() {
            shares.switch(now.share_pages);
        }
        let switched = shares.clone();
        settings.on_change(move |settings| switched.switch(settings.share_pages));
        let env = shares.clone();
        context.hosted.use_session_env(move || env.session_env());
        Ok(shares)
    }

    /// Off, with a task that keeps the shares while it is on.
    fn keep(
        sharer: Arc<dyn Sharer>,
        ports: Box<dyn Fn() -> Later<Pass> + Send>,
        ask: Box<dyn Fn(SocketAddr, String) -> Later<page::Found> + Send>,
        told: Told,
        stopped: Stopped,
        pages: Arc<dyn Pages>,
        exits: broadcast::Receiver<ExitNotice>,
    ) -> Self {
        let shown = Arc::new(Shown {
            state: Mutex::new(SharesState::default()),
            name: Mutex::new(None),
            told,
            moved: Notify::new(),
        });
        let (on, watched) = watch::channel(Switch::default());
        let (asks, asked) = mpsc::unbounded_channel();
        let book = Book::new(
            Arc::clone(&sharer),
            ports,
            ask,
            stopped,
            pages,
            Arc::clone(&shown),
        );
        let keeping = tokio::spawn(keep_shares(book, watched, asked, exits));
        Self {
            shown,
            sharer,
            on,
            count: Arc::default(),
            asks,
            keeping: Arc::new(Mutex::new(Some(keeping))),
        }
    }

    /// Turns it on or off. Nothing asked before it went off is done after it
    /// is on again.
    fn switch(&self, on: bool) {
        self.on.send_if_modified(|now| {
            if now.on == on {
                return false;
            }
            now.on = on;
            if !on {
                now.off_at = self.begin();
            }
            true
        });
    }

    /// The place of an ask that begins now, after every one begun before.
    fn begin(&self) -> u64 {
        self.count.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// What is shared now, as every client is told it.
    pub fn state(&self) -> SharesState {
        lock(&self.shown.state).clone()
    }

    /// Does what an agent wants of `of`, a port being one of a server in
    /// `sessions`, and what became of it. A public link that is not there by
    /// then is called off, so that nothing goes public after the agent was
    /// told there is none; so is one whose call ends unanswered, which drops
    /// this. One that was there before stays.
    pub async fn link(&self, sessions: Vec<u64>, of: ShareOf, wish: LinkWish) -> ShareLink {
        let begun = self.begin();
        let (want, reach) = match wish {
            LinkWish::Tailnet => (Want::Share(ShareAsker::Agent), Reach::Tailnet),
            LinkWish::Public => (self.publish(ShareAsker::Agent).await, Reach::Public),
            LinkWish::Stop => (Want::Stop(None), Reach::Tailnet),
        };
        let order = |begun, want| match &of {
            ShareOf::Port(port) => Order::Port(Ask {
                begun,
                sessions: sessions.clone(),
                port: *port,
                want,
            }),
            ShareOf::Artifact(artifact) => Order::Artifact(ArtifactAsk {
                begun,
                artifact: artifact.clone(),
                want,
            }),
        };
        let mut back = TakenBack {
            shares: self,
            order: (wish == LinkWish::Public).then(|| order(begun, Want::Withdraw(begun))),
        };
        let asked = self.ask(order(begun, want)).await;
        if let (ShareOf::Artifact(_), LinkWish::Stop) = (&of, wish) {
            // As it was answered, whatever else holds: a link that could not
            // be stopped would come back.
            return match asked {
                Ok(Did::Done) => ShareLink::Stopped,
                Ok(Did::Nothing) => ShareLink::NotShared,
                Err(why) => ShareLink::Refused(why),
            };
        }
        if wish != LinkWish::Stop && asked.is_ok() {
            // Or as far as it is by then.
            let settled = self.shown.settled(&sessions, &of, reach);
            let _ = tokio::time::timeout(SETTLES_WITHIN, settled).await;
        }
        let became = self.became(asked, &sessions, &of, wish, reach);
        let Some(withdraw) = back.order.take() else {
            return became;
        };
        if matches!(became, ShareLink::Known(SharePhase::Shared, _)) {
            return became;
        }
        // It answers once nothing of it runs.
        match self.ask(withdraw).await {
            Ok(Did::Done) => ShareLink::CalledOff,
            _ => became,
        }
    }

    /// What became of an agent's wish that was answered with `asked`.
    fn became(
        &self,
        asked: Result<Did, String>,
        sessions: &[u64],
        of: &ShareOf,
        wish: LinkWish,
        reach: Reach,
    ) -> ShareLink {
        let state = lock(&self.shown.state);
        if !self.on.borrow().on {
            return ShareLink::Off;
        }
        match asked {
            Err(why) if state.problem.is_none() => ShareLink::Refused(why),
            _ => match link_to(&state, sessions, of, reach) {
                // What has a public link still is not stopped.
                on_the_tailnet if wish == LinkWish::Stop => {
                    match link_to(&state, sessions, of, Reach::Public) {
                        up @ ShareLink::Known(SharePhase::Shared, _) => up,
                        _ => on_the_tailnet,
                    }
                }
                became => became,
            },
        }
    }

    /// The ask for a public link, with where one may be made as it is now: the
    /// user may just have allowed it. Asked here, so that the task goes on
    /// looking after what is shared meanwhile. Off, nothing is run.
    async fn publish(&self, by: ShareAsker) -> Want {
        let ports = if self.on.borrow().on {
            let sharer = Arc::clone(&self.sharer);
            tokio::task::spawn_blocking(move || sharer.public())
                .await
                .unwrap_or_else(|err| PublicPorts::Unknown(err.to_string()))
        } else {
            PublicPorts::Unknown(IS_OFF.to_owned())
        };
        Want::Publish(by, ports)
    }

    /// Has the task do `ask`, and what it says once it has.
    fn ask(&self, ask: Order) -> impl Future<Output = Result<Did, String>> + Send + use<> {
        let (done, answer) = oneshot::channel();
        // A task that is gone drops `done`, which the wait then says.
        let _ = self.asks.send((ask, done));
        async move {
            answer
                .await
                .unwrap_or_else(|_| Err("Sharing ended meanwhile.".to_owned()))
        }
    }

    /// What a session starts with while pages are shared: this computer's own
    /// name, for Vite to answer to. Nothing while it is off or cannot share.
    fn session_env(&self) -> Vec<(OsString, OsString)> {
        lock(&self.shown.name)
            .iter()
            .map(|name| (VITE_HOST.into(), name.into()))
            .collect()
    }

    /// Ends every share, for good: the host is stopping.
    pub async fn stop(&self) {
        let keeping = lock(&self.keeping).take();
        if let Some(keeping) = keeping {
            // Dropped, the task drops its book, and what it holds ends.
            keeping.abort();
            let _ = keeping.await;
        }
    }
}

/// A public ask that is taken back when this is dropped, unless its order was
/// taken out first: an agent's call that is cancelled, whose connection closes
/// or whose session ends is dropped wherever it waits.
struct TakenBack<'a> {
    shares: &'a Shares,
    order: Option<Order>,
}

impl Drop for TakenBack<'_> {
    fn drop(&mut self) {
        if let Some(order) = self.order.take() {
            // Sent here; nobody waits for the answer.
            drop(self.shares.ask(order));
        }
    }
}

/// How far the link of `of` that opens for `reach` is.
fn link_to(state: &SharesState, sessions: &[u64], of: &ShareOf, reach: Reach) -> ShareLink {
    match of {
        ShareOf::Port(port) => link_in(state, sessions, *port, reach),
        ShareOf::Artifact(artifact) => artifact_in(state, artifact, reach),
    }
}

/// How far the link of `artifact` that opens for `reach` is.
fn artifact_in(state: &SharesState, artifact: &str, reach: Reach) -> ShareLink {
    if !state.on {
        return ShareLink::Off;
    }
    if let Some(problem) = &state.problem {
        return ShareLink::Problem(problem.clone());
    }
    let share = state.artifacts.iter().find(|of| of.artifact == artifact);
    let link = share.and_then(|share| match reach {
        Reach::Tailnet => share.tailnet.as_ref(),
        Reach::Public => share.public.as_ref(),
    });
    link.map_or(ShareLink::Unknown, |link| {
        known(
            link.phase,
            link.address.as_ref(),
            link.problem.as_ref(),
            link.allow_at.as_ref(),
        )
    })
}

/// A link that is this far, or why it is not to be.
fn known(
    phase: SharePhase,
    address: Option<&String>,
    problem: Option<&String>,
    allow_at: Option<&String>,
) -> ShareLink {
    match (problem, allow_at) {
        (Some(problem), Some(page)) => {
            ShareLink::Refused(format!("{problem} The user can allow them at {page}"))
        }
        (Some(problem), None) => ShareLink::Refused(problem.clone()),
        (None, _) => ShareLink::Known(phase, address.cloned()),
    }
}

/// How far the link of `port` that opens for `reach` is.
fn link_in(state: &SharesState, sessions: &[u64], port: u16, reach: Reach) -> ShareLink {
    if !state.on {
        return ShareLink::Off;
    }
    if let Some(problem) = &state.problem {
        return ShareLink::Problem(problem.clone());
    }
    // In the order of the sessions, as the ask itself went.
    let share = sessions.iter().find_map(|session| {
        state.shares.iter().find(|share| {
            share.source
                == ShareSource::SessionPort {
                    session: *session,
                    port,
                }
        })
    });
    let Some(share) = share else {
        return ShareLink::Unknown;
    };
    if reach == Reach::Tailnet {
        return ShareLink::Known(share.phase, share.address.clone());
    }
    let Some(public) = &share.public else {
        return ShareLink::Unknown;
    };
    known(
        public.phase,
        public.address.as_ref(),
        public.problem.as_ref(),
        public.allow_at.as_ref(),
    )
}

/// What the shares are kept by, one after the other.
enum Next {
    Look,
    Ask(Asked),
    /// What is left of an order that stopped an artifact's link.
    Stopped(Order),
    Linked,
    Done(book::Done),
}

/// Keeps the shares as they are to be: looks while it is on, on a timer, at a
/// session's end and when asked, takes in what the looks set going, and ends
/// it all as soon as it goes off, partway through any of it too.
async fn keep_shares(
    mut book: Book,
    mut on: watch::Receiver<Switch>,
    mut asks: mpsc::UnboundedReceiver<Asked>,
    mut exits: broadcast::Receiver<ExitNotice>,
) {
    let mut every = tokio::time::interval(LOOK_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut linked = book.links_moved();
    // What was linked before this host.
    linked.mark_changed();
    // The last time it went off that everything was ended for.
    let mut off_at = 0;
    loop {
        let now = *on.borrow_and_update();
        if now.off_at != off_at {
            book.close().await;
            off_at = now.off_at;
            linked.mark_changed();
        }
        if !now.on {
            tokio::select! {
                // The switch before an ask, which may have been made after it.
                biased;
                changed = on.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    linked.mark_changed();
                }
                asked = asks.recv() => match asked {
                    Some((order, done)) => {
                        let called_off = call_off(&mut book, &order).await;
                        let _ = done.send(if order.stops_an_artifact() {
                            called_off
                        } else {
                            Err(IS_OFF.to_owned())
                        });
                    }
                    None => return,
                },
                // Closed once the artifacts are gone, which is with the host.
                Ok(()) = linked.changed() => book.show_off().await,
            }
            continue;
        }
        let mut stopped = None;
        let next = tokio::select! {
            // The switch before an ask, which may have been made after it.
            biased;
            changed = on.changed() => {
                if changed.is_err() {
                    return;
                }
                continue;
            }
            _ = every.tick() => Next::Look,
            // Lagged is an end missed: looked at all the same. Closed is the
            // host stopping.
            ended = exits.recv() => {
                if matches!(ended, Err(broadcast::error::RecvError::Closed)) {
                    return;
                }
                Next::Look
            }
            asked = asks.recv() => match asked {
                Some((order, done)) if order.is_overtaken(off_at) => {
                    let _ = done.send(Err(WENT_OFF.to_owned()));
                    continue;
                }
                // Here, where the switch cannot cut it short.
                Some((order, done)) => match call_off(&mut book, &order).await {
                    // It is done already, whatever becomes of the rest.
                    Ok(did) if order.stops_an_artifact() => {
                        stopped = Some((done, did));
                        Next::Stopped(order)
                    }
                    Ok(_) => Next::Ask((order, done)),
                    Err(why) => {
                        let _ = done.send(Err(why));
                        continue;
                    }
                },
                None => return,
            },
            // Closed once the artifacts are gone, which is with the host.
            Ok(()) = linked.changed() => Next::Linked,
            done = book.next(), if book.is_busy() => Next::Done(done),
        };
        tokio::select! {
            biased;
            _ = on.wait_for(|now| !now.on || now.off_at != off_at) => {}
            () = async {
                match next {
                    Next::Look => book.look().await,
                    Next::Ask((order, done)) => {
                        let answer = match &order {
                            Order::Port(ask) => book.ask(ask).await,
                            Order::Artifact(ask) => {
                                book.ask_artifact(ask).await.map(|()| Did::Done)
                            }
                        };
                        let _ = done.send(answer);
                    }
                    Next::Stopped(order) => {
                        if let Order::Artifact(ask) = &order {
                            let _ = book.ask_artifact(ask).await;
                        }
                    }
                    Next::Linked => book.relink().await,
                    Next::Done(done) => book.apply(done),
                }
            } => {}
        }
        if let Some((done, did)) = stopped {
            let _ = done.send(Ok(did));
        }
        let now = *on.borrow();
        if now.on && now.off_at == off_at {
            book.keep_pending().await;
        }
    }
}

/// Stops the artifact's link an order is to stop, if that is what it is.
async fn call_off(book: &mut Book, order: &Order) -> Result<Did, String> {
    match order {
        Order::Artifact(ask) => book.call_off(ask).await,
        Order::Port(_) => Ok(Did::Done),
    }
}

impl Shares {
    /// What a client's `share` and `public` want, a public link being asked
    /// about first.
    async fn wanted(&self, share: bool, public: Option<bool>) -> Want {
        match (share, public) {
            (true, Some(true)) => self.publish(ShareAsker::User).await,
            (true, _) => Want::Share(ShareAsker::User),
            (false, Some(true)) => Want::Stop(Some(Reach::Public)),
            (false, Some(false)) => Want::Stop(Some(Reach::Tailnet)),
            (false, None) => Want::Stop(None),
        }
    }
}

impl Feature for Shares {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        router.handle_later::<SharesAsk>(
            |SharesAskRequest {
                 session,
                 port,
                 share,
                 public,
             }| {
                let shares = self.clone();
                let begun = self.begin();
                Ok(Box::pin(async move {
                    let want = shares.wanted(share, public).await;
                    let sessions = vec![session];
                    shares
                        .ask(Order::Port(Ask {
                            begun,
                            sessions,
                            port,
                            want,
                        }))
                        .await
                        .map(drop)
                }))
            },
        );
        router.handle_later::<ArtifactsShare>(
            |ArtifactShareRequest {
                 artifact,
                 share,
                 public,
             }| {
                let shares = self.clone();
                let begun = self.begin();
                Ok(Box::pin(async move {
                    let want = shares.wanted(share, public).await;
                    shares
                        .ask(Order::Artifact(ArtifactAsk {
                            begun,
                            artifact,
                            want,
                        }))
                        .await
                        .map(drop)
                }))
            },
        );
    }
}
