//! llama.cpp's server, run for the sessions of this host: started by the first
//! request, given one model at a time, and ended when none is wanted any more.
//!
//! - [`turns`]: whose request may go to the model now.
//! - [`preset`]: the file it is told its models in.
//! - [`router`]: the process, and what it says.
//! - [`events`]: the events of an answer.
//! - [`route`]: the requests of sessions, and their answers.
//! - [`media`]: the pictures and sound in them.
//!
//! A model stays loaded while a session it answered is open, and for the
//! minutes its options say after that. To take it out of memory the server is
//! ended whole: that is quick and certain, and the next request starts it.
//!
//! A request for a model on a server of the user's goes to that server at once
//! ([`super::servers`]): it takes no turn, starts nothing here and is held to
//! no patience.
//!
//! No lock is held over a wait, but [`Inner::starting`], and nothing outside is
//! told anything while one is held. No model's name or path, no key and nothing
//! a session says is logged.

mod codex;
mod events;
mod media;
pub mod preset;
pub mod route;
pub mod router;
mod turns;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use floti_protocol::channels::local_models::{KEEP_LOADED_MINUTES, LocalModelFit};
use floti_protocol::channels::sessions::SessionDoing;
use floti_protocol::channels::workspace::HostSettings;
use tokio::runtime::Handle;
use tokio::sync::{Notify, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use self::router::{News, Ports, Router, Start, Trouble};
use self::turns::{May, PAUSE, Place, Turns};
use super::computer::Hardware;
use super::options::Held;
use super::servers::{self, ModelServer, Served};
use crate::agent::ask;
use crate::agent::launch_folder::write_whole;
use crate::agent::local::LocalModelGiven;
use crate::agent_tools::{GrantId, Holds};
use crate::plugins::services::Inherited;
use crate::plugins::services::launcher::ServiceLauncher;

pub const PRESET: &str = "models.ini";
/// How long a server has to take a connection.
const CONNECTS: Duration = Duration::from_secs(10);
/// How long llama.cpp may take to list the cards.
const LIST_PATIENCE: Duration = Duration::from_secs(60);

pub const NOT_HERE: &str = "That model is not on this computer any more.";
const STOPPING: &str = "The host is stopping.";
const ENDED: &str = "The session has ended.";

/// What there is to run, as the last look and the settings have it.
#[derive(Debug, Clone)]
pub struct Plan {
    /// llama.cpp's server, or why there is none, a sentence.
    pub program: Result<PathBuf, String>,
    pub models: Vec<Planned>,
    /// The servers of the user's, with their models.
    pub servers: Vec<ModelServer>,
    pub hardware: Hardware,
    pub settings: HostSettings,
}

#[derive(Debug, Clone)]
pub struct Planned {
    pub entry: preset::Entry,
    pub name: String,
    pub fit: LocalModelFit,
    /// Why llama.cpp is not told of it, a sentence.
    pub problem: Option<&'static str>,
    /// As a session is told of it.
    pub given: LocalModelGiven,
    /// A server of the user's has it too, and lists it. It runs all the same
    /// for whoever names it.
    pub listed_by_server: bool,
}

impl Plan {
    fn model(&self, id: &str) -> Option<&Planned> {
        self.models.iter().find(|model| model.entry.id == id)
    }

    /// Model `id` of a server of the user's.
    fn served(&self, id: &str) -> Option<(&ModelServer, &Served)> {
        self.servers.iter().find_map(|server| {
            let model = server.models.iter().find(|model| model.id == id)?;
            Some((server, model))
        })
    }

    fn name(&self, id: &str) -> String {
        self.model(id)
            .map_or_else(|| "The model".to_owned(), |model| model.name.clone())
    }
}

/// How the models stand.
#[derive(Debug, Clone, Default)]
pub struct Standing {
    pub loaded: Option<String>,
    /// The model llama.cpp has in memory, or is bringing there.
    pub holds: Option<String>,
    /// With how far it is, from 0 to 1, where that is known.
    pub loading: Option<(String, Option<f64>)>,
    /// Why each last failed to run, a sentence, by its id.
    pub problems: BTreeMap<String, String>,
}

/// How long what stands still is waited for.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// Between two requests of one session.
    pub turn: Duration,
    /// With a model that neither loads further nor reads.
    pub load: Duration,
    /// With an answer of which nothing comes.
    pub answer: Duration,
    /// With the user's preset file. A drive that is asleep or away takes longer.
    pub file: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            turn: PAUSE,
            load: Duration::from_secs(15 * 60),
            answer: Duration::from_secs(10 * 60),
            file: Duration::from_secs(10),
        }
    }
}

