//! llama.cpp's server, run for the sessions of this host: started by the first
//! request, given one model at a time, and ended when none is wanted any more.
//!
//! - [`turns`]: whose request may go to the model now.
//! - [`preset`]: the file it is told its models in.
//! - [`router`]: the process, and what it says.
//! - [`events`]: the events of an answer.
//! - [`route`]: the requests of sessions, and their answers.
//!
//! A model stays loaded while a session that asked it is open, and for the
//! minutes its options say after that. To take it out of memory the server is
//! ended whole: that is quick and certain, and the next request starts it.
//!
//! No lock is held over a wait, but [`Inner::starting`], and nothing outside is
//! told anything while one is held. No model's name or path, no key and nothing
//! a session says is logged.

mod events;
pub mod preset;
pub mod route;
pub mod router;
mod turns;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use floti_protocol::channels::local_models::{KEEP_LOADED_MINUTES, LocalModelFit};
use floti_protocol::channels::sessions::SessionDoing;
use floti_protocol::channels::workspace::HostSettings;
use tokio::runtime::Handle;
use tokio::sync::{Notify, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use self::router::{News, Router, Start, Trouble};
use self::turns::{May, Place, Turns};
use super::computer::Hardware;
use crate::agent::ask;
use crate::agent::launch_folder::write_whole;
use crate::agent_tools::GrantId;
use crate::plugins::services::Inherited;
use crate::plugins::services::launcher::ServiceLauncher;

const PRESET: &str = "models.ini";
/// How long llama.cpp may take to list the cards.
const LIST_PATIENCE: Duration = Duration::from_secs(60);

pub const NOT_HERE: &str = "That model is not on this computer any more.";
const STOPPING: &str = "The host is stopping.";

/// What there is to run, as the last look and the settings have it.
#[derive(Debug, Clone)]
pub struct Plan {
    /// llama.cpp's server, or why there is none, a sentence.
    pub program: Result<PathBuf, String>,
    pub models: Vec<Planned>,
    pub hardware: Hardware,
    pub settings: HostSettings,
}

#[derive(Debug, Clone)]
pub struct Planned {
    pub entry: preset::Entry,
    pub name: String,
    pub fit: LocalModelFit,
}

impl Plan {
    fn model(&self, id: &str) -> Option<&Planned> {
        self.models.iter().find(|model| model.entry.id == id)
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
    /// With how far it is, from 0 to 1, where that is known.
    pub loading: Option<(String, Option<f64>)>,
    /// Why each last failed to run, a sentence, by its id.
    pub problems: BTreeMap<String, String>,
}

/// What runs the server.
pub struct Means {
    /// The folder of the preset file.
    pub folder: PathBuf,
    pub runtime: Handle,
    pub launcher: Arc<dyn ServiceLauncher>,
    pub env: Inherited,
    /// Called when anything [`Server::standing`] or [`Server::doing`] say has
    /// changed.
    pub tell: Box<dyn Fn() + Send + Sync>,
}

/// The one server of this host. Dropped, it ends.
pub struct Server(Arc<Inner>);

struct Inner {
    means: Means,
    client: OnceLock<reqwest::Client>,
    state: Mutex<State>,
    /// Wakes those that wait for their turn.
    changed: Notify,
    /// Held while it is started or told of other models.
    starting: tokio::sync::Mutex<()>,
}

struct State {
    plan: Arc<Plan>,
    turns: Turns,
    router: Option<Arc<Router>>,
    /// The preset file the router was given.
    given: String,
    /// What llama.cpp calls the card chosen, by the program and the setting.
    device: Option<((PathBuf, String), Option<String>)>,
    asking: BTreeMap<u64, Asking>,
    next: u64,
    /// The model each session asked last.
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
        Self(Arc::new(Inner {
            means,
            client: OnceLock::new(),
            state: Mutex::new(State {
                plan: Arc::new(plan),
                turns: Turns::default(),
                router: None,
                given: String::new(),
                device: None,
                asking: BTreeMap::new(),
                next: 0,
                users: HashMap::new(),
                problems: BTreeMap::new(),
                keeping: None,
                closed: false,
            }),
            changed: Notify::new(),
            starting: tokio::sync::Mutex::new(()),
        }))
    }

    /// What there is to run changed. The server hears of it when it next has
    /// nothing else to do.
    pub fn follow(&self, plan: Plan) {
        lock(&self.0.state).plan = Arc::new(plan);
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
            loaded: news.loaded,
            problems: state.problems.clone(),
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

    /// Takes model `id` out of memory.
    ///
    /// # Errors
    ///
    /// While it answers, a sentence.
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
    /// While it answers, a sentence.
    pub fn let_go_of(&self, folder: &std::path::Path) -> Result<(), String> {
        let model = {
            let state = lock(&self.0.state);
            let runs = state.router.as_ref();
            if !runs.is_some_and(|router| router.program.starts_with(folder)) {
                return Ok(());
            }
            if state.turns.is_running() {
                return Err("A session is using llama.cpp now.".to_owned());
            }
            state.turns.model().map(str::to_owned)
        };
        self.0.put_away(&model.unwrap_or_default());
        Ok(())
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

impl Inner {
    /// What asks llama.cpp's server. It reaches this computer alone: through no
    /// proxy, and nowhere else it is sent.
    fn client(&self) -> Result<&reqwest::Client, String> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        // Every rustls client in the process uses ring; one installed stays.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| format!("llama.cpp cannot be asked: {err}."))?;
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
        let minutes = options.and_then(|one| one.entry.options.as_ref()?.keep_loaded_minutes);
        let minutes = Duration::from_secs(60 * u64::from(minutes.unwrap_or(KEEP_LOADED_MINUTES)));
        let inner = Arc::downgrade(self);
        state.keeping = Some(self.means.runtime.spawn(async move {
            tokio::time::sleep(minutes).await;
            if let Some(inner) = inner.upgrade() {
                let unwanted = lock(&inner.state).unwanted() == Some(model.as_str());
                if unwanted {
                    inner.put_away(&model);
                }
            }
        }));
    }

    /// Ends the server, and `model` with it, unless it answers.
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

    /// The server, started if it does not run and told of what changed if
    /// nobody else is using it. For a request whose turn it is.
    async fn router(self: &Arc<Self>) -> Result<Arc<Router>, String> {
        let _one = self.starting.lock().await;
        let (plan, runs, given, alone) = {
            let state = lock(&self.state);
            if state.closed {
                return Err(STOPPING.to_owned());
            }
            let runs = state.router.clone().filter(|router| !router.has_ended());
            let alone = state.turns.running() <= 1;
            (Arc::clone(&state.plan), runs, state.given.clone(), alone)
        };
        if let Some(router) = &runs
            && !alone
        {
            return Ok(Arc::clone(router));
        }
        let program = plan.program.clone()?;
        let device = self.device(&program, &plan).await;
        let entries: Vec<_> = plan.models.iter().map(|one| one.entry.clone()).collect();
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
                    lock(&self.state).given = text;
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
        state.given = text;
        state.router = Some(Arc::clone(&router));
        Ok(router)
    }

    /// Passes on what `router` says, until it ends.
    fn watch(self: &Arc<Self>, router: &Arc<Router>) {
        let inner = Arc::downgrade(self);
        let (mut news, mut end) = (router.news(), router.end_of_it());
        let tell = move |inner: &Weak<Self>| {
            inner.upgrade().is_some_and(|inner| {
                (inner.means.tell)();
                true
            })
        };
        self.means.runtime.spawn(async move {
            loop {
                let ended = tokio::select! {
                    _ = end.wait_for(|ended| *ended) => true,
                    Ok(()) = news.changed() => false,
                };
                if !tell(&inner) || ended {
                    return;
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
    place: Place,
    went: bool,
}

impl Asked {
    /// `who` asks `model`. The other end resolves when it is to be cut off.
    fn new(inner: &Arc<Inner>, who: GrantId, model: &str) -> (Self, oneshot::Receiver<()>) {
        let (cut, is_cut) = oneshot::channel();
        let mut state = lock(&inner.state);
        let id = state.next;
        state.next += 1;
        let place = state.turns.ask(who, model);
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

    /// Waits for its turn, and answers the server to ask then.
    async fn go(&mut self) -> Result<Arc<Router>, String> {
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
                let may = state.turns.may(self.place, Instant::now());
                if matches!(may, May::Go { .. }) {
                    state.users.insert(self.who, self.model.clone());
                    if let Some(keeping) = state.keeping.take() {
                        keeping.abort();
                    }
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
        let router = self.inner.router().await;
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
            } else {
                state.turns.give_up(self.place);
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
