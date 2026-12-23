//! The watch: it goes on with each host's connection while the app is behind,
//! and says what a notification is to tell, when, and when to take one down.
//! On Android a service keeps the process, and so this, running.
//!
//! - It follows each host's sessions on the one connection there is to it
//!   (`registry`), whoever made it, and makes one itself only while the app is
//!   behind and there is none. In front it goes on following and tells nothing,
//!   so what was so then is not told later.
//! - With the switch off it does nothing, and the app's connections are left as
//!   they are when it goes behind.
//! - But for one attempt soon after a connection was lost, nothing here keeps
//!   time. The phone sleeps, and wakes it with
//!   [`tick`](Watch::tick), a change of [`network`](Watch::network) or the
//!   bytes a host sends. For as long as each takes, [`Phone::awake`] holds the
//!   phone awake.
//! - It never starts a host, answers nothing a session asks, and stops trying
//!   one that proves another key or refuses the login until the app is opened.
//! - `rules` decides what is told and `pace` when a host is tried, both without
//!   doing anything, `sessions` reads what a host says and `words` puts it.

mod pace;
mod rules;
mod sessions;
mod words;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use floti_protocol::Payload;
use floti_protocol::channel::{EventChannel, RequestChannel};
use floti_protocol::channels::sessions::{
    SessionActivityChanged, SessionExit, SessionList, SessionsOverviewChanged,
};
use serde::Deserialize;
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::AbortHandle;

use crate::connection::{ConnectOptions, Connection, Pins, RUNTIME};
use crate::error::ConnectError;
use crate::listeners::CloseReason;
use crate::mailbox::Receiver;
use crate::registry::OPEN;
use crate::route::Route;
use crate::router::{Router, SubscriptionEnd, Update};
use crate::ssh::SshSigner;

use pace::Pace;
pub use rules::Kind;
use rules::{Change, Rules, Session};
use sessions::View;

/// How long after the first attempt to have a lost connection back failed it is
/// tried once more: a host that was updated is back by then.
const SOON: Duration = Duration::from_secs(30);

/// How long a host has to answer when it is asked whether it is still there,
/// and to give its list.
const ANSWER: Duration = Duration::from_secs(10);

/// What the watch has of the phone. Each call returns at once.
pub trait Phone: Send + Sync + 'static {
    /// Shows `note`, in place of the one its session has.
    fn post(&self, note: Note);

    fn take_down(&self, host: &str, session: u64);

    /// What the service's own entry says from here on.
    fn standing(&self, text: &str);

    /// Keeps the phone awake for what begins now, though it may be awake
    /// already, or lets it sleep.
    fn awake(&self, awake: bool);
}

/// One notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub host: String,
    pub session: u64,
    pub kind: Kind,
    /// False for one that is shown already and only says more.
    pub alert: bool,
    pub title: String,
    pub body: String,
    /// The computer it is on, where the phone has more than one.
    pub computer: Option<String>,
}

/// What to watch, and what the logins there take. The app hands it over as
/// JSON.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub ssh_public_point: Vec<u8>,
    pub device_key: Vec<u8>,
    pub capabilities: Vec<String>,
    pub hosts: Vec<Host>,
}

/// A host the app has connected to before, so its keys are known.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub ssh_host_key: String,
    pub floti_host_key: String,
    pub floti_path: Option<String>,
    #[serde(default)]
    pub route: Option<Route>,
}

/// The process's one watch, which runs until the process ends.
pub struct Watch {
    tell: UnboundedSender<Told>,
    awake: Awake,
    place: Mutex<Place>,
}

struct Place {
    front: bool,
    on: bool,
}

enum Told {
    Plan(Option<Plan>),
    Front(bool),
    Tick(Held),
    Network(bool, Held),
    Opened {
        host: String,
        session: u64,
    },
    /// The app or the watch made a connection to this host.
    Made(String),
    NotMade {
        host: String,
        error: ConnectError,
        held: Held,
    },
    /// It is time to try this host once more.
    Soon {
        host: String,
        held: Held,
    },
    /// What following connection `number` of `host` came to.
    Followed {
        host: String,
        number: u64,
        what: Followed,
        held: Held,
    },
}

