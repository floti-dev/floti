//! Launch and live sessions, and plain terminals.
//!
//! Requests: the session list; start, the launcher's launch, a profile's
//! launch and a resume from history; rename, resize, focus and close with its
//! confirmation; the restore offer and restore; the plain terminals' open,
//! close, resize, shell list and the check of a shell the user typed; and
//! what a device's deliberate quit asks: the sessions it started
//! (`host:deviceSessions`) and the quit itself (`host:quit`).
//!
//! Events: `session:exit` with each finished row, `session:notify`,
//! `session:confirm` when a close has to be agreed to first,
//! `session:activate`, `pterm:exit`, and
//! two that carry state: `session:activity`, what each hosted session is
//! doing, and `sessions:overview`, every live agent session on the machine.
//! Both come from each backend's own records, read every [`ACTIVITY_POLL`]
//! and again at once after a launch, a rename or an exit, or else from the
//! OSC 7501 reports a session's program writes, read again at once when one
//! changes; they are sent whole only when they changed.
//!
//! Streams: each session's terminal (`session:data`) and each plain
//! terminal's (`pterm:data`).
//!
//! Every client subscribed to `session:exit` gets every exit. Only the exit
//! of a session a person started whose program exited by itself is worth an
//! OS notification ([`notifies`]): a stopped session was meant to end, and a
//! child's end is its parent's news. Such an exit is worth one for each client
//! whose user could not see the session, judged as today's app judges it
//! ([`Focus`]) from what the client last said on `session:focus`; each such
//! client, and only it, gets the finished row on `session:notify` and shows
//! the notification itself. A session a client closed is nobody's surprise
//! and notifies no one.
//!
//! A close without `force` of a session still running is not taken as meant:
//! every client subscribed to `session:confirm` is asked, the answer to the
//! close says the session was left running, and the session ends when a
//! client agrees on `session:confirmed`. The question outlives the request
//! because a request is answered at once and a person takes as long as they
//! take.
//!
//! Every request that reads the store, starts or ends a process, or reads
//! the disk is served off the connection's task ([`super::blocking`]).
//! Starts, launches, resumes and restores make new sessions and run side by
//! side, so one slow start holds up no other. A change to a session that
//! runs (a rename, a close and its answer, a remove, a quit) takes effect in
//! the order it was routed for each session it names, through the feature's
//! [`Keyed`] queue; a quit also waits for every start, launch and change its
//! connection asked for before it. The plain terminals' opens and closes take
//! effect one at a time, in order, through their own queue. A resize, a
//! size, the focus and a stream's attach answer from memory, inline, in
//! order with the keys typed on the same connection.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use floti_protocol::ClientChannels;
use floti_protocol::channel::{EventChannel as _, Router};
use floti_protocol::channels::common::{EndedBy, SessionRecord};
use floti_protocol::channels::host::{HostDeviceSessions, HostQuit};
use floti_protocol::channels::sessions::{
    BackgroundSessionRequest, CloseSessionRequest, CloseSessionResult, HistoryResume,
    ProfileLaunch, PtermCheckShell, PtermClose, PtermExit, PtermExited, PtermGiveSize, PtermList,
    PtermOpen, PtermResize, PtermShells, PtermStreamOpen, PtermTakeSize, PtermTerminal,
    RemovedSessions, RenameSessionRequest, SessionActivate, SessionActivity,
    SessionActivityChanged, SessionActivityState, SessionClose, SessionConfirm,
    SessionConfirmAnswer, SessionConfirmKind, SessionConfirmRequest, SessionConfirmed,
    SessionCrashed, SessionEndings, SessionExit, SessionFocus, SessionGiveSize, SessionLastLines,
    SessionLastLinesResult, SessionLaunch, SessionList, SessionNotTaken, SessionNotify,
    SessionOpenBackground, SessionRemove, SessionRename, SessionResize, SessionRestorable,
    SessionRestore, SessionSetNotify, SessionSize, SessionSizeResult, SessionStart,
    SessionStopBackground, SessionStreamOpen, SessionTakeSize, SessionTerminal, SessionsOverview,
    SessionsOverviewChanged, SetNotifyRequest, TerminalFollow,
};
use tokio::sync::broadcast::{self, error::RecvError};

use super::behind::Behind;
use super::blocking::{BlockingRoutes, Keyed, Ordered, earlier_here};
use super::terminals::TerminalList;
use super::{Caller, Feature, FeatureContext, Streams, TerminalAttachment, Viewer, push};
use crate::platform::process_table;
use crate::push::Push;
use crate::server::events::Events;
use crate::server::hosted::{Closing, Hosted, label_of, session_id};
use crate::server::records::ExitNotice;
use crate::session::{
    ActivityTracker, Attaching, ClientId, Session, SessionId, TermSize, TerminalExit, check_shell,
};

/// How often the backends' records are read for activity, as today's app
/// reads them. A read is a folder listing and one small file per live
/// session.
pub(crate) const ACTIVITY_POLL: Duration = Duration::from_millis(750);

pub(crate) struct Sessions {
    changing: Changing,
    activity: ActivityHandle,
    /// Every change to a session, in the order it was routed for each
    /// session it names, by the session's id.
    changes: Keyed<u64>,
    /// The plain terminals' opens and closes, in the order they were routed:
    /// an open reattaches to its folder's own terminal, which the one before
    /// it may have just opened or closed.
    terminals: Ordered,
    /// The list of plain terminals every client may have.
    listed: TerminalList,
}