/// Told of a model that was loaded, and of what its context holds.
pub type Loaded = Box<dyn Fn(&str, Held) + Send + Sync>;
/// Has the plan be as the user's preset file is now.
pub type Fresh = Box<dyn Fn() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// What runs the server.
pub struct Means {
    /// The folder of the preset file.
    pub folder: PathBuf,
    pub runtime: Handle,
    pub launcher: Arc<dyn ServiceLauncher>,
    pub env: Inherited,
    pub ports: Ports,
    pub patience: Patience,
    /// Called when anything [`Server::standing`] or [`Server::doing`] say has
    /// changed.
    pub tell: Box<dyn Fn() + Send + Sync>,
    pub loaded: Loaded,
    /// Asked before a model is loaded.
    pub fresh: Fresh,
}

/// The one server of this host. Dropped, it ends.
pub struct Server(Arc<Inner>);

struct Inner {
    means: Means,
    client: OnceLock<reqwest::Client>,
    state: Mutex<State>,
    /// Wakes those that wait for their turn.
    changed: Notify,
    /// Says that there is another plan, or none to come.
    planned: watch::Sender<()>,
    /// Held while it is started or told of other models.
    starting: tokio::sync::Mutex<()>,
}

struct State {
    plan: Arc<Plan>,
    turns: Turns,
    router: Option<Arc<Router>>,
    /// The preset file the router was given.
    given: String,
    /// The models it was given, each with its section, by their ids.
    sections: BTreeMap<String, (preset::Entry, String)>,
    /// What llama.cpp calls the card chosen, by the program and the setting.
    device: Option<((PathBuf, String), Option<String>)>,
    asking: BTreeMap<u64, Asking>,
    next: u64,
    /// The model that answered each session last.
    users: HashMap<GrantId, String>,
    problems: BTreeMap<String, String>,
    /// Puts the model away once it was not wanted for long enough.
    keeping: Option<JoinHandle<()>>,
    closed: bool,
}