enum Followed {
    Seen {
        sessions: Vec<Session>,
        gap: bool,
    },
    /// It is connected, and has not given its list.
    Unlisted,
    Ended,
}

impl Watch {
    /// Begins with nothing to watch. `marks` is the file it keeps what it told
    /// in: ids and times, no names and no words.
    pub fn start(phone: Arc<dyn Phone>, signer: Arc<dyn SshSigner>, marks: PathBuf) -> Self {
        let (tell, told) = unbounded_channel();
        let awake = Awake(Arc::new(Holds {
            phone: Arc::clone(&phone),
            held: Mutex::new(0),
        }));
        let made = tell.clone();
        OPEN.tell(move |host| {
            // An error is a process that is ending.
            let _ = made.send(Told::Made(host));
        });
        let watching = Watching {
            rules: read_marks(&marks),
            marks,
            phone,
            signer,
            tell: tell.clone(),
            awake: awake.clone(),
            plan: None,
            front: true,
            network: true,
            hosts: BTreeMap::new(),
            standing: String::new(),
        };
        RUNTIME.spawn(watching.run(told));
        let place = Mutex::new(Place {
            front: true,
            on: false,
        });
        Self { tell, awake, place }
    }

    fn tell(&self, told: Told) {
        // An error is a process that is ending.
        let _ = self.tell.send(told);
    }

    /// At once, so none the watch still makes comes beside the app's own.
    fn moved(&self, change: impl FnOnce(&mut Place)) {
        let mut place = self.place.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut place);
        OPEN.set_front(place.front || !place.on);
    }

    /// The switch is on, and this is what to watch, or it is off.
    pub fn plan(&self, plan: Option<Plan>) {
        self.moved(|place| place.on = plan.is_some());
        self.tell(Told::Plan(plan));
    }

    /// The app came to the front or went behind.
    pub fn front(&self, front: bool) {
        self.moved(|place| place.front = front);
        self.tell(Told::Front(front));
    }

    /// Some minutes went by: each connection is asked whether it still
    /// answers, and a host that is away may be tried again.
    pub fn tick(&self) {
        self.tell(Told::Tick(self.awake.hold()));
    }

    /// The phone moved to another network, or has none.
    pub fn network(&self, connected: bool) {
        if connected {
            floti_route::network_changed();
        }
        self.tell(Told::Network(connected, self.awake.hold()));
    }

    /// The person has a session on the screen.
    pub fn opened(&self, host: String, session: u64) {
        self.tell(Told::Opened { host, session });
    }
}

/// Keeps the phone awake for as long as anything holds it.
#[derive(Clone)]
struct Awake(Arc<Holds>);

struct Holds {
    phone: Arc<dyn Phone>,
    held: Mutex<usize>,
}

struct Held(Arc<Holds>);

impl Awake {
    fn hold(&self) -> Held {
        let mut held = self.0.held.lock().unwrap_or_else(PoisonError::into_inner);
        *held += 1;
        self.0.phone.awake(true);
        Held(Arc::clone(&self.0))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut held = self.0.held.lock().unwrap_or_else(PoisonError::into_inner);
        *held -= 1;
        if *held == 0 {
            self.0.phone.awake(false);
        }
    }
}

/// One host, and how far the watch is with it.
struct Reach {
    host: Host,
    pace: Pace,
    /// Only the person can put right what is wrong there.
    stopped: bool,
    making: Option<AbortHandle>,
    following: Option<Following>,
}

/// The connection of a host that is followed.
struct Following {
    number: u64,
    /// It has told of all its sessions, or is slow to.
    settled: bool,
    /// Has it asked again for a list it did not give.
    ask_again: Arc<Notify>,
    task: AbortHandle,
}

impl Reach {
    fn to(host: Host) -> Self {
        Self {
            host,
            pace: Pace::default(),
            stopped: false,
            making: None,
            following: None,
        }
    }
}

impl Drop for Reach {
    fn drop(&mut self) {
        let following = self.following.take().map(|following| following.task);
        for task in [self.making.take(), following].into_iter().flatten() {
            task.abort();
        }
    }
}