/// What a change to the sessions works with, off the connection's task.
#[derive(Clone)]
struct Changing {
    hosted: Arc<Hosted>,
    events: Arc<Events>,
    confirms: Arc<Mutex<Confirms>>,
    focus: Arc<Mutex<Focus>>,
    /// Asks the activity pass to run now rather than at its next tick.
    nudge: mpsc::Sender<()>,
}

/// Closes waiting for a client to agree.
#[derive(Default)]
struct Confirms {
    next: u64,
    /// Each question's id, with the session it would end.
    pending: HashMap<u64, u64>,
}

/// Which sessions each client has on screen now, as each last said, whether
/// its window is in front, which client was in front last, and which sessions
/// a client closed.
#[derive(Debug, Default)]
pub(crate) struct Focus {
    seen: HashMap<ClientId, BTreeSet<u64>>,
    /// The clients whose window is not in front, as each last said. A client
    /// before protocol 4.3 never says, and sends no sessions instead.
    behind: BTreeSet<ClientId>,
    /// When each client's window last came to the front or said it was
    /// there, in the order those moments came: the higher, the more recent.
    fronted: HashMap<ClientId, u64>,
    /// The last moment handed out in `fronted`.
    moment: u64,
    /// Sessions a client asked to end, whose exit is expected.
    closed: BTreeSet<u64>,
}

impl Focus {
    /// `client` has `ids` on screen now, and nothing else, and its window is
    /// in front or not as `active` says; `None` from a client that does not
    /// say, whose `ids` are what its user can see.
    pub fn set(
        &mut self,
        client: ClientId,
        ids: impl IntoIterator<Item = u64>,
        active: Option<bool>,
    ) {
        self.seen.insert(client, ids.into_iter().collect());
        match active {
            Some(false) => {
                self.behind.insert(client);
            }
            Some(true) => {
                self.behind.remove(&client);
                self.moment += 1;
                self.fronted.insert(client, self.moment);
            }
            None => {
                self.behind.remove(&client);
            }
        }
    }

    /// Whether `client` has any of `ids` on screen, its window in front or
    /// not.
    pub fn shows_any(&self, client: ClientId, ids: &[u64]) -> bool {
        self.seen
            .get(&client)
            .is_some_and(|seen| ids.iter().any(|id| seen.contains(id)))
    }

    /// How recently `client`'s window was in front: higher is more recent,
    /// and 0 is never, as a client that never said.
    pub fn fronted(&self, client: ClientId) -> u64 {
        self.fronted.get(&client).copied().unwrap_or(0)
    }

    /// A client asked for session `id` to end: its exit is worth a
    /// notification for nobody.
    pub fn closing(&mut self, id: u64) {
        self.closed.insert(id);
    }

    /// Session `id` has ended: it is gone from every client's screen.
    pub fn forget(&mut self, id: u64) {
        self.closed.remove(&id);
        for ids in self.seen.values_mut() {
            ids.remove(&id);
        }
    }

    /// `client` has gone, and what it saw with it.
    pub fn leave(&mut self, client: ClientId) {
        self.seen.remove(&client);
        self.behind.remove(&client);
        self.fronted.remove(&client);
    }

    /// Whether session `id` ending is worth a notification for `client`:
    /// only when its user cannot see the session. A
    /// session with no panel on show is as unwatched as one in a window that
    /// is not in front, so a client whose window is not in front says it
    /// sees nothing, or says it is not in front. A client that never said
    /// is watching nothing. A session a client closed is worth a
    /// notification for nobody.
    pub fn worth_notifying(&self, client: ClientId, id: u64) -> bool {
        !self.closed.contains(&id) && !self.watches(client, id)
    }

    /// The clients whose user can see session `id`.
    pub fn watching(&self, id: u64) -> Vec<ClientId> {
        let clients = self.seen.keys().copied();
        clients.filter(|client| self.watches(*client, id)).collect()
    }

    /// Whether `client` has session `id` on screen, its window in front.
    fn watches(&self, client: ClientId, id: u64) -> bool {
        !self.behind.contains(&client)
            && self.seen.get(&client).is_some_and(|ids| ids.contains(&id))
    }
}

impl Sessions {
    /// Keeps what each client has on screen in `focus`, and gives `push` what
    /// each activity pass finds.
    pub fn new(
        context: &FeatureContext,
        focus: Arc<Mutex<Focus>>,
        push: Push,
    ) -> crate::Result<Self> {
        let hosted = Arc::clone(&context.hosted);
        let events = Arc::clone(&context.events);
        events.serve_events::<SessionExit>();
        events.serve_per_client::<SessionNotify>();
        events.serve_events::<SessionConfirm>();
        events.serve_events::<SessionActivate>();
        events.serve_events::<PtermExit>();

        let mut tracker = ActivityTracker::default();
        let first = read_activity(&hosted, &mut tracker, None, &push);
        events.serve_state::<SessionActivityChanged, _>(&first.states)?;
        events.serve_state::<SessionsOverviewChanged, _>(&first.overview)?;

        let (nudge, nudged) = mpsc::channel();
        // A new report is read at once, not at the next poll.
        let reported = nudge.clone();
        hosted.sessions().on_status_change(move || {
            // A reader that has stopped is a host that is stopping.
            let _ = reported.send(());
        });
        tokio::spawn(publish_exits(
            hosted.ledger().exits(),
            Arc::downgrade(&hosted),
            Arc::clone(&events),
            Arc::clone(&focus),
            push.clone(),
            nudge.clone(),
        ));
        let listed = TerminalList::serve(&hosted, &events, Arc::new(process_table::Native))?;
        tokio::spawn(publish_terminal_exits(
            hosted.terminals().exits(),
            Arc::clone(&events),
        ));
        let reader = Arc::new(ActivityReader {
            hosted: Arc::downgrade(&hosted),
            events: Arc::clone(&events),
            push,
            state: Mutex::new(ActivityState {
                tracker,
                behind: Behind::default(),
                last: first,
            }),
        });
        hosted.use_activity_reader(ActivityHandle(Arc::clone(&reader)));
        let watcher = Arc::clone(&reader);
        std::thread::Builder::new()
            .name("session activity".to_owned())
            .spawn(move || watcher.run(&nudged))
            .map_err(|err| crate::Error::io("start the session activity reader", err))?;

        Ok(Self {
            changing: Changing {
                hosted,
                events,
                confirms: Arc::new(Mutex::new(Confirms::default())),
                focus,
                nudge,
            },
            activity: ActivityHandle(reader),
            changes: Keyed::default(),
            terminals: Ordered::default(),
            listed,
        })
    }