/// A request of a session, from when it came to when it is answered.
struct Asking {
    who: GrantId,
    model: String,
    does: Does,
    /// Dropped to cut it off.
    _cut: oneshot::Sender<()>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Does {
    /// Nothing worth telling yet, or nothing any more: it answers.
    Nothing,
    Waits,
    /// It was sent on: until it answers, its model loads or it is read.
    Sent,
    /// Read so far, in hundredths.
    Reads(u8),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Server {
    /// Nothing is started yet.
    pub fn new(means: Means, plan: Plan) -> Self {
        let turns = Turns::new(means.patience.turn);
        Self(Arc::new(Inner {
            means,
            client: OnceLock::new(),
            state: Mutex::new(State {
                plan: Arc::new(plan),
                turns,
                router: None,
                given: String::new(),
                sections: BTreeMap::new(),
                device: None,
                asking: BTreeMap::new(),
                next: 0,
                users: HashMap::new(),
                problems: BTreeMap::new(),
                keeping: None,
                closed: false,
            }),
            changed: Notify::new(),
            planned: watch::Sender::new(()),
            starting: tokio::sync::Mutex::new(()),
        }))
    }

    /// What there is to run changed. The server hears of it when it next has
    /// nothing else to do.
    pub fn follow(&self, plan: Plan) {
        lock(&self.0.state).plan = Arc::new(plan);
        self.0.planned.send_replace(());
        self.0.settle();
    }

    pub fn standing(&self) -> Standing {
        let state = lock(&self.0.state);
        let news = state.news();
        let runs = state.turns.is_running().then(|| state.turns.model());
        let loading = runs
            .flatten()
            .filter(|id| news.loaded.as_deref() != Some(id));
        Standing {
            loading: loading.map(|id| {
                let far = news.loading.as_ref().filter(|loading| loading.model == id);
                (id.to_owned(), far.and_then(|loading| loading.progress))
            }),
            holds: news.holds(),
            loaded: news.loaded,
            problems: state.problems_told(),
        }
    }

    /// What the session with grant `who` waits for, and how far it is, in
    /// hundredths.
    pub fn doing(&self, who: GrantId) -> Option<(SessionDoing, Option<u8>)> {
        let state = lock(&self.0.state);
        // The one it asked last.
        let mut asking = state.asking.values().rev().filter(|one| one.who == who);
        let asking = asking.find(|one| one.does != Does::Nothing)?;
        let model = || state.plan.name(&asking.model);
        match asking.does {
            Does::Nothing => None,
            Does::Waits => Some((SessionDoing::WaitingForModel { model: model() }, None)),
            Does::Reads(far) => Some((SessionDoing::ReadingMessage, Some(far))),
            Does::Sent => {
                let news = state.news();
                if news.loaded.as_deref() == Some(asking.model.as_str()) {
                    return Some((SessionDoing::ReadingMessage, None));
                }
                let far = news.loading.filter(|loading| loading.model == asking.model);
                let far = far.and_then(|loading| loading.progress);
                Some((
                    SessionDoing::LoadingModel { model: model() },
                    far.map(hundredths),
                ))
            }
        }
    }

    /// Takes model `id` out of memory. A session whose turn goes on has it
    /// loaded again by its next request.
    ///
    /// # Errors
    ///
    /// While it answers a request, a sentence.
    pub fn unload(&self, id: &str) -> Result<(), String> {
        {
            let state = lock(&self.0.state);
            if state.turns.model() != Some(id) {
                return Ok(());
            }
            if state.turns.is_running() {
                return Err("A session is using this model now.".to_owned());
            }
        }
        self.0.put_away(id);
        Ok(())
    }

    /// Ends the server if it runs from a file in `folder`, which is about to
    /// be deleted.
    ///
    /// # Errors
    ///
    /// While the turn of a session goes on, a sentence.
    pub fn let_go_of(&self, folder: &std::path::Path) -> Result<(), String> {
        let model = {
            let state = lock(&self.0.state);
            let runs = state.router.as_ref();
            if !runs.is_some_and(|router| router.program.starts_with(folder)) {
                return Ok(());
            }
            if state.turns.is_held(Instant::now()) {
                return Err("A session is using llama.cpp now.".to_owned());
            }
            state.turns.model().map(str::to_owned)
        };
        self.0.put_away(&model.unwrap_or_default());
        Ok(())
    }

    /// The port llama.cpp listens at, while it runs.
    pub fn port(&self) -> Option<u16> {
        let state = lock(&self.0.state);
        let router = state.router.as_ref();
        Some(router.filter(|router| !router.has_ended())?.port())
    }

    /// What asks any model server.
    ///
    /// # Errors
    ///
    /// A sentence, when this computer cannot make one.
    pub fn client(&self) -> Result<&reqwest::Client, String> {
        self.0.client()
    }

    /// Why model `id` last failed is of no use any more: it is run another way
    /// now.
    pub fn forget_problem(&self, id: &str) {
        lock(&self.0.state).problems.remove(id);
    }

    /// The session with grant `who` has ended: what it asked is cut off.
    pub fn left(&self, who: GrantId) {
        let cut: Vec<Asking> = {
            let mut state = lock(&self.0.state);
            state.turns.left(who);
            state.users.remove(&who);
            let of_it = state.asking.extract_if(.., |_, one| one.who == who);
            of_it.map(|(_, one)| one).collect()
        };
        drop(cut);
        self.0.changed.notify_waiters();
        self.0.settle();
    }

    /// Ends the server for good, and whatever it was answering.
    pub fn close(&self) {
        self.0.close();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.0.close();
    }
}

impl State {
    /// What the server says of its models, nothing where it does not run.
    fn news(&self) -> News {
        let router = self.router.as_ref().filter(|router| !router.has_ended());
        router.map_or_else(News::default, |router| router.news().borrow().clone())
    }
}

/// What asks llama.cpp's server, and those of the user's. It reaches the
/// address it is given alone: through no proxy, and nowhere else it is sent.
pub(super) fn client() -> Result<reqwest::Client, String> {
    // Every rustls client in the process uses ring; one installed stays.
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECTS)
        .build()
        .map_err(|err| format!("A model server cannot be asked: {err}."))
}

impl Inner {
    fn client(&self) -> Result<&reqwest::Client, String> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        let client = client()?;
        Ok(self.client.get_or_init(|| client))
    }