struct Watching {
    phone: Arc<dyn Phone>,
    signer: Arc<dyn SshSigner>,
    tell: UnboundedSender<Told>,
    awake: Awake,
    marks: PathBuf,
    rules: Rules,
    /// `None` with the switch off.
    plan: Option<Plan>,
    front: bool,
    network: bool,
    hosts: BTreeMap<String, Reach>,
    standing: String,
}

impl Watching {
    async fn run(mut self, mut told: UnboundedReceiver<Told>) {
        while let Some(next) = told.recv().await {
            self.take(next);
            self.say_standing();
        }
    }

    fn take(&mut self, told: Told) {
        match told {
            Told::Plan(plan) => self.planned(plan),
            Told::Front(front) => self.moved(front),
            Told::Tick(_held) => self.ticked(),
            Told::Network(connected, _held) => self.networked(connected),
            Told::Opened { host, session } => {
                if self.rules.opened(&host, session) {
                    self.phone.take_down(&host, session);
                    self.save();
                }
            }
            Told::Made(host) => {
                if let Some(reach) = self.hosts.get_mut(&host) {
                    reach.making = None;
                }
                self.reach(&host);
            }
            Told::NotMade {
                host,
                error,
                held: _held,
            } => self.not_made(&host, &error),
            Told::Soon { host, held: _held } => self.reach(&host),
            Told::Followed {
                host,
                number,
                what,
                held: _held,
            } => self.followed(&host, number, what),
        }
    }

    fn planned(&mut self, plan: Option<Plan>) {
        let mut before = std::mem::take(&mut self.hosts);
        for host in plan.iter().flat_map(|plan| &plan.hosts) {
            let reach = match before.remove(&host.id) {
                Some(mut reach) if reach.host != *host => {
                    reach.host = host.clone();
                    reach.stopped = false;
                    reach
                }
                Some(reach) => reach,
                None => Reach::to(host.clone()),
            };
            self.hosts.insert(host.id.clone(), reach);
        }
        drop(before);
        self.plan = plan;
        for gone in self.rules.hosts() {
            if !self.hosts.contains_key(&gone) {
                for session in self.rules.forget(&gone) {
                    self.phone.take_down(&gone, session);
                }
            }
        }
        self.save();
        if self.plan.is_none() && !self.front {
            self.close_own();
        }
        self.reach_all();
    }

    fn moved(&mut self, front: bool) {
        self.front = front;
        for reach in self.hosts.values_mut() {
            reach.pace.reset();
            if front {
                reach.stopped = false;
                if let Some(making) = reach.making.take() {
                    making.abort();
                }
            }
        }
        self.reach_all();
    }

    fn ticked(&mut self) {
        if self.front {
            return;
        }
        let hosts: Vec<String> = self.hosts.keys().cloned().collect();
        for host in hosts {
            if let Some(connection) = OPEN.open(&host) {
                self.ask(connection);
                let following = self
                    .hosts
                    .get(&host)
                    .and_then(|reach| reach.following.as_ref());
                if let Some(following) = following {
                    following.ask_again.notify_one();
                }
            } else if (self.hosts.get_mut(&host)).is_some_and(|reach| reach.pace.tick()) {
                self.reach(&host);
            }
        }
    }

    fn networked(&mut self, connected: bool) {
        self.network = connected;
        if !connected || self.front {
            return;
        }
        let hosts: Vec<String> = self.hosts.keys().cloned().collect();
        for host in hosts {
            if let Some(connection) = OPEN.open(&host) {
                self.ask(connection);
            }
            if let Some(reach) = self.hosts.get_mut(&host) {
                reach.pace.reset();
                // It was on its way over the network there was.
                if let Some(making) = reach.making.take() {
                    making.abort();
                }
            }
            self.reach(&host);
        }
    }

    /// Asks the host whether it is still there, and ends a connection it does
    /// not answer on. What follows it says that it ended.
    fn ask(&self, connection: Arc<Connection>) {
        let held = self.awake.hold();
        RUNTIME.spawn(async move {
            let _held = held;
            let within = u32::try_from(ANSWER.as_millis()).unwrap_or(u32::MAX);
            if !connection.probe(within).await {
                end(&connection, "the host did not answer").await;
            }
        });
    }

    fn reach_all(&mut self) {
        let hosts: Vec<String> = self.hosts.keys().cloned().collect();
        for host in hosts {
            self.reach(&host);
        }
    }