    /// The activity pass, for what inside the host reads the listing.
    pub fn activity(&self) -> ActivityHandle {
        self.activity.clone()
    }

    /// The user's own changes to a session, for an agent's tools.
    pub fn changes(&self) -> SessionChanges {
        SessionChanges {
            hosted: Arc::downgrade(&self.changing.hosted),
            focus: Arc::clone(&self.changing.focus),
            nudge: self.changing.nudge.clone(),
            push: self.activity.push().clone(),
        }
    }

    fn attach_session(
        &self,
        viewer: Viewer,
        open: SessionStreamOpen,
    ) -> Result<TerminalAttachment, String> {
        let SessionStreamOpen { id, watch, follow } = open;
        let session = session_id(id)
            .and_then(|id| self.changing.hosted.sessions().get(id))
            .ok_or_else(|| format!("Session {id} is not running on this host."))?;
        attach(viewer, session, watch, follow)
    }

    fn attach_terminal(
        &self,
        viewer: Viewer,
        open: PtermStreamOpen,
    ) -> Result<TerminalAttachment, String> {
        let PtermStreamOpen { id, watch, follow } = open;
        let session = self.changing.hosted.open_terminal_at(id)?;
        attach(viewer, session, watch, follow)
    }
}

impl Changing {
    /// The activity pass runs now: something it reads has just moved.
    fn moved(&self) {
        // A reader that has stopped is a host that is stopping.
        let _ = self.nudge.send(());
    }

    /// Ends a session, asking first when it is still running and the close
    /// is not forced.
    fn close(&self, request: CloseSessionRequest) -> Result<CloseSessionResult, String> {
        if self.hosted.running(request.id).is_err() {
            // Ended already: closing it is done.
            return Ok(CloseSessionResult { closed: true });
        }
        if request.force {
            self.end(request.id);
            return Ok(CloseSessionResult { closed: true });
        }
        let (record, agent) = self
            .hosted
            .describe(request.id)
            .ok_or_else(|| format!("This host does not know session {}.", request.id))?;
        let label = label_of(&record);
        // The agents it started end with it unless they were started to
        // outlive it: the question names both.
        let closing = self.hosted.closing(request.id);
        let question = {
            let mut confirms = lock(&self.confirms);
            confirms.next += 1;
            let id = confirms.next;
            confirms.pending.insert(id, request.id);
            SessionConfirmRequest {
                id,
                kind: SessionConfirmKind::CloseSession,
                message: format!("\u{201c}{label}\u{201d} is still running."),
                detail: close_detail(&agent, &record.cwd, &closing),
                confirm_label: close_button(closing.ending.len()),
                session_names: std::iter::once(label)
                    .chain(closing.ending.iter().map(|(_, name)| name.clone()))
                    .collect(),
                ending_ids: closing.ending.iter().map(|(id, _)| *id).collect(),
                outliving_ids: closing.outliving.iter().map(|(id, _)| *id).collect(),
            }
        };
        self.events
            .emit::<SessionConfirm>(&question)
            .map_err(|err| err.to_string())?;
        Ok(CloseSessionResult { closed: false })
    }

    /// The session a close's question `answer` answers, taken from the
    /// questions waiting, so only the first answer to a question counts;
    /// `None` when it was answered already or never asked.
    fn answered(&self, answer: &SessionConfirmAnswer) -> Option<u64> {
        lock(&self.confirms).pending.remove(&answer.id)
    }

    /// A client's answer to a close's question about `session`.
    fn confirmed(&self, answer: &SessionConfirmAnswer, session: Option<u64>) -> Result<(), String> {
        let session = session.ok_or_else(|| "This has already been answered.".to_owned())?;
        if answer.agreed {
            self.end(session);
        }
        Ok(())
    }

    /// `client`'s device is quitting on purpose: what it opened ends, as
    /// [`Hosted::quit`] says. A session ended this way was meant to end, so
    /// its exit is worth a notification for nobody.
    fn quit(&self, client: ClientId, end: bool) -> Result<(), String> {
        let device = self
            .hosted
            .device_of(client)
            .ok_or_else(|| "This connection has no device to quit.".to_owned())?;
        if end {
            let mut focus = lock(&self.focus);
            for session in self.hosted.started_by(&device) {
                focus.closing(session.id);
            }
        }
        self.hosted.quit(&device, end);
        self.moved();
        Ok(())
    }

    fn end(&self, id: u64) {
        end(&self.hosted, &self.focus, id, None);
    }
}