    fn close(&self) {
        let (router, asking, keeping) = {
            let mut state = lock(&self.state);
            state.closed = true;
            (
                state.router.take(),
                std::mem::take(&mut state.asking),
                state.keeping.take(),
            )
        };
        drop(asking);
        self.planned.send_replace(());
        if let Some(keeping) = keeping {
            keeping.abort();
        }
        if let Some(router) = router {
            router.end();
        }
        self.changed.notify_waiters();
    }

    /// Has the model put away in its time, where nobody wants it any more.
    fn settle(self: &Arc<Self>) {
        let mut state = lock(&self.state);
        if let Some(keeping) = state.keeping.take() {
            keeping.abort();
        }
        let Some(model) = state.unwanted().map(str::to_owned) else {
            return;
        };
        let options = state.plan.model(&model);
        let minutes = options.and_then(|one| {
            let set = one.entry.options.as_ref();
            set.and_then(|options| options.keep_loaded_minutes)
                .or(one.entry.file.keep_loaded_minutes)
        });
        let minutes = Duration::from_secs(60 * u64::from(minutes.unwrap_or(KEEP_LOADED_MINUTES)));
        let now = Instant::now();
        let until = (now + minutes).max(state.turns.over().unwrap_or(now));
        let inner = Arc::downgrade(self);
        state.keeping = Some(self.means.runtime.spawn(async move {
            tokio::time::sleep_until(until).await;
            if let Some(inner) = inner.upgrade() {
                let unwanted = lock(&inner.state).unwanted() == Some(model.as_str());
                if unwanted {
                    inner.put_away(&model);
                }
            }
        }));
    }

    /// Ends the server, and `model` with it, unless a request is being
    /// answered.
    fn put_away(&self, model: &str) {
        let router = {
            let mut state = lock(&self.state);
            if state.turns.is_running() || state.turns.model().unwrap_or_default() != model {
                return;
            }
            state.turns.unloaded();
            state.router.take()
        };
        if let Some(router) = router {
            router.end();
        }
        self.changed.notify_waiters();
        (self.means.tell)();
    }