    /// Follows the connection there is to `host`, or, behind, makes one.
    fn reach(&mut self, host: &str) {
        let (Some(reach), Some(plan)) = (self.hosts.get_mut(host), &self.plan) else {
            return;
        };
        if let Some(connection) = OPEN.open(host) {
            let number = connection.number();
            if (reach.following.as_ref()).is_some_and(|following| following.number == number) {
                return;
            }
            let ask_again = Arc::new(Notify::new());
            let following = follow(
                connection,
                Arc::clone(&ask_again),
                host.to_owned(),
                self.tell.clone(),
                self.awake.clone(),
            );
            let following = Following {
                number,
                settled: false,
                ask_again,
                task: RUNTIME.spawn(following).abort_handle(),
            };
            if let Some(before) = reach.following.replace(following) {
                before.task.abort();
            }
            return;
        }
        let going = reach.making.is_some() || reach.following.is_some();
        if self.front || !self.network || reach.stopped || going {
            return;
        }
        let connection =
            Connection::for_watch(options(plan, &reach.host), Arc::clone(&self.signer));
        let (tell, held, host) = (self.tell.clone(), self.awake.hold(), host.to_owned());
        let making = RUNTIME.spawn(async move {
            // The registry says so when it is made.
            if let Err(error) = connection.connect().await {
                let _ = tell.send(Told::NotMade { host, error, held });
            }
        });
        reach.making = Some(making.abort_handle());
    }

    fn not_made(&mut self, host: &str, error: &ConnectError) {
        let Some(reach) = self.hosts.get_mut(host) else {
            return;
        };
        reach.making = None;
        if only_the_person_can_fix(error) {
            reach.stopped = true;
        } else if reach.pace.failed() {
            let (tell, awake, host) = (self.tell.clone(), self.awake.clone(), host.to_owned());
            let waiting = self.awake.hold();
            RUNTIME.spawn(async move {
                tokio::time::sleep(SOON).await;
                let held = awake.hold();
                drop(waiting);
                // An error is a process that is ending.
                let _ = tell.send(Told::Soon { host, held });
            });
        }
    }

    fn followed(&mut self, host: &str, number: u64, what: Followed) {
        let Some(reach) = self.hosts.get_mut(host) else {
            return;
        };
        let following = reach.following.as_mut();
        // Unless another connection took its place.
        let Some(following) = following.filter(|following| following.number == number) else {
            return;
        };
        match what {
            Followed::Seen { sessions, gap } => {
                following.settled = true;
                let changes = self.rules.observe(host, &sessions, gap, !self.front);
                self.show(host, changes);
                self.save();
            }
            Followed::Unlisted => following.settled = true,
            Followed::Ended => {
                reach.following = None;
                if OPEN.open(host).is_some() || (!self.front && reach.pace.lost()) {
                    self.reach(host);
                }
            }
        }
    }

    fn show(&self, host: &str, changes: Vec<Change>) {
        let several = self.hosts.len() > 1;
        for change in changes {
            match change {
                Change::TakeDown { session } => self.phone.take_down(host, session),
                Change::Post {
                    session,
                    kind,
                    alert,
                    title,
                    body,
                } => {
                    let name = self.hosts.get(host).map(|reach| reach.host.name.clone());
                    self.phone.post(Note {
                        host: host.to_owned(),
                        session,
                        kind,
                        alert,
                        title,
                        body,
                        computer: name.filter(|_| several),
                    });
                }
            }
        }
    }

    /// Ends what the watch made and the app never had: nothing is left to use
    /// it.
    fn close_own(&self) {
        for connection in OPEN.all_open() {
            if connection.is_the_apps() {
                continue;
            }
            let held = self.awake.hold();
            RUNTIME.spawn(async move {
                let _held = held;
                end(&connection, "notifications were turned off").await;
            });
        }
    }

    fn say_standing(&mut self) {
        let watched = |reach: &&Reach| reach.following.as_ref().is_some_and(|each| each.settled);
        let stopped = !self.hosts.is_empty() && self.hosts.values().all(|reach| reach.stopped);
        let text = match self.hosts.values().filter(watched).count() {
            0 if stopped => "Open Floti to reconnect".into(),
            0 => "Reconnecting".into(),
            1 => "Watching 1 computer".into(),
            computers => format!("Watching {computers} computers"),
        };
        if text != self.standing {
            self.phone.standing(&text);
            self.standing = text;
        }
    }