/// Attaches `viewer` to `session`: the stream carries its current screen, then
/// its live output, with what `follow` asks for. With `watching`, the viewer's
/// keys and sizes reach nothing.
fn attach(
    viewer: Viewer,
    session: Arc<Session>,
    watching: bool,
    follow: Option<TerminalFollow>,
) -> Result<TerminalAttachment, String> {
    let how = Attaching {
        watching,
        phone: viewer.phone,
        follow: viewer.following(follow),
    };
    let attachment = session
        .attach_as(viewer.client, how)
        .map_err(|err| err.to_string())?;
    Ok(TerminalAttachment {
        session,
        attachment,
    })
}

impl Feature for Sessions {
    fn requests<'a>(&'a self, Caller { client, protocol }: Caller, router: &mut Router<'a>) {
        let changing = || self.changing.clone();
        let hosted = || Arc::clone(&self.changing.hosted);
        let live = &self.changing.hosted;
        let changes = &self.changes;
        router
            .handle_blocking::<SessionList, _>(move |()| {
                let hosted = hosted();
                move || hosted.list()
            })
            .handle_blocking::<SessionEndings, _>(move |request| {
                let hosted = hosted();
                move || Ok(hosted.endings(&request.ids))
            })
            .handle_blocking::<SessionCrashed, _>(move |()| {
                let hosted = hosted();
                move || hosted.crashed()
            })
            // A start makes a new session: starts run side by side.
            .handle_blocking::<SessionStart, _>(move |request| {
                let changing = changing();
                move || {
                    let started = changing.hosted.start(client, request);
                    changing.moved();
                    started.map(|launched| launched.session)
                }
            })
            .handle_blocking::<SessionLaunch, _>(move |request| {
                let changing = changing();
                move || {
                    let launched = changing.hosted.launch(client, request);
                    changing.moved();
                    launched.map(|launched| launched.known_at(protocol))
                }
            })
            .handle_blocking::<SessionNotTaken, _>(move |request| {
                let hosted = hosted();
                move || {
                    hosted.not_taken(&request).map(|parts| {
                        parts
                            .into_iter()
                            .filter(|part| part.known_at(protocol))
                            .collect()
                    })
                }
            })
            .handle_blocking::<ProfileLaunch, _>(move |request| {
                let changing = changing();
                move || {
                    let launched = changing.hosted.launch_profile(client, request);
                    changing.moved();
                    launched
                }
            })
            .handle_blocking::<HistoryResume, _>(move |request| {
                let changing = changing();
                move || {
                    let resumed = changing.hosted.resume(client, request);
                    changing.moved();
                    resumed
                }
            })
            .handle_keyed::<SessionRename, _, _, _>(changes, move |request| {
                let changing = changing();
                ([request.id], move || {
                    let renamed = changing.hosted.rename(request);
                    changing.moved();
                    renamed
                })
            })
            .handle_keyed::<SessionSetNotify, _, _, _>(changes, move |request| {
                let changing = changing();
                let push = self.activity.push().clone();
                ([request.session], move || {
                    let kept = changing.hosted.set_notify(request);
                    push.levels_changed();
                    changing.moved();
                    kept
                })
            })
            .handle_blocking::<SessionOpenBackground, _>(move |request| {
                let changing = changing();
                move || {
                    let opened = changing.hosted.open_background(client, request);
                    changing.moved();
                    opened
                }
            })
            .handle_blocking::<SessionStopBackground, _>(move |request| {
                // The stop waits for the agent's own command to exit.
                let changing = changing();
                move || {
                    let stopped = changing.hosted.stop_background(&request);
                    // Its record is gone once it stopped: the lists say so now.
                    changing.moved();
                    stopped
                }
            })
            .handle_keyed::<SessionRemove, _, _, _>(changes, move |request| {
                let changing = changing();
                (request.ids.clone(), move || {
                    let removed = changing.hosted.remove_kept(&request.ids);
                    changing.moved();
                    Ok(RemovedSessions {
                        removed: u32::try_from(removed).unwrap_or(u32::MAX),
                    })
                })
            })
            .handle_keyed::<SessionClose, _, _, _>(changes, move |request| {
                let changing = changing();
                ([request.id], move || changing.close(request))
            })
            .handle_keyed::<SessionConfirmed, _, _, _>(changes, move |answer| {
                // Taken now, so a second answer routed after this one finds
                // the question answered.
                let changing = changing();
                let session = changing.answered(&answer);
                (session, move || changing.confirmed(&answer, session))
            })
            .handle::<SessionResize>(move |request| live.resize(client, request))
            .handle::<SessionTakeSize>(move |request| live.take_size(client, request))
            .handle::<SessionGiveSize>(move |request| {
                live.give_size(client, request.host_session_id)
            })
            .handle::<SessionSize>(|request| {
                live.size(request.id).map(|size| SessionSizeResult {
                    cols: size.cols,
                    rows: size.rows,
                })
            })
            .handle::<SessionLastLines>(|request| {
                Ok(SessionLastLinesResult {
                    lines: session_id(request.host_session_id)
                        .map(|id| live.ledger().last_lines_of(id))
                        .unwrap_or_default(),
                })
            })
            .handle::<SessionFocus>(move |request| {
                lock(&self.changing.focus).set(client, request.ids, request.active);
                Ok(())
            })
            .handle_blocking::<SessionRestorable, _>(move |()| {
                let hosted = hosted();
                move || Ok(hosted.restorable())
            })
            .handle_blocking::<HostDeviceSessions, _>(move |()| {
                let hosted = hosted();
                move || {
                    Ok(hosted
                        .device_of(client)
                        .map(|device| hosted.started_by(&device))
                        .unwrap_or_default())
                }
            })
            // After every change routed before it to a session that runs now,
            // any of which it may end, and after the work this connection
            // asked for before it: a start still in flight ends with the quit
            // rather than outliving it.
            .handle_keyed::<HostQuit, _, _, _>(changes, move |request| {
                let changing = changing();
                let earlier = earlier_here();
                let running: Vec<u64> = live
                    .sessions()
                    .list()
                    .iter()
                    .filter_map(|session| u64::try_from(session.id().0).ok())
                    .collect();
                (running, move || {
                    earlier.wait();
                    changing.quit(client, request.end)
                })
            })
            .handle_blocking::<SessionRestore, _>(move |request| {
                let changing = changing();
                move || {
                    let restored = changing.hosted.restore(client, request);
                    changing.moved();
                    Ok(restored.known_at(protocol))
                }
            })
            // Found once, on the first ask, by looking on the disk.
            .handle_blocking::<PtermShells, _>(move |()| {
                let hosted = hosted();
                move || Ok(hosted.terminals().shells())
            })
            .handle_blocking::<PtermCheckShell, _>(|request| move || Ok(check_shell(&request.path)))
            .handle_ordered::<PtermOpen, _>(&self.terminals, move |request| {
                let hosted = hosted();
                move || hosted.open_terminal(client, request)
            })
            .handle_ordered::<PtermClose, _>(&self.terminals, move |request| {
                let hosted = hosted();
                move || {
                    hosted.terminals().close(request.id);
                    Ok(())
                }
            })
            .handle::<PtermResize>(move |request| {
                live.terminals().resize(
                    client,
                    request.id,
                    TermSize::new(request.cols, request.rows),
                )
            })
            .handle::<PtermTakeSize>(move |request| live.take_terminal_size(client, request))
            .handle::<PtermGiveSize>(move |request| live.give_terminal_size(client, request.id));
    }

    fn streams<'a>(&'a self, streams: &mut Streams<'a>) {
        streams
            .handle::<SessionTerminal>(|viewer, open| self.attach_session(viewer, open))
            .handle::<PtermTerminal>(|viewer, open| self.attach_terminal(viewer, open));
    }

    fn subscriptions_changed(&self, client: ClientId, channels: &ClientChannels<'_>) {
        let listens = !channels.subscriptions_to(PtermList::NAME).is_empty();
        self.listed.watched_by(client, listens);
    }

    fn client_left(&self, client: ClientId) {
        self.listed.watched_by(client, false);
        lock(&self.changing.focus).leave(client);
        self.changing.hosted.client_left(client);
    }
}