    /// The server, started if it does not run and told of what changed if no
    /// other session's turn goes on. For a request of `who`, whose turn it is.
    async fn router(self: &Arc<Self>, who: GrantId) -> Result<Arc<Router>, String> {
        let _one = self.starting.lock().await;
        let (plan, runs, given, alone) = {
            let state = lock(&self.state);
            if state.closed {
                return Err(STOPPING.to_owned());
            }
            let runs = state.router.clone().filter(|router| !router.has_ended());
            let held = state.turns.is_held_beside(who, Instant::now());
            let alone = state.turns.running() <= 1 && !held;
            (Arc::clone(&state.plan), runs, state.given.clone(), alone)
        };
        if let Some(router) = &runs
            && !alone
        {
            return Ok(Arc::clone(router));
        }
        let program = plan.program.clone()?;
        let device = self.device(&program, &plan).await;
        let models = plan.models.iter().filter(|one| one.problem.is_none());
        let mut entries: Vec<_> = models.map(|one| one.entry.clone()).collect();
        if let Some(router) = runs.as_ref().filter(|router| router.program == program) {
            let loaded = router.news().borrow().holds();
            let entry = entries
                .iter_mut()
                .find(|one| Some(&one.id) == loaded.as_ref());
            if let Some(entry) = entry {
                lock(&self.state).stays(entry, &plan);
            }
        }
        let sections: BTreeMap<_, _> = entries
            .iter()
            .map(|entry| {
                let section = preset::section_of(entry, &plan.hardware, &plan.settings);
                (entry.id.clone(), (entry.clone(), section))
            })
            .collect();
        let text = preset::write(&entries, &plan.hardware, &plan.settings, device.as_deref());
        let file = self.means.folder.join(PRESET);
        let write = || {
            std::fs::create_dir_all(&self.means.folder)
                .and_then(|()| write_whole(&file, text.as_bytes()))
                .map_err(|err| format!("llama.cpp could not be told of the models: {err}."))
        };
        if let Some(router) = runs {
            let same = router.program == program;
            if same && given == text {
                return Ok(router);
            }
            if same {
                write()?;
                if router.read_preset().await {
                    let mut state = lock(&self.state);
                    (state.given, state.sections) = (text, sections);
                    return Ok(router);
                }
            }
            router.end();
        }
        write()?;
        let router = Router::start(
            Start {
                program: &program,
                preset: &file,
                launcher: self.means.launcher.as_ref(),
                env: (self.means.env)(),
                ports: &self.means.ports,
            },
            self.client()?,
        )
        .await?;
        let router = Arc::new(router);
        self.watch(&router);
        let mut state = lock(&self.state);
        if state.closed {
            return Err(STOPPING.to_owned());
        }
        (state.given, state.sections) = (text, sections);
        state.router = Some(Arc::clone(&router));
        Ok(router)
    }

    /// Passes on what `router` says, until it ends.
    fn watch(self: &Arc<Self>, router: &Arc<Router>) {
        let inner = Arc::downgrade(self);
        let (mut news, mut end) = (router.news(), router.end_of_it());
        let router = Arc::downgrade(router);
        let tell = move |inner: &Weak<Self>| {
            inner.upgrade().is_some_and(|inner| {
                (inner.means.tell)();
                true
            })
        };
        self.means.runtime.spawn(async move {
            let mut known = None;
            loop {
                let ended = tokio::select! {
                    _ = end.wait_for(|ended| *ended) => true,
                    Ok(()) = news.changed() => false,
                };
                if !tell(&inner) || ended {
                    return;
                }
                let loaded = news.borrow().loaded.clone();
                if loaded == known {
                    continue;
                }
                known.clone_from(&loaded);
                let (Some(model), Some(router)) = (loaded, router.upgrade()) else {
                    continue;
                };
                if let Some(context) = router.context_of(&model).await
                    && let Some(inner) = inner.upgrade()
                {
                    let options = {
                        let state = lock(&inner.state);
                        let section = state.sections.get(&model);
                        section.map(|(_, section)| preset::mark(section))
                    };
                    let held = Held {
                        tokens: context,
                        options: options.unwrap_or_default(),
                    };
                    (inner.means.loaded)(&model, held);
                }
            }
        });
    }

    /// What llama.cpp calls the card the user chose, asked once for each.
    async fn device(&self, program: &std::path::Path, plan: &Plan) -> Option<String> {
        use floti_protocol::channels::workspace::{
            LOCAL_MODEL_CARD_AUTOMATIC, LOCAL_MODEL_CARD_NONE,
        };
        let card = plan.settings.local_model_card.clone();
        if card == LOCAL_MODEL_CARD_AUTOMATIC || card == LOCAL_MODEL_CARD_NONE {
            return None;
        }
        let of = (program.to_owned(), card);
        if let Some((known, device)) = &lock(&self.state).device
            && *known == of
        {
            return device.clone();
        }
        let asked = program.into();
        let listed = tokio::task::spawn_blocking(move || {
            let args = ["--list-devices".into()];
            ask::ask(&asked, &args, &[], LIST_PATIENCE).answer()
        });
        let listed = listed.await.ok()??;
        let printed = [listed.stdout, listed.stderr].join("\n");
        let device = preset::device(&printed, &plan.hardware, &plan.settings);
        lock(&self.state).device = Some((of, device.clone()));
        device
    }