    /// Keeps what was told for a process after this one. One that is not kept
    /// is told again at worst.
    fn save(&self) {
        let _ = if self.plan.is_none() {
            std::fs::remove_file(&self.marks)
        } else {
            write_marks(&self.marks, &self.rules)
        };
    }
}

/// Ends `connection` as one that was lost, so the app makes another when it is
/// next in front.
async fn end(connection: &Connection, reason: &str) {
    let reason = reason.to_owned();
    connection.shared().end(CloseReason::Lost { reason });
    connection.close().await;
}

fn options(plan: &Plan, host: &Host) -> ConnectOptions {
    ConnectOptions {
        host: host.host.clone(),
        port: host.port,
        user: host.user.clone(),
        ssh_public_point: plan.ssh_public_point.clone(),
        device_key: plan.device_key.clone(),
        device_name: None,
        capabilities: plan.capabilities.clone(),
        pins: Pins {
            ssh_host_key: Some(host.ssh_host_key.clone()),
            floti_host_key: Some(host.floti_host_key.clone()),
        },
        floti_path: host.floti_path.clone(),
        route: host.route.clone(),
        host_id: Some(host.id.clone()),
    }
}

/// As `onlyTheUserCanFix` in the app's `runtime/retries.ts`: trying again
/// would come to the same.
fn only_the_person_can_fix(error: &ConnectError) -> bool {
    matches!(
        error,
        ConnectError::NoCommonAlgorithm { .. }
            | ConnectError::SshKeyRefused { .. }
            | ConnectError::SshHostKeyChanged { .. }
            | ConnectError::FlotiNotFound { .. }
            | ConnectError::HostKeyChanged { .. }
            | ConnectError::VersionMismatch { .. }
            | ConnectError::InvalidOptions { .. }
    )
}

fn read_marks(file: &Path) -> Rules {
    let kept = std::fs::read(file).ok();
    kept.and_then(|kept| serde_json::from_slice(&kept).ok())
        .unwrap_or_default()
}

fn write_marks(file: &Path, rules: &Rules) -> std::io::Result<()> {
    let marks = serde_json::to_vec(rules)?;
    if std::fs::read(file).is_ok_and(|kept| kept == marks) {
        return Ok(());
    }
    let beside = file.with_extension("new");
    std::fs::write(&beside, marks)?;
    std::fs::rename(beside, file)
}

/// One channel of a connection. Dropped, it is no longer followed.
struct Channel {
    connection: Arc<Connection>,
    handle: u64,
    /// `None` once the host said it does not serve it.
    updates: Option<Receiver<Update>>,
}

impl Channel {
    /// `None` when the connection has ended.
    fn follow(connection: &Arc<Connection>, name: &str) -> Option<Self> {
        let (handle, updates) = connection.follow(name)?;
        Some(Self {
            connection: Arc::clone(connection),
            handle,
            updates: Some(updates),
        })
    }

    async fn next(&mut self) -> Update {
        let Some(updates) = &mut self.updates else {
            return std::future::pending().await;
        };
        let update = updates.next().await;
        let update = update.unwrap_or(Update::Ended(SubscriptionEnd::ConnectionClosed));
        if matches!(update, Update::Ended(_)) {
            self.updates = None;
        }
        update
    }

    fn start_over(&self) {
        let start = |router: &mut Router| router.start(self.handle);
        self.connection.shared().with(start);
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        let unsubscribe = |router: &mut Router| router.unsubscribe(self.handle);
        self.connection.shared().with(unsubscribe);
    }
}