/// What one read of the backends' records gave.
struct Activity {
    states: Vec<SessionActivityState>,
    overview: SessionsOverview,
    /// How many times a child's report has been set or cleared. The states
    /// carry neither, but a client lists a child's report with its row when
    /// the states are published, so a report moves the publication.
    reports: u64,
    /// How many times an agent has titled its session, for the same reason:
    /// a client lists a session's title with its row.
    titles: u64,
    /// How many times a stopped child stopped being kept, for the same
    /// reason: a client lists whether a child is kept with its row.
    kept: u64,
    /// How many times what phones are told of a session changed, for the same
    /// reason: a client lists that with its row.
    notify: u64,
}

impl Activity {
    /// Whether `next` says anything different. When the records were read
    /// is not part of it: it moves on every read by construction.
    fn same_as(&self, next: &Activity) -> bool {
        self.states == next.states
            && self.overview.sessions == next.overview.sessions
            && self.reports == next.reports
            && self.titles == next.titles
            && self.kept == next.kept
            && self.notify == next.notify
    }
}

/// `behind` tells which idle session has work behind it. Without it no
/// conversation is read, which can take long the first time.
fn read_activity(
    hosted: &Hosted,
    tracker: &mut ActivityTracker,
    behind: Option<&mut Behind>,
    push: &Push,
) -> Activity {
    let views = hosted.views();
    let registries = hosted.registries();
    let now = now_ms();
    let mut pass = tracker.pass(&views, &registries, now);
    // A cleared conversation: the row has to know which one a crash would
    // have taken.
    for (id, conversation) in &pass.moved {
        hosted.note_conversation(*id, conversation);
    }
    let over = behind.map_or_else(HashSet::new, |behind| {
        behind.mark(hosted, &mut pass.states, &mut pass.overview, now);
        behind.over(&views, &pass.states, now)
    });
    hosted.show_prompts(&mut pass.states, &pass.overview);
    // What one that works waits for of a local model, which its own agent
    // cannot say.
    for state in &mut pass.states {
        if state.activity == Some(SessionActivity::Busy)
            && let Ok(id) = i64::try_from(state.id)
            && let Some((doing, far)) = hosted.local_model_doing(SessionId(id))
        {
            state.doing = Some(doing);
            state.progress = far;
        }
    }
    // What each agent's child is doing is news for its parent.
    hosted.observe_activity(&views, &pass.states, &pass.overview);
    // And of any session, for the phones that are not here to see it.
    push.observe(push::sessions_now(&pass.states, &pass.overview, &over));
    Activity {
        states: pass.states,
        overview: pass.overview,
        reports: hosted.report_revision(),
        titles: hosted.title_revision(),
        kept: hosted.kept_revision(),
        notify: hosted.notify_revision(),
    }
}