    /// Why `model` was not loaded, a sentence, kept for the page too.
    async fn not_loaded(&self, model: &str, router: &Router) -> String {
        let trouble = router.trouble().await;
        let name = lock(&self.state).plan.name(model);
        let why = match trouble {
            Some(Trouble::NoRoom) => {
                format!("{name} did not fit in memory. Give it a smaller context.")
            }
            Some(Trouble::Unknown) => format!("This llama.cpp is too old for {name}."),
            Some(Trouble::Option) => {
                format!("llama.cpp does not take one of the further options of {name}.")
            }
            None => format!("{name} could not be loaded."),
        };
        self.has_problem(model, Some(why.clone()));
        why
    }

    /// Why an answer broke off, a sentence, kept for the page too.
    async fn broke_off(&self, model: &str, router: &Router) -> String {
        let name = lock(&self.state).plan.name(model);
        let why = match router.trouble().await {
            Some(Trouble::NoRoom) => {
                format!("{name} ran out of memory. Give it a smaller context.")
            }
            _ => format!("llama.cpp stopped while {name} was answering. Try again."),
        };
        self.has_problem(model, Some(why.clone()));
        why
    }

    /// Ends `router`, which `model` got nowhere in. Answers why, a sentence,
    /// kept for the page too.
    fn stands_still(&self, model: &str, router: &Arc<Router>, does: &str) -> String {
        let name = {
            let mut state = lock(&self.state);
            if state
                .router
                .as_ref()
                .is_some_and(|runs| Arc::ptr_eq(runs, router))
            {
                state.router = None;
            }
            state.plan.name(model)
        };
        router.end();
        let why = format!("{name} stopped {does}, so Floti ended llama.cpp. Try again.");
        self.has_problem(model, Some(why.clone()));
        why
    }

    fn has_problem(&self, model: &str, problem: Option<String>) {
        let changed = {
            let mut state = lock(&self.state);
            let before = match &problem {
                Some(why) => state.problems.insert(model.to_owned(), why.clone()),
                None => state.problems.remove(model),
            };
            before != problem
        };
        if changed {
            (self.means.tell)();
        }
    }
}

impl State {
    /// Why each model cannot be used, or last failed.
    fn problems_told(&self) -> BTreeMap<String, String> {
        let mut problems = self.problems.clone();
        problems.extend(self.plan.models.iter().filter_map(|model| {
            let problem = model.problem?;
            Some((model.entry.id.clone(), problem.to_owned()))
        }));
        problems
    }

    /// Leaves `entry`, which is loaded, with what it was loaded with where only
    /// the user's preset file is another now: that counts from its next load.
    fn stays(&self, entry: &mut preset::Entry, plan: &Plan) {
        let Some((had, section)) = self.sections.get(&entry.id) else {
            return;
        };
        let as_it_was = preset::Entry {
            file: had.file.clone(),
            projector: had.projector.clone(),
            ..entry.clone()
        };
        if preset::section_of(&as_it_was, &plan.hardware, &plan.settings) == *section {
            *entry = as_it_was;
        }
    }

    /// The loaded model, where no open session wants it.
    fn unwanted(&self) -> Option<&str> {
        let model = self.turns.model()?;
        let wanted = self.turns.is_running() || self.users.values().any(|used| used == model);
        (self.router.is_some() && !wanted).then_some(model)
    }
}