/// Tells of `host`'s sessions on `connection`, each time they change, until it
/// ends. A list the host did not give is asked for with the next change, and
/// `ask_again`.
async fn follow(
    connection: Arc<Connection>,
    ask_again: Arc<Notify>,
    host: String,
    tell: UnboundedSender<Told>,
    awake: Awake,
) {
    let number = connection.number();
    let say = |what, held| {
        let host = host.clone();
        // An error is a process that is ending.
        let _ = tell.send(Told::Followed {
            host,
            number,
            what,
            held,
        });
    };
    let channels = (
        Channel::follow(&connection, SessionActivityChanged::NAME),
        Channel::follow(&connection, SessionsOverviewChanged::NAME),
        Channel::follow(&connection, SessionExit::NAME),
    );
    let (Some(mut activity), Some(mut overview), Some(mut exits)) = channels else {
        return say(Followed::Ended, awake.hold());
    };
    let mut view = View::default();
    let mut gap = true;
    // From here until a first look at every session.
    let mut opening = Some(awake.hold());
    if let Some(list) = list(&connection).await {
        view.listed(&list);
    } else if connection.is_open() {
        say(Followed::Unlisted, awake.hold());
        drop(opening.take());
    }
    loop {
        let (update, about) = tokio::select! {
            () = ask_again.notified(), if !view.has_list() => {
                let held = awake.hold();
                if let Some(list) = list(&connection).await {
                    view.listed(&list);
                }
                tell_of(&view, &mut gap, held, &say);
                continue;
            }
            update = activity.next() => (update, About::Activity),
            update = overview.next() => (update, About::Overview),
            update = exits.next() => (update, About::Exits),
        };
        let held = awake.hold();
        let ask = match (update, about) {
            (Update::Ended(SubscriptionEnd::ConnectionClosed), _) => {
                return say(Followed::Ended, held);
            }
            (Update::Snapshot(now) | Update::Event(now), About::Activity) => view.active(&now),
            (Update::Snapshot(now) | Update::Event(now), About::Overview) => {
                view.overview(&now);
                false
            }
            (Update::Behind, About::Activity) => {
                activity.start_over();
                false
            }
            (Update::Behind, About::Overview) => {
                overview.start_over();
                false
            }
            (Update::Ended(_), About::Activity) => {
                view.no_activity();
                false
            }
            (Update::Ended(_), About::Overview) => {
                view.no_overview();
                false
            }
            (Update::Missed, About::Activity | About::Overview)
            | (Update::Ended(_), About::Exits) => false,
            (_, About::Exits) => true,
        };
        if (ask || !view.has_list())
            && let Some(list) = list(&connection).await
        {
            view.listed(&list);
        }
        if tell_of(&view, &mut gap, held, &say) {
            drop(opening.take());
        }
    }
}

/// Says what `view` has of every session. False while it has not all of it.
fn tell_of(view: &View, gap: &mut bool, held: Held, say: &impl Fn(Followed, Held)) -> bool {
    let Some(sessions) = view.sessions() else {
        return false;
    };
    let gap = std::mem::take(gap);
    say(Followed::Seen { sessions, gap }, held);
    true
}

#[derive(Clone, Copy)]
enum About {
    Activity,
    Overview,
    Exits,
}

async fn list(connection: &Connection) -> Option<Payload> {
    let ask = |router: &mut Router| router.request(SessionList::NAME.to_owned(), Payload::Null);
    let answered = connection.shared().with(ask)?;
    let answer = tokio::time::timeout(ANSWER, answered).await;
    answer.ok()?.ok()?.ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_host_is_reached_by_the_address_from_anywhere_it_was_handed_over_with() {
        let host = |more: serde_json::Value| {
            let mut host = json!({
                "id": "studio", "name": "studio", "host": "studio.example", "port": 22,
                "user": "dev", "sshHostKey": "ssh", "flotiHostKey": "floti", "flotiPath": null,
            });
            host.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            host
        };
        let route = json!({ "key": "aa", "secret": "bb", "relays": ["https://relay.example"] });
        let hosts = [
            host(json!({ "route": route })),
            host(json!({ "route": null })),
            // As an earlier version of the app left it.
            host(json!({})),
        ];
        let plan: Plan = serde_json::from_value(json!({
            "sshPublicPoint": [4], "deviceKey": [7], "capabilities": [], "hosts": hosts,
        }))
        .unwrap();
        let routes = plan.hosts.iter().map(|host| options(&plan, host).route);
        let routes: Vec<_> = routes.collect();
        assert_eq!(routes, [serde_json::from_value(route).unwrap(), None, None]);
    }
}