/// The one reader of the backends' records: on a timer and at once when
/// nudged ([`ActivityReader::run`]), and whenever something in the host asks
/// for the listing as of now ([`ActivityHandle::read_now`]). Each read is
/// published to the clients when it changed anything.
struct ActivityReader {
    hosted: Weak<Hosted>,
    events: Arc<Events>,
    push: Push,
    /// The joins kept from pass to pass and the last read, behind one lock,
    /// so two reads never interleave.
    state: Mutex<ActivityState>,
}

struct ActivityState {
    tracker: ActivityTracker,
    behind: Behind,
    last: Activity,
}

impl ActivityReader {
    fn run(&self, nudged: &mpsc::Receiver<()>) {
        loop {
            match nudged.recv_timeout(ACTIVITY_POLL) {
                Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            // Several nudges at once are one read.
            while nudged.try_recv().is_ok() {}
            if self.read_now().is_none() {
                return;
            }
        }
    }

    /// Reads the records now, publishes what changed, and answers the
    /// machine-wide listing; `None` once the host has gone.
    fn read_now(&self) -> Option<SessionsOverview> {
        let hosted = self.hosted.upgrade()?;
        let mut state = lock(&self.state);
        let ActivityState {
            tracker, behind, ..
        } = &mut *state;
        let next = read_activity(&hosted, tracker, Some(behind), &self.push);
        drop(hosted);
        let overview = next.overview.clone();
        state.publish(next, &self.events);
        Some(overview)
    }
}

/// What a user does to a session, for the tools that do it. Holds the sessions
/// weakly. Every call is blocking.
#[derive(Clone)]
pub(crate) struct SessionChanges {
    hosted: Weak<Hosted>,
    focus: Arc<Mutex<Focus>>,
    nudge: mpsc::Sender<()>,
    push: Push,
}

impl SessionChanges {
    /// The activity pass runs now: something it reads has just moved.
    pub fn moved(&self) {
        // A reader that has stopped is a host that is stopping.
        let _ = self.nudge.send(());
    }

    /// `change`, then the activity pass at once.
    fn change<T>(&self, change: impl FnOnce(&Hosted) -> Result<T, String>) -> Result<T, String> {
        let hosted = self
            .hosted
            .upgrade()
            .ok_or_else(|| "The host is stopping.".to_owned())?;
        let changed = change(&hosted);
        // A reader that has stopped is a host that is stopping.
        let _ = self.nudge.send(());
        changed
    }

    /// Ends session `id` as the user's End session does, once they agreed, for
    /// the agent of session `me`.
    ///
    /// # Errors
    ///
    /// It is not running on this host.
    pub fn end(&self, me: SessionId, id: u64) -> Result<(), String> {
        self.change(|hosted| {
            hosted.running(id)?;
            end(hosted, &self.focus, id, Some(me));
            Ok(())
        })
    }

    /// Ends a session its agent runs in the background, as the user's Stop
    /// does.
    pub fn stop_background(&self, request: &BackgroundSessionRequest) -> Result<(), String> {
        self.change(|hosted| hosted.stop_background(request))
    }

    /// Names a session as the user's Rename does.
    pub fn rename(&self, request: RenameSessionRequest) -> Result<SessionRecord, String> {
        self.change(|hosted| hosted.rename(request))
    }

    /// Chooses what phones are told of a session as the user's menu does.
    pub fn set_notify(&self, request: SetNotifyRequest) -> Result<SessionRecord, String> {
        let kept = self.change(|hosted| hosted.set_notify(request));
        self.push.levels_changed();
        kept
    }
}

/// Ends session `id` of `hosted`, which a person asked for, or the agent of
/// session `agent`.
fn end(hosted: &Hosted, focus: &Mutex<Focus>, id: u64, agent: Option<SessionId>) {
    // Before the session is ended, so its exit is judged as closed.
    lock(focus).closing(id);
    hosted.end(&CloseSessionRequest { id, force: true }, agent);
}

/// The activity pass, for what inside the host asks for the listing as of
/// now: a session tool re-reads it for every call.
#[derive(Clone)]
pub(crate) struct ActivityHandle(Arc<ActivityReader>);

impl ActivityHandle {
    /// What tells phones of the sessions it reads.
    pub fn push(&self) -> &Push {
        &self.0.push
    }