/// A request of a session. Its turn is over when this is dropped.
struct Asked {
    inner: Arc<Inner>,
    id: u64,
    who: GrantId,
    model: String,
    /// Its place among those that wait for llama.cpp, or `None` for a model of
    /// a server of the user's, which is not waited for.
    place: Option<Place>,
    went: bool,
    /// Whether its session has not ended.
    holds: Holds,
}

impl Asked {
    /// `who` asks `model`. The other end resolves when it is to be cut off.
    fn new(
        inner: &Arc<Inner>,
        who: GrantId,
        holds: Holds,
        model: &str,
    ) -> (Self, oneshot::Receiver<()>) {
        let (cut, is_cut) = oneshot::channel();
        let mut state = lock(&inner.state);
        let id = state.next;
        state.next += 1;
        let place = (!servers::is_served(model)).then(|| state.turns.ask(who, model));
        state.asking.insert(
            id,
            Asking {
                who,
                model: model.to_owned(),
                does: Does::Nothing,
                _cut: cut,
            },
        );
        drop(state);
        let asked = Self {
            inner: Arc::clone(inner),
            id,
            who,
            model: model.to_owned(),
            place,
            went: false,
            holds,
        };
        (asked, is_cut)
    }

    fn does(&self, does: Does) {
        let changed = {
            let mut state = lock(&self.inner.state);
            let asking = state.asking.get_mut(&self.id);
            asking.is_some_and(|one| std::mem::replace(&mut one.does, does) != does)
        };
        if changed {
            (self.inner.means.tell)();
        }
    }

    /// Whether its session still may ask. One that ended before the request was
    /// known here could not cut it off.
    fn holds(&self) -> Result<(), String> {
        if (self.holds)() {
            Ok(())
        } else {
            Err(ENDED.to_owned())
        }
    }

    /// The model answers it, and is its session's from now on.
    fn is_taken(&self) {
        let mut state = lock(&self.inner.state);
        if state.asking.contains_key(&self.id) {
            state.users.insert(self.who, self.model.clone());
        }
    }

    /// Waits for its turn, and answers the server to ask then.
    async fn go(&mut self) -> Result<Arc<Router>, String> {
        let Some(place) = self.place else {
            return Err(NOT_HERE.to_owned());
        };
        loop {
            // Before the look, so nothing that changes after it is missed.
            let changed = self.inner.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let may = {
                let mut state = lock(&self.inner.state);
                if state.closed {
                    return Err(STOPPING.to_owned());
                }
                let may = state.turns.may(place, Instant::now());
                if matches!(may, May::Go { .. })
                    && let Some(keeping) = state.keeping.take()
                {
                    keeping.abort();
                }
                may
            };
            match may {
                May::Go { .. } => break,
                May::Wait { until } => {
                    self.does(Does::Waits);
                    let over = async {
                        match until {
                            Some(until) => tokio::time::sleep_until(until).await,
                            None => std::future::pending().await,
                        }
                    };
                    tokio::select! {
                        () = changed => {}
                        () = over => {}
                    }
                }
            }
        }
        self.went = true;
        self.does(Does::Sent);
        // Those behind it that want the same model go with it.
        self.inner.changed.notify_waiters();
        let holds = lock(&self.inner.state).news().holds();
        if holds.as_deref() != Some(self.model.as_str()) {
            (self.inner.means.fresh)().await;
            // The file may not name it any more.
            route::takes(&lock(&self.inner.state).plan, &self.model)?;
        }
        let router = self.inner.router(self.who).await;
        if let Err(why) = &router {
            self.inner.has_problem(&self.model, Some(why.clone()));
        }
        router
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        {
            let mut state = lock(&self.inner.state);
            state.asking.remove(&self.id);
            if self.went {
                state.turns.done(self.who, Instant::now());
            } else if let Some(place) = self.place {
                state.turns.give_up(place);
            }
        }
        self.inner.changed.notify_waiters();
        self.inner.settle();
        (self.inner.means.tell)();
    }
}

/// A part of 1 in hundredths.
pub fn hundredths(part: f64) -> u8 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let hundredths = (part.clamp(0.0, 1.0) * 100.0).round() as u8;
    hundredths
}
