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
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use floti_protocol::channel::Router;
use floti_protocol::channels::sessions::SessionResources;
use floti_protocol::channels::shares::{
    Share, ShareAsker, SharePhase, ShareSource, SharesAsk, SharesAskRequest, SharesState,
    SharesStateChanged,
};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::{Caller, Feature, FeatureContext, ResourcesHandle};
use crate::server::records::ExitNotice;
use book::Book;
use stopped::Stopped;
pub use tailscale::{TailscaleAt, TailscaleProgram};

/// How often the sessions' ports are looked at while sharing is on: a
/// server coming up or going is seen within it.
const LOOK_EVERY: Duration = Duration::from_secs(4);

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

    /// Shares what listens at `target` as `https://<name>:<port>`, and
    /// answers once it has been read back as shared.
    fn share(&self, port: u16, target: SocketAddr) -> Result<Box<dyn Held>, NotShared>;

    /// Whether nothing on this computer listens on `port`.
    fn free(&self, port: u16) -> bool;
}

/// Something shared, until it is dropped.
trait Held: Send {
    /// Whether it is still shared.
    fn alive(&mut self) -> bool;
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
    /// The sessions it may be of, the first that has the port coming first.
    sessions: Vec<u64>,
    port: u16,
    /// For whom, or nobody to stop.
    share: Option<ShareAsker>,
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
}

/// What is asked of the task that keeps the shares, and where it answers once
/// it is done.
type Asked = (Ask, oneshot::Sender<Result<(), String>>);

/// The answer to an ask while the setting is off.
const IS_OFF: &str = "Sharing web pages is off.";

/// What the state goes to on every change.
type Told = Box<dyn Fn(&SharesState) + Send + Sync>;

/// The state clients and tools read, with the name sessions are told.
struct Shown {
    state: Mutex<SharesState>,
    name: Mutex<Option<String>>,
    told: Told,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shown {
    fn show(&self, state: SharesState, name: Option<String>) {
        *lock(&self.name) = name;
        let mut now = lock(&self.state);
        if *now != state {
            (self.told)(&state);
            *now = state;
        }
    }
}

/// The feature, and the handle on it for the rest of the host.
#[derive(Clone)]
pub(crate) struct Shares {
    shown: Arc<Shown>,
    on: watch::Sender<bool>,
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
                Box::pin(async move { resources.one_pass().await })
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
            shares.on.send_replace(now.share_pages);
        }
        let on = shares.on.clone();
        settings.on_change(move |settings| {
            on.send_if_modified(|on| {
                std::mem::replace(on, settings.share_pages) != settings.share_pages
            });
        });
        let env = shares.clone();
        context.hosted.use_session_env(move || env.session_env());
        Ok(shares)
    }

    /// Off, with a task that keeps the shares while it is on.
    fn keep(
        sharer: Arc<dyn Sharer>,
        ports: Box<dyn Fn() -> Later<Vec<SessionResources>> + Send>,
        ask: Box<dyn Fn(SocketAddr, String) -> Later<page::Answer> + Send>,
        told: Told,
        stopped: Stopped,
        exits: broadcast::Receiver<ExitNotice>,
    ) -> Self {
        let shown = Arc::new(Shown {
            state: Mutex::new(SharesState::default()),
            name: Mutex::new(None),
            told,
        });
        let (on, watched) = watch::channel(false);
        let (asks, asked) = mpsc::unbounded_channel();
        let book = Book::new(sharer, ports, ask, stopped, Arc::clone(&shown));
        let keeping = tokio::spawn(keep_shares(book, watched, asked, exits));
        Self {
            shown,
            on,
            asks,
            keeping: Arc::new(Mutex::new(Some(keeping))),
        }
    }

    /// Shares `port` of one of `sessions` for an agent, or stops sharing it,
    /// and what became of it.
    pub async fn link(&self, sessions: Vec<u64>, port: u16, share: bool) -> ShareLink {
        let asked = self
            .ask(Ask {
                sessions: sessions.clone(),
                port,
                share: share.then_some(ShareAsker::Agent),
            })
            .await;
        let state = lock(&self.shown.state);
        if !*self.on.borrow() {
            return ShareLink::Off;
        }
        match asked {
            Err(why) if state.problem.is_none() => ShareLink::Refused(why),
            _ => link_in(&state, &sessions, port),
        }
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

fn link_in(state: &SharesState, sessions: &[u64], port: u16) -> ShareLink {
    if !state.on {
        return ShareLink::Off;
    }
    if let Some(problem) = &state.problem {
        return ShareLink::Problem(problem.clone());
    }
    // In the order of the sessions, as the ask itself went.
    sessions
        .iter()
        .find_map(|session| {
            state.shares.iter().find(|share| {
                share.source
                    == ShareSource::SessionPort {
                        session: *session,
                        port,
                    }
            })
        })
        .map_or(ShareLink::Unknown, |Share { phase, address, .. }| {
            ShareLink::Known(*phase, address.clone())
        })
}

/// Keeps the shares as they are to be: looks while it is on, on a timer, at a
/// session's end and when asked, and ends them all as soon as it goes off,
/// partway through a look too.
async fn keep_shares(
    mut book: Book,
    mut on: watch::Receiver<bool>,
    mut asks: mpsc::UnboundedReceiver<Asked>,
    mut exits: broadcast::Receiver<ExitNotice>,
) {
    let mut every = tokio::time::interval(LOOK_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let is_on = *on.borrow_and_update();
        let mut asked_of = None;
        if is_on {
            tokio::select! {
                changed = on.changed() => if changed.is_err() { return },
                _ = every.tick() => {}
                // Lagged is an end missed: looked at all the same. Closed is
                // the host stopping.
                ended = exits.recv() => if matches!(ended, Err(broadcast::error::RecvError::Closed)) { return },
                asked = asks.recv() => match asked {
                    Some(asked) => asked_of = Some(asked),
                    None => return,
                },
            }
        } else {
            book.close().await;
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
        if !*on.borrow() {
            continue;
        }
        tokio::select! {
            biased;
            _ = on.wait_for(|on| !on) => {}
            () = async {
                match asked_of {
                    Some((ask, done)) => {
                        let _ = done.send(book.ask(&ask).await);
                    }
                    None => book.look().await,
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
             }| {
                Ok(Box::pin(self.ask(Ask {
                    sessions: vec![session],
                    port,
                    share: share.then_some(ShareAsker::User),
                })))
            },
        );
    }
}