    /// Every live agent session on the machine, read now. `None` once the
    /// host has gone. Blocking: it reads each backend's records.
    pub fn read_now(&self) -> Option<SessionsOverview> {
        self.0.read_now()
    }
}

impl ActivityState {
    fn publish(&mut self, next: Activity, events: &Events) {
        if self.last.same_as(&next) {
            return;
        }
        if self.last.overview.sessions != next.overview.sessions
            && let Err(err) = events.set_state::<SessionsOverviewChanged, _>(&next.overview)
        {
            log_line!("floti host: {err}");
        }
        if (self.last.states != next.states
            || self.last.reports != next.reports
            || self.last.titles != next.titles
            || self.last.kept != next.kept
            || self.last.notify != next.notify)
            && let Err(err) = events.set_state::<SessionActivityChanged, _>(&next.states)
        {
            log_line!("floti host: {err}");
        }
        self.last = next;
    }
}

/// Each session that ends, as its finished row: on `session:exit` to every
/// subscriber, and on `session:notify` to each client for which the exit is
/// worth a notification. Holds the sessions weakly, so the store is let go
/// when the host is; the exits close then and this ends.
async fn publish_exits(
    mut exits: broadcast::Receiver<ExitNotice>,
    hosted: Weak<Hosted>,
    events: Arc<Events>,
    focus: Arc<Mutex<Focus>>,
    push: Push,
    nudge: mpsc::Sender<()>,
) {
    loop {
        match exits.recv().await {
            Ok(notice) => {
                let Some(hosted) = hosted.upgrade() else {
                    return;
                };
                let _ = nudge.send(());
                let Ok(mut record) = hosted.record(notice.session) else {
                    continue;
                };
                // A client resumes it by the conversation it was in last,
                // which a cleared one is not in any more.
                if let Ok(last) = hosted.conversation_of(record.id)
                    && last.conversation.is_some()
                {
                    record.conversation_id = last.conversation;
                }
                // As below, before it leaves every screen.
                match hosted.users_crash(&record) {
                    Ok(Some(code)) => push.crashed(record.id, code),
                    Ok(None) => {}
                    Err(err) => log_line!("floti host: {err}"),
                }
                // Judged before the session leaves every screen, against
                // what each client listening now last said it sees, and sent
                // before the exit, so a client that has the exit has any
                // notification for it too.
                {
                    let mut focus = lock(&focus);
                    let clients = if notifies(&record) {
                        events.clients()
                    } else {
                        Vec::new()
                    };
                    for client in clients {
                        if focus.worth_notifying(client, record.id)
                            && let Err(err) = events.emit_to::<SessionNotify>(client, &record)
                        {
                            log_line!("floti host: {err}");
                        }
                    }
                    focus.forget(record.id);
                }
                if let Err(err) = events.emit::<SessionExit>(&record) {
                    log_line!("floti host: {err}");
                }
            }
            // Missed exits are missed events; the clients see a gap in the
            // numbers and list again.
            Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
    }
}

/// Whether a session's end is worth an OS notification to anybody: only when
/// a person started it and its program exited by itself. A session stopped by
/// anyone was meant to end, a lost one is offered back by the restore offer,
/// and a child's end, however it came, is its parent's news (a child that
/// needs a person raises its own needs-you notice).
fn notifies(record: &SessionRecord) -> bool {
    record.parent_id.is_none() && record.ended_by == Some(EndedBy::Exited)
}

/// Each plain terminal whose shell ended, on `pterm:exit`.
async fn publish_terminal_exits(mut exits: broadcast::Receiver<TerminalExit>, events: Arc<Events>) {
    loop {
        match exits.recv().await {
            Ok(exit) => {
                if let Err(err) = events.emit::<PtermExit>(&terminal_exited(exit)) {
                    log_line!("floti host: {err}");
                }
            }
            Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
    }
}

/// What a client is told of a plain terminal whose shell ended.
fn terminal_exited(exit: TerminalExit) -> PtermExited {
    PtermExited {
        id: u64::try_from(exit.id.0).unwrap_or(0),
        // Windows reports an NTSTATUS such as 0xC0000005 as a `u32`; the
        // signed value (-1073741819) is what PowerShell's `$LASTEXITCODE`
        // says, so keep the low 32 bits and never clamp.
        exit_code: exit.code as i32,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The close question's button: `End session` when only the session ends,
/// `End 4 sessions` when it and three others do. `ending` is how many end
/// beyond the session itself.
fn close_button(ending: usize) -> String {
    match ending {
        0 => "End session".to_owned(),
        more => format!("End {} sessions", more + 1),
    }
}

/// What the close question says of a session: its agent and folder, and the
/// sessions that end with it, which the client lists. The ones that keep
/// running are named by the client from the ids the question carries.
fn close_detail(agent: &str, cwd: &str, closing: &Closing) -> String {
    match closing.ending.len() {
        0 => format!("Ending it stops the {agent} session in {cwd}."),
        // The sessions follow as a list, which the client draws from the ids.
        1 => format!(
            "Ending it stops the {agent} session in {cwd}. It also ends the session it started:"
        ),
        count => format!(
            "Ending it stops the {agent} session in {cwd}. It also ends the {count} sessions it started:"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ClientId = ClientId(1);
    const B: ClientId = ClientId(2);

    #[test]
    fn a_close_question_counts_the_session_and_what_ends_with_it_and_names_who_keeps_running() {
        assert_eq!(close_button(0), "End session");
        assert_eq!(close_button(3), "End 4 sessions");

        let alone = Closing::default();
        assert_eq!(
            close_detail("Claude Code", "C:/work", &alone),
            "Ending it stops the Claude Code session in C:/work."
        );
        let family = Closing {
            ending: vec![(2, "worker".into()), (3, "helper".into())],
            outliving: vec![(4, "watcher".into())],
        };
        assert_eq!(
            close_detail("Claude Code", "C:/work", &family),
            "Ending it stops the Claude Code session in C:/work. It also ends the 2 sessions it started:"
        );
    }

    #[test]
    fn a_shell_that_exited_above_i32_is_told_as_the_signed_code_powershell_says() {
        use crate::session::SessionId;
        for (code, told) in [
            (0, 0),
            (3, 3),
            (0xC000_0005, -1_073_741_819),
            (u32::MAX, -1),
        ] {
            let exit = TerminalExit {
                id: SessionId(7),
                code,
            };
            let ended = terminal_exited(exit);
            assert_eq!(ended.id, 7);
            assert_eq!(ended.exit_code, told, "{code}");
        }
    }

    #[test]
    fn an_exit_is_worth_a_notification_only_for_a_client_whose_user_cannot_see_it() {
        let mut focus = Focus::default();
        // Nobody has said what they see: every exit is unwatched.
        assert!(focus.worth_notifying(A, 7));

        focus.set(A, [7, 9], None);
        focus.set(B, [9], None);
        assert_eq!(focus.watching(7), [A]);
        assert!(!focus.worth_notifying(A, 7), "on A's screen");
        assert!(focus.worth_notifying(B, 7), "in a tab B's user cannot see");
        assert!(!focus.worth_notifying(B, 9));

        // A window that is not in front sees nothing.
        focus.set(A, [], None);
        assert!(focus.worth_notifying(A, 7));

        // An ended session leaves every screen.
        focus.forget(9);
        assert!(focus.worth_notifying(B, 9));

        // A client that has gone takes what it saw with it.
        focus.set(B, [4], None);
        focus.leave(B);
        assert!(focus.worth_notifying(B, 4));
    }

    #[test]
    fn a_window_that_says_it_is_behind_keeps_its_sessions_on_screen_but_watches_none() {
        let mut focus = Focus::default();
        assert_eq!(focus.fronted(A), 0, "never said");

        focus.set(A, [7], Some(true));
        focus.set(B, [9], Some(true));
        assert!(
            focus.fronted(B) > focus.fronted(A),
            "B came to the front last"
        );
        assert!(!focus.worth_notifying(A, 7));

        // Behind: still showing 7, but nobody is watching it.
        focus.set(A, [7], Some(false));
        assert!(focus.shows_any(A, &[3, 7]));
        assert!(!focus.shows_any(A, &[9]));
        assert!(focus.worth_notifying(A, 7));
        assert!(focus.watching(7).is_empty());
        // Going behind is no moment in front.
        assert!(focus.fronted(B) > focus.fronted(A));

        // In front again: the most recent.
        focus.set(A, [7], Some(true));
        assert!(focus.fronted(A) > focus.fronted(B));
        assert!(!focus.worth_notifying(A, 7));

        focus.leave(A);
        assert_eq!(focus.fronted(A), 0);
        assert!(!focus.shows_any(A, &[7]));
    }

    fn ended(
        parent_id: Option<u64>,
        ended_by: Option<EndedBy>,
        exit_code: Option<i32>,
    ) -> SessionRecord {
        SessionRecord {
            notify: None,
            thread: None,
            id: 7,
            name: "floti-7".to_owned(),
            label: None,
            title: None,
            cwd: "C:/work".to_owned(),
            branch: None,
            project_path: None,
            profile_id: None,
            argv: Vec::new(),
            conversation_id: None,
            backend: floti_protocol::BackendId::claude_code(),
            status: floti_protocol::channels::common::SessionStatus::Exited,
            started_at: "2026-11-07T10:00:00.000Z".to_owned(),
            ended_at: Some("2026-11-07T10:05:00.000Z".to_owned()),
            duration_ms: Some(300_000),
            exit_code,
            parent_id,
            parent_name: parent_id.map(|_| "lead".to_owned()),
            agent: None,
            command: None,
            stopped: ended_by.is_some_and(|by| by != EndedBy::Exited),
            ended_by,
            kept: false,
            last_report: None,
            outlive: false,
            permission_mode: None,
            launched_as: None,
        }
    }

    #[test]
    fn only_a_session_a_person_started_whose_program_exited_by_itself_is_worth_a_notification() {
        // A person's session that exited by itself, with any code.
        assert!(notifies(&ended(None, Some(EndedBy::Exited), Some(2))));
        assert!(notifies(&ended(None, Some(EndedBy::Exited), Some(0))));
        // Stopped by anyone, it was meant to end.
        for by in [EndedBy::Person, EndedBy::Floti, EndedBy::Parent] {
            assert!(!notifies(&ended(None, Some(by), Some(1))), "{by:?}");
        }
        // A child's end is its parent's news, however it came.
        for by in [
            EndedBy::Exited,
            EndedBy::Parent,
            EndedBy::Person,
            EndedBy::Floti,
        ] {
            assert!(!notifies(&ended(Some(3), Some(by), Some(1))), "{by:?}");
        }
        // A lost session says nothing of how it ended, and the restore offer
        // is its way back.
        assert!(!notifies(&ended(None, None, None)));
    }

    #[test]
    fn a_title_set_a_child_no_longer_kept_or_a_new_notification_level_moves_the_activity_publication_as_a_report_does()
     {
        let read = |reports, titles, kept, notify| Activity {
            states: Vec::new(),
            overview: SessionsOverview {
                sessions: Vec::new(),
                read_at_ms: 1,
            },
            reports,
            titles,
            kept,
            notify,
        };
        assert!(read(0, 0, 0, 0).same_as(&read(0, 0, 0, 0)));
        assert!(!read(0, 0, 0, 0).same_as(&read(0, 1, 0, 0)), "a title");
        assert!(!read(0, 0, 0, 0).same_as(&read(1, 0, 0, 0)), "a report");
        assert!(
            !read(0, 0, 0, 0).same_as(&read(0, 0, 1, 0)),
            "a child no longer kept"
        );
        assert!(!read(0, 0, 0, 0).same_as(&read(0, 0, 0, 1)), "a level");
    }

    #[test]
    fn a_session_a_client_closed_is_worth_a_notification_for_nobody_until_it_has_ended() {
        let mut focus = Focus::default();
        focus.set(A, [], None);
        focus.closing(7);
        assert!(!focus.worth_notifying(A, 7));
        assert!(!focus.worth_notifying(B, 7), "a client that never said");

        // Its number is let go with the exit.
        focus.forget(7);
        assert!(focus.worth_notifying(A, 7));
    }
}
