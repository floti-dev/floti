//! What the host shares of its sessions' servers (`shares:state`,
//! `shares:ask`).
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
//! What is shared, and when, is [`Book`]'s to decide, on facts from three
//! places: the sessions' ports (the processes-and-ports pass), what a port
//! answers ([`page`]) and a [`Sharer`], which does the sharing. Tailscale
//! ([`tailscale`]) is the one there is, and nothing else here names it.
//!
//! With the setting off nothing here runs: no pass, no request to a port, no
//! sharer's command, and nothing in a session's environment.

mod book;
mod page;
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
use floti_protocol::channels::shares::{
    ShareAsker, SharePhase, ShareSource, SharesAsk, SharesAskRequest, SharesState,
    SharesStateChanged,
};
use tokio::sync::{Notify, broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::resources::Pass;
use super::{Caller, Feature, FeatureContext, ResourcesHandle};
use crate::server::records::ExitNotice;
use book::Book;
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
enum Reach {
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

/// What is wanted of a port.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Want {
    /// A link on the tailnet, for whom.
    Share(ShareAsker),
    /// A public link, for whom, where they may be made.
    Publish(ShareAsker, PublicPorts),
    /// The end of one of its links, or of both.
    Stop(Option<Reach>),
}

/// What an agent wants of a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkWish {
    /// A link on the tailnet.
    Tailnet,
    /// A link for anybody.
    Public,
    /// The end of every link it has.
    Stop,
}

/// What became of a port an agent asked to share, or to stop sharing.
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
    /// It took too long to be made public, so it was called off.
    CalledOff,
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
type Asked = (Ask, oneshot::Sender<Result<(), String>>);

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
    /// Waits until `port` of one of `sessions` is no longer on its way to
    /// being shared.
    async fn settled(&self, sessions: &[u64], port: u16, reach: Reach) {
        loop {
            let moved = self.moved.notified();
            tokio::pin!(moved);
            moved.as_mut().enable();
            let now = link_in(&lock(&self.state), sessions, port, reach);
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
        let book = Book::new(Arc::clone(&sharer), ports, ask, stopped, Arc::clone(&shown));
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

    /// Does what an agent wants of `port` of one of `sessions`, and what
    /// became of it. A public link that is not there by then is called off, so
    /// that nothing goes public after the agent was told there is none.
    pub async fn link(&self, sessions: Vec<u64>, port: u16, wish: LinkWish) -> ShareLink {
        let begun = self.begin();
        let (want, reach) = match wish {
            LinkWish::Tailnet => (Want::Share(ShareAsker::Agent), Reach::Tailnet),
            LinkWish::Public => (self.publish(ShareAsker::Agent).await, Reach::Public),
            LinkWish::Stop => (Want::Stop(None), Reach::Tailnet),
        };
        let asked = self
            .ask(Ask {
                begun,
                sessions: sessions.clone(),
                port,
                want,
            })
            .await;
        if wish != LinkWish::Stop && asked.is_ok() {
            // Or as far as it is by then.
            let settled = self.shown.settled(&sessions, port, reach);
            let _ = tokio::time::timeout(SETTLES_WITHIN, settled).await;
        }
        let is_public = wish == LinkWish::Public && asked.is_ok();
        let became = self.became(asked, &sessions, port, wish, reach);
        let pending = matches!(became, ShareLink::Known(SharePhase::Starting, _));
        if is_public && (pending || matches!(became, ShareLink::Problem(_) | ShareLink::Unknown)) {
            // It answers once nothing of it runs. With no server left there
            // is nothing to stop.
            let _ = self
                .ask(Ask {
                    begun: self.begin(),
                    sessions,
                    port,
                    want: Want::Stop(Some(Reach::Public)),
                })
                .await;
            if pending {
                return ShareLink::CalledOff;
            }
        }
        became
    }

    /// What became of an agent's wish that was answered with `asked`.
    fn became(
        &self,
        asked: Result<(), String>,
        sessions: &[u64],
        port: u16,
        wish: LinkWish,
        reach: Reach,
    ) -> ShareLink {
        let state = lock(&self.shown.state);
        if !self.on.borrow().on {
            return ShareLink::Off;
        }
        match asked {
            Err(why) if state.problem.is_none() => ShareLink::Refused(why),
            _ => match link_in(&state, sessions, port, reach) {
                // What has a public link still is not stopped.
                on_the_tailnet if wish == LinkWish::Stop => {
                    match link_in(&state, sessions, port, Reach::Public) {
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
    fn ask(&self, ask: Ask) -> impl Future<Output = Result<(), String>> + Send + use<> {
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
    match (&public.problem, &public.allow_at) {
        (Some(problem), Some(page)) => {
            ShareLink::Refused(format!("{problem} The user can allow them at {page}"))
        }
        (Some(problem), None) => ShareLink::Refused(problem.clone()),
        (None, _) => ShareLink::Known(public.phase, public.address.clone()),
    }
}

/// What the shares are kept by, one after the other.
enum Next {
    Look,
    Ask(Asked),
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
    // The last time it went off that everything was ended for.
    let mut off_at = 0;
    loop {
        let now = *on.borrow_and_update();
        if !now.on || now.off_at != off_at {
            book.close().await;
            off_at = now.off_at;
            if now.on {
                continue;
            }
            tokio::select! {
                changed = on.changed() => if changed.is_err() { return },
                asked = asks.recv() => match asked {
                    Some((_, done)) => {
                        let _ = done.send(Err(IS_OFF.to_owned()));
                    }
                    None => return,
                },
            }
            continue;
        }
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
                Some((ask, done)) if ask.begun < off_at => {
                    let _ = done.send(Err(WENT_OFF.to_owned()));
                    continue;
                }
                Some(asked) => Next::Ask(asked),
                None => return,
            },
            done = book.next(), if book.is_busy() => Next::Done(done),
        };
        tokio::select! {
            biased;
            _ = on.wait_for(|now| !now.on || now.off_at != off_at) => {}
            () = async {
                match next {
                    Next::Look => book.look().await,
                    Next::Ask((ask, done)) => {
                        let _ = done.send(book.ask(&ask).await);
                    }
                    Next::Done(done) => book.apply(done),
                }
            } => {}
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
                    let want = match (share, public) {
                        (true, Some(true)) => shares.publish(ShareAsker::User).await,
                        (true, _) => Want::Share(ShareAsker::User),
                        (false, Some(true)) => Want::Stop(Some(Reach::Public)),
                        (false, Some(false)) => Want::Stop(Some(Reach::Tailnet)),
                        (false, None) => Want::Stop(None),
                    };
                    let sessions = vec![session];
                    shares
                        .ask(Ask {
                            begun,
                            sessions,
                            port,
                            want,
                        })
                        .await
                }))
            },
        );
    }
}
