//! The models of this computer as clients see them: what the last look found,
//! what of it the computer can run, and what the user set.
//!
//! It also has llama.cpp downloaded and deleted, and answers what sessions ask
//! of a model ([`LocalModels`] is a [`DirectRoute`]).
//!
//! [`Inner::now`] is held for a moment only, never over work on the disk. The
//! server's own lock may be taken while it is held, never the other way round.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use floti_protocol::channels::local_models::{
    LocalModel, LocalModelFit, LocalModelFolder, LocalModelOptions, LocalModelPreset,
    LocalModelProgram, LocalModelProgramStanding, LocalModelServerStanding, LocalModelStanding,
    LocalModelsState,
};
use floti_protocol::channels::sessions::SessionDoing;
use floti_protocol::channels::workspace::HostSettings;
use tokio::runtime::Handle;

use super::computer::{self, Hardware};
use super::options::{self, Contexts, Held};
use super::preset_file::{self, Stamp};
use super::program::{self, Downloaded, Own, ProgramFrom};
use super::server::route::{Ask, LookOnce};
use super::server::router::{Ports, free_port};
use super::server::{self, NOT_HERE, Patience, Plan, Planned, Server, preset};
use super::servers::{self, ModelServer, Said, Sought, Target, Usual};
use super::{Finder, Found, Model, Source, folders, models, places};
use crate::agent::local::{self, LocalModelGiven};
use crate::agent_tools::{AnswerFuture, DirectRequest, DirectRoute, GrantId};
use crate::downloads::{self, Ended, Networks, PAUSES, Piece, STEPS};
use crate::platform::downloads::Native as Disk;
use crate::platform::drives::{self, Drives, Medium};
use crate::platform::folders::UserEnv;
use crate::plugins::services::Inherited;
use crate::plugins::services::launcher::{ProcessLauncher, ServiceLauncher};
use crate::update::network::Stop;

/// What Floti keeps for local models, in the data folder.
pub const LOCAL_MODELS_FOLDER: &str = "local-models";
/// Where llama.cpp goes in it, unless the user chose another folder.
const PROGRAM_FOLDER: &str = "llama.cpp";
const OPTIONS_FILE: &str = "options.json";
/// What each model's context held when it was last loaded.
const CONTEXTS_FILE: &str = "contexts.json";

/// The longest the user's servers are waited for: a look at them has a shorter
/// time of its own, so this is for a host that is stopping.
const SERVERS_ANSWER: Duration = Duration::from_secs(20);

/// What llama.cpp's router takes its preset file by, where none is chosen here.
const PRESET_VARIABLE: &str = "LLAMA_ARG_MODELS_PRESET";

const NO_PROGRAM: &str = "llama.cpp cannot be downloaded for this computer.";
const NOT_DOWNLOADED: &str = "llama.cpp is not on this computer. Download it in Settings.";

/// What a grant that reaches the models calls them, and where they are asked.
const ROUTE: &str = "local-models";
const PREFIX: &str = "/local-models";
/// A conversation with pictures in it is many MB, and is sent whole each time.
const BODY_MAX: usize = 64 * 1024 * 1024;

pub type Tell = Box<dyn Fn(&LocalModelsState) + Send + Sync>;

/// Where models are looked for, and what computer they run on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LocalModelsFrom {
    /// In the user's own folders alone, on a computer nothing is known of:
    /// what a test's host is.
    #[default]
    Nowhere,
    /// This computer, the folders of the programs on it, and the model servers
    /// at these ports of it.
    Computer(Vec<Usual>),
    Given(Box<Given>),
}

/// A computer a test describes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given {
    pub env: UserEnv,
    pub hardware: Hardware,
    pub program: ProgramFrom,
    /// The ports asked for model servers.
    pub servers: Vec<Usual>,
}

/// What the work is done with.
pub struct Works {
    pub runtime: Handle,
    pub launcher: Arc<dyn ServiceLauncher>,
    pub env: Inherited,
    pub networks: Networks,
    pub pauses: &'static [Duration],
    /// Finds llama.cpp's server a port.
    pub ports: Ports,
    pub patience: Patience,
    /// Called when what a session waits for ([`LocalModels::doing`]) may have
    /// changed.
    pub stirred: Box<dyn Fn() + Send + Sync>,
}

impl Works {
    /// The host's. Call it inside its runtime.
    pub fn of_the_host(stirred: Box<dyn Fn() + Send + Sync>) -> Self {
        Self {
            runtime: Handle::current(),
            launcher: Arc::new(ProcessLauncher),
            env: Arc::new(|| std::env::vars_os().collect()),
            networks: downloads::https(),
            pauses: &PAUSES,
            ports: Arc::new(free_port),
            patience: Patience::default(),
            stirred,
        }
    }
}

impl LocalModelsFrom {
    fn hardware(&self) -> Hardware {
        match self {
            Self::Nowhere => Hardware::default(),
            Self::Computer(_) => Hardware::read(),
            Self::Given(given) => given.hardware.clone(),
        }
    }

    fn program(&self) -> ProgramFrom {
        match self {
            Self::Nowhere => ProgramFrom::Nowhere,
            Self::Computer(_) => ProgramFrom::Published,
            Self::Given(given) => given.program.clone(),
        }
    }

    /// The ports of this computer that are asked for model servers.
    fn servers(&self) -> &[Usual] {
        match self {
            Self::Nowhere => &[],
            Self::Computer(servers) => servers,
            Self::Given(given) => &given.servers,
        }
    }

    fn is_on_hard_disk(&self, folder: &Path) -> bool {
        matches!(self, Self::Computer(_)) && drives::Native.medium(folder) == Some(Medium::HardDisk)
    }

    /// The user whose programs' folders are looked in. `home` is theirs.
    fn env(&self, home: Option<PathBuf>) -> UserEnv {
        match self {
            Self::Nowhere => UserEnv::default(),
            Self::Computer(_) => UserEnv {
                home,
                ..UserEnv::from_process()
            },
            Self::Given(given) => given.env.clone(),
        }
    }
}

/// The models of this computer. Dropped, a look is given up.
pub struct LocalModels(Arc<Inner>);

struct Inner {
    from: LocalModelsFrom,
    env: UserEnv,
    data: PathBuf,
    finder: Finder,
    /// The files of the options and of the contexts.
    options_file: PathBuf,
    contexts_file: PathBuf,
    now: Mutex<Now>,
    looks: Mutex<Looks>,
    looked: Condvar,
    runtime: Handle,
    /// The times the user's servers were asked, apart from the looks: neither
    /// waits for the other.
    server_asks: Mutex<ServerAsks>,
    /// Held while the preset file is read and what it says is matched to the
    /// models.
    reading_preset: Mutex<()>,
    /// The preset file takes too long now, so nothing waits for it.
    preset_stalls: AtomicBool,
    patience: Patience,
    servers_answered: Condvar,
    give_up: AtomicBool,
    program: ProgramFrom,
    asked: program::Asked,
    /// Held while llama.cpp is looked for, so the last look is the last told.
    finding: Mutex<()>,
    /// Wakes whoever waits for a download to be over.
    downloaded: Condvar,
    networks: Networks,
    pauses: &'static [Duration],
    server: OnceLock<Server>,
    /// Called with `now` held, so nothing older is told after something newer.
    tell: Tell,
}

struct Now {
    settings: HostSettings,
    hardware: Hardware,
    /// What is in the folders. `None` until the first look is done.
    in_folders: Option<Found>,
    /// The same with what the user's preset file adds.
    found: Option<Found>,
    preset: Preset,
    folders: Vec<LocalModelFolder>,
    /// The user's servers as they last answered.
    servers: Vec<ModelServer>,
    looking: bool,
    options: options::ById,
    contexts: Contexts,
    /// The model in memory and the tokens its context holds, whatever options
    /// it has by now.
    holding: Option<(String, u64)>,
    /// The models on a hard disk, by their ids.
    on_hard_disk: HashSet<String>,
    program: Program,
    /// What was told last.
    told: Option<LocalModelsState>,
}

/// The user's preset file for llama.cpp as it was last read.
#[derive(Default)]
struct Preset {
    path: Option<PathBuf>,
    /// The user chose it here.
    own: bool,
    stamp: Stamp,
    /// Why it is not used, a sentence.
    problem: Option<String>,
    /// What it sets of each model, by its id.
    sets: HashMap<String, preset::FromFile>,
    /// The model that is here only while it is in memory.
    kept: Option<String>,
}

/// llama.cpp as it was last looked for.
#[derive(Default)]
struct Program {
    own: Option<Own>,
    /// The one the user located was not found.
    lost: bool,
    /// What there is to download, or was.
    archives: Option<Vec<Piece>>,
    /// The downloaded one.
    server: Option<PathBuf>,
    here: u64,
    /// The download that goes on.
    download: Option<Arc<Stop>>,
    /// Why the last one failed.
    failed: Option<String>,
}

/// The looks made, counted.
#[derive(Default)]
struct Looks {
    begun: u64,
    done: u64,
}

#[derive(Default)]
struct ServerAsks {
    count: Looks,
    /// They are to be asked once more after this.
    again: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LocalModels {
    /// Nothing is looked at yet. `home` is the user's.
    pub fn new(
        from: LocalModelsFrom,
        home: Option<PathBuf>,
        data: &Path,
        settings: HostSettings,
        works: Works,
        tell: Tell,
    ) -> Self {
        let data = data.join(LOCAL_MODELS_FOLDER);
        let options_file = data.join(OPTIONS_FILE);
        let contexts_file = data.join(CONTEXTS_FILE);
        let mut now = Now {
            settings,
            hardware: Hardware::default(),
            in_folders: None,
            found: None,
            preset: Preset::default(),
            folders: Vec::new(),
            servers: Vec::new(),
            looking: true,
            options: options::read(&options_file),
            contexts: options::read_entries(&contexts_file),
            holding: None,
            on_hard_disk: HashSet::new(),
            program: Program::default(),
            told: None,
        };
        now.arrange_servers(from.servers(), None);
        let plan = plan(&now);
        let inner = Arc::new(Inner {
            env: from.env(home),
            program: from.program(),
            from,
            data: data.clone(),
            finder: Finder::default(),
            options_file,
            contexts_file,
            now: Mutex::new(now),
            looks: Mutex::default(),
            looked: Condvar::new(),
            runtime: works.runtime.clone(),
            server_asks: Mutex::default(),
            reading_preset: Mutex::default(),
            preset_stalls: AtomicBool::new(false),
            patience: works.patience,
            servers_answered: Condvar::new(),
            give_up: AtomicBool::new(false),
            asked: program::Asked::default(),
            finding: Mutex::default(),
            downloaded: Condvar::new(),
            networks: works.networks,
            pauses: works.pauses,
            server: OnceLock::new(),
            tell,
        });
        let (models, stirred) = (Arc::downgrade(&inner), works.stirred);
        let (loads, asks) = (Weak::clone(&models), Weak::clone(&models));
        let means = server::Means {
            folder: data,
            runtime: works.runtime,
            launcher: works.launcher,
            env: works.env,
            ports: works.ports,
            patience: works.patience,
            tell: Box::new(move || {
                stirred();
                if let Some(models) = models.upgrade() {
                    models.stands_otherwise();
                }
            }),
            loaded: Box::new(move |id, held| {
                if let Some(models) = loads.upgrade() {
                    models.holds(id, held);
                }
            }),
            fresh: Box::new(move || {
                let models = asks.upgrade();
                Box::pin(async move {
                    if let Some(models) = models {
                        models.preset_as_it_is().await;
                    }
                })
            }),
        };
        let _ = inner.server.set(Server::new(means, plan));
        Self(inner)
    }

    /// How it stands now. Every change after it is told.
    pub fn state(&self) -> LocalModelsState {
        self.0.state(&lock(&self.0.now))
    }

    /// Looks at the computer and in the folders and asks the user's servers,
    /// and answers once a look that began after this was asked is done. What
    /// each finds is told as it is found. It can take long.
    pub fn look(&self) {
        let asked = self.0.ask_servers();
        self.0.look();
        self.0.servers_answer(asked);
    }

    /// The first look, on a thread of its own, unless one was made.
    pub fn look_once(&self) {
        if lock(&self.0.looks).begun > 0 {
            return;
        }
        self.look_in_its_own_time();
    }

    fn look_in_its_own_time(&self) {
        let models = Arc::downgrade(&self.0);
        std::thread::spawn(move || {
            if let Some(models) = models.upgrade() {
                models.ask_servers();
                models.look();
            }
        });
    }

    fn find_program_in_its_own_time(&self) {
        let models = Arc::downgrade(&self.0);
        std::thread::spawn(move || {
            if let Some(models) = models.upgrade() {
                models.find_program();
            }
        });
    }

    /// Follows a change of the settings, looking again where the folders are
    /// others, and asking the servers where those are.
    pub fn follow(&self, settings: &HostSettings) {
        let looked = lock(&self.0.looks).begun > 0;
        let (folders_changed, new_servers, program_changed, preset_changed) = {
            let mut now = lock(&self.0.now);
            let (usual, ours) = (self.0.from.servers(), self.0.port());
            let sought = now.sought(usual, ours).targets();
            let before = std::mem::replace(&mut now.settings, settings.clone());
            now.arrange_servers(usual, ours);
            let mut new = now.sought(usual, ours).targets();
            new.retain(|target| !sought.iter().any(|had| had.is_same(target)));
            self.0.plan_changed(&mut now);
            (
                before.local_model_folders != settings.local_model_folders,
                new,
                before.local_model_program_folder != settings.local_model_program_folder
                    || before.local_model_program != settings.local_model_program
                    || before.local_model_card != settings.local_model_card,
                before.local_model_preset != settings.local_model_preset,
            )
        };
        if !new_servers.is_empty() && looked {
            // Not after a look at the others, which one that stalls would hold up.
            let models = Arc::clone(&self.0);
            let asked = async move { models.ask_these(new_servers).await };
            self.0.runtime.spawn(asked);
        }
        if folders_changed && looked {
            self.look_in_its_own_time();
            return;
        }
        if program_changed && looked {
            self.find_program_in_its_own_time();
        }
        if preset_changed && looked {
            let models = Arc::clone(&self.0);
            std::thread::spawn(move || models.take_preset(None));
        }
    }

    /// Sets how model `id` is run.
    pub fn set_options(&self, id: &str, set: Option<LocalModelOptions>) -> Result<(), String> {
        let set = set.filter(|options| !options.is_automatic());
        if let Some(problem) = set.as_ref().and_then(options::problem) {
            return Err(problem);
        }
        let mut now = lock(&self.0.now);
        if servers::is_served(id) {
            let server = servers::name_of_server(&now.servers, id);
            return Err(format!(
                "{server} runs this model, so its options are set there."
            ));
        }
        now.model(id)?;
        let mut all = now.options.clone();
        match set {
            Some(options) => all.insert(id.to_owned(), options),
            None => all.remove(id),
        };
        options::write(&self.0.options_file, &all)
            .map_err(|err| format!("The options could not be saved: {err}."))?;
        now.options = all;
        // What it held was with the options it had.
        now.holding.take_if(|(model, _)| model == id);
        if now.contexts.remove(id).is_some() {
            self.0.keep_contexts(&now);
        }
        if let Some(server) = self.0.server.get() {
            server.forget_problem(id);
        }
        self.0.plan_changed(&mut now);
        Ok(())
    }

    /// Every model llama.cpp can open and those of the user's servers, as a
    /// launch is told of them, once they were looked for: `wait` for that, or
    /// `None` where it was not done yet, and then it begins.
    pub fn given(&self, wait: bool) -> Option<Vec<LocalModelGiven>> {
        if wait {
            let asked = self.0.ask_servers_first();
            self.0.look_first();
            self.0.follow_preset();
            self.0.servers_answer(asked);
        } else if lock(&self.0.looks).done == 0 {
            self.look_once();
            return None;
        }
        let now = lock(&self.0.now);
        now.found.as_ref()?;
        let twins = now.twins();
        let models = now.models().iter().zip(names(now.models()));
        let mut given: Vec<LocalModelGiven> = models
            .filter(|(model, name)| problem_of(model, name).is_none() && !twins.contains(&model.id))
            .map(|(model, name)| now.given(model, name))
            .chain(now.served().map(|(_, model)| model.given.clone()))
            .collect();
        given.sort_by_cached_key(|model| model.name.to_lowercase());
        Some(given)
    }

    /// Has the user's servers asked, and answers once the one they added at
    /// `address` was. Blocking.
    pub fn ask_server(&self, address: &str) {
        let asked = self.0.ask_servers();
        self.0.servers_answer_or(asked, |now| {
            let mut servers = now.servers.iter();
            let it = servers.find(|server| server.own && server.address == address);
            it.is_some_and(|it| it.standing != LocalModelServerStanding::Looking)
        });
    }

    /// Model `id` as a launch on it is told of it, though it may be one
    /// [`Self::given`] leaves to a server that has it too. One of a server that
    /// was not there at the last look is asked for again. Blocking.
    ///
    /// # Errors
    ///
    /// Why it cannot be used, a sentence.
    pub fn find(&self, id: &str) -> Result<LocalModelGiven, String> {
        if servers::is_served(id) {
            let served = |now: &Now| {
                let mut all = now.served();
                all.find_map(|(_, model)| (model.id == id).then(|| model.given.clone()))
            };
            if let Some(given) = served(&lock(&self.0.now)) {
                return Ok(given);
            }
            let asked = self.0.ask_servers();
            self.0.servers_answer_or(asked, |now| served(now).is_some());
            let now = lock(&self.0.now);
            return served(&now).ok_or_else(|| servers::why_gone(&now.servers, id));
        }
        self.0.look_first();
        self.0.follow_preset();
        let now = lock(&self.0.now);
        let mut models = now.models().iter().zip(names(now.models()));
        models
            .find(|(model, name)| model.id == id && problem_of(model, name).is_none())
            .map(|(model, name)| now.given(model, name))
            .ok_or_else(|| local::gone(id))
    }

    /// What the server of the user's that has model `id` is called, or `None`
    /// for a model Floti runs.
    pub fn server_of(&self, id: &str) -> Option<String> {
        servers::is_served(id).then(|| servers::name_of_server(&lock(&self.0.now).servers, id))
    }

    /// What model `id` is called, or `None` for one that is not here.
    pub fn name_of(&self, id: &str) -> Option<String> {
        let now = lock(&self.0.now);
        if let Some((_, model)) = now.served().find(|(_, model)| model.id == id) {
            return Some(model.given.name.clone());
        }
        let at = now.models().iter().position(|model| model.id == id)?;
        names(now.models()).into_iter().nth(at)
    }

    /// Begins to download llama.cpp, unless it is here or on its way.
    pub fn download(&self) -> Result<(), String> {
        // Which build is known only once the computer was looked at.
        self.0.look_first();
        let (stop, archives, into) = {
            let mut now = lock(&self.0.now);
            let program = &mut now.program;
            if program.own.is_some() || program.server.is_some() || program.download.is_some() {
                return Ok(());
            }
            let archives = program.archives.clone().ok_or(NO_PROGRAM)?;
            let stop = Arc::<Stop>::default();
            program.download = Some(Arc::clone(&stop));
            program.failed = None;
            self.0.told(&mut now);
            (stop, archives, self.0.program_folder(&now.settings))
        };
        let models = Arc::clone(&self.0);
        std::thread::spawn(move || models.download(&stop, archives, &into));
        Ok(())
    }

    /// Stops the download, and answers once it has.
    pub fn stop_download(&self) -> Result<(), String> {
        let now = lock(&self.0.now);
        if let Some(stop) = &now.program.download {
            stop.ask();
        }
        drop(
            self.0
                .downloaded
                .wait_while(now, |now| now.program.download.is_some())
                .unwrap_or_else(PoisonError::into_inner),
        );
        Ok(())
    }

    /// Deletes what was downloaded.
    pub fn remove_program(&self) -> Result<(), String> {
        self.stop_download()?;
        let (archives, from) = {
            let mut now = lock(&self.0.now);
            // Nothing begins to run it from here on.
            now.program.server = None;
            now.program.failed = None;
            self.0.plan_changed(&mut now);
            let archives = now.program.archives.clone().unwrap_or_default();
            (archives, self.0.program_folder(&now.settings))
        };
        let ended = self
            .0
            .server
            .get()
            .map_or(Ok(()), |server| server.let_go_of(from.folder()));
        let removed = ended.and_then(|()| {
            from.remove(&archives)
                .map_err(|err| format!("llama.cpp could not be deleted: {err}."))
        });
        self.0.find_program();
        removed
    }

    /// Takes model `id` out of memory.
    pub fn unload(&self, id: &str) -> Result<(), String> {
        if let Some(server) = self.server_of(id) {
            return Err(format!(
                "{server} runs this model, so it is unloaded there."
            ));
        }
        lock(&self.0.now).model(id)?;
        self.0
            .server
            .get()
            .map_or(Ok(()), |server| server.unload(id))
    }

    /// What the session with this grant waits for before a model answers it,
    /// and how far that is, 0 to 100.
    pub fn doing(&self, who: GrantId) -> Option<(SessionDoing, Option<u8>)> {
        self.0.server.get()?.doing(who)
    }
}

impl DirectRoute for LocalModels {
    fn name(&self) -> &str {
        ROUTE
    }

    fn prefix(&self) -> &str {
        PREFIX
    }

    fn max_body(&self) -> usize {
        BODY_MAX
    }

    fn answer(&self, request: DirectRequest) -> AnswerFuture<'_> {
        let ask = Ask {
            who: request.caller.grant,
            holds: request.holds,
            method: request.method,
            path: request.path,
            body: request.body,
        };
        // After a restart a session can ask before any client did.
        let look = (lock(&self.0.looks).done == 0).then(|| {
            let models = Arc::clone(&self.0);
            Arc::new(move || models.look_first()) as LookOnce
        });
        let models = Arc::clone(&self.0);
        let ask_servers: LookOnce = Arc::new(move || models.servers_answer(models.ask_servers()));
        let server = self.0.server.get();
        let models = Arc::clone(&self.0);
        Box::pin(async move {
            // It may name a model anew.
            models.preset_as_it_is().await;
            match server {
                Some(server) => server.answer(ask, look, ask_servers).await,
                None => server::route::not_found(),
            }
        })
    }

    fn left(&self, grant: GrantId) {
        if let Some(server) = self.0.server.get() {
            server.left(grant);
        }
    }

    fn close(&self) {
        if let Some(server) = self.0.server.get() {
            server.close();
        }
    }
}

impl Drop for LocalModels {
    fn drop(&mut self) {
        self.0.give_up.store(true, Ordering::Relaxed);
        if let Some(stop) = &lock(&self.0.now).program.download {
            stop.ask();
        }
        self.close();
    }
}

impl Inner {
    /// Looks, unless one look is done: then nothing.
    fn look_first(&self) {
        self.look_until(lock(&self.looks), 1);
    }

    fn look(&self) {
        let looks = lock(&self.looks);
        let mine = looks.begun + 1;
        self.look_until(looks, mine);
    }

    /// Looks until the look counted `mine` is done.
    fn look_until<'a>(&'a self, mut looks: MutexGuard<'a, Looks>, mine: u64) {
        while looks.done < mine {
            if looks.begun > looks.done {
                looks = self
                    .looked
                    .wait(looks)
                    .unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            looks.begun += 1;
            drop(looks);
            {
                // Dropped even if the look panics, so nobody waits for it.
                let _done = Done(self);
                self.look_now();
            }
            looks = lock(&self.looks);
        }
    }

    /// Has the user's servers asked, unless there is nowhere to ask, and
    /// answers what to wait for with [`Self::servers_answer`].
    fn ask_servers(self: &Arc<Self>) -> u64 {
        let mut asks = lock(&self.server_asks);
        let mine = asks.count.begun + 1;
        if asks.count.begun > asks.count.done {
            asks.again = true;
            return mine;
        }
        asks.count.begun = mine;
        if self.from.servers().is_empty() && lock(&self.now).settings.local_model_servers.is_empty()
        {
            asks.count.done = mine;
            return mine;
        }
        let models = Arc::downgrade(self);
        self.runtime.spawn(async move {
            while let Some(models) = models.upgrade() {
                models.ask_servers_now().await;
                let mut asks = lock(&models.server_asks);
                asks.count.done = asks.count.begun;
                models.servers_answered.notify_all();
                if !std::mem::take(&mut asks.again) {
                    return;
                }
                asks.count.begun += 1;
            }
        });
        mine
    }

    /// Has them asked, unless they were: then what to wait for is that.
    fn ask_servers_first(self: &Arc<Self>) -> u64 {
        if lock(&self.server_asks).count.begun == 0 {
            self.ask_servers();
        }
        1
    }

    /// Waits until the servers were asked as often as `mine` says. Blocking.
    fn servers_answer(&self, mine: u64) {
        self.servers_answer_or(mine, |_| false);
    }

    /// The same, or until what came of them is `enough`.
    fn servers_answer_or(&self, mine: u64, enough: impl Fn(&Now) -> bool) {
        let asks = lock(&self.server_asks);
        let _ = self
            .servers_answered
            .wait_timeout_while(asks, SERVERS_ANSWER, |asks| {
                asks.count.done < mine && !enough(&lock(&self.now))
            });
    }

    /// The port Floti's own llama.cpp listens at.
    fn port(&self) -> Option<u16> {
        self.server.get().and_then(Server::port)
    }

    async fn ask_servers_now(&self) {
        let targets = {
            let now = lock(&self.now);
            now.sought(self.from.servers(), self.port()).targets()
        };
        self.ask_these(targets).await;
    }

    /// Asks the servers `targets`, and has what each says known as it comes.
    async fn ask_these(&self, targets: Vec<Target>) {
        let Some(server) = self.server.get() else {
            return;
        };
        match server.client() {
            Ok(client) => {
                let told = |target, said| self.server_said(target, said);
                servers::look(client, targets, servers::WITHIN, told).await;
            }
            Err(why) => {
                log_line!("floti host: no model server was asked: {why}");
                for target in targets {
                    self.server_said(target, Said::Nothing);
                }
            }
        }
    }

    fn server_said(&self, target: Target, said: Said) {
        {
            let mut now = lock(&self.now);
            let now = &mut *now;
            let sought = Sought {
                usual: self.from.servers(),
                own: &now.settings.local_model_servers,
                ours: self.port(),
            };
            servers::take(&mut now.servers, target, said, &sought);
            self.plan_changed(now);
        }
        // Whoever waits looks at it with this lock held.
        let _asks = lock(&self.server_asks);
        self.servers_answered.notify_all();
    }

    fn look_now(&self) {
        let own: Vec<PathBuf> = {
            let mut now = lock(&self.now);
            now.looking = true;
            self.told(&mut now);
            let own = now.settings.local_model_folders.iter();
            own.map(PathBuf::from).collect()
        };
        let hardware = self.from.hardware();
        {
            let mut now = lock(&self.now);
            now.hardware = hardware;
            self.told(&mut now);
        }
        let found = self.finder.look(&self.env, &own, &self.give_up);
        let folders = found
            .as_ref()
            .map(|found| folders_told(&self.env, &own, found));
        if let (Some(found), Some(folders)) = (found, folders) {
            lock(&self.now).folders = folders;
            self.take_preset(Some(found));
        }
        self.find_program();
        let mut now = lock(&self.now);
        now.looking = false;
        self.told(&mut now);
    }

    /// The preset file to read, and whether the user chose it here.
    fn preset_path(&self, settings: &HostSettings) -> Option<(PathBuf, bool)> {
        if let Some(chosen) = &settings.local_model_preset {
            return Some((PathBuf::from(chosen), true));
        }
        let path = places::path_var(&self.env, PRESET_VARIABLE)?;
        path.is_absolute().then_some((path, false))
    }

    /// Reads the user's preset file again if it is another or not as it was,
    /// once whoever reads it now is done. Blocking.
    fn follow_preset(&self) {
        let one = lock(&self.reading_preset);
        let (wanted, path, stamp) = {
            let now = lock(&self.now);
            let wanted = self.preset_path(&now.settings).map(|(path, _)| path);
            (wanted, now.preset.path.clone(), now.preset.stamp)
        };
        if wanted != path || path.is_some_and(|path| preset_file::stamp(&path) != stamp) {
            self.read_preset(&one, None);
        }
    }

    /// [`Self::follow_preset`], waited for as long as patience has it: after
    /// that the file counts as it was last read.
    async fn preset_as_it_is(self: Arc<Self>) {
        let has_one = {
            let now = lock(&self.now);
            now.preset.path.is_some() || self.preset_path(&now.settings).is_some()
        };
        if !has_one || self.preset_stalls.load(Ordering::SeqCst) {
            return;
        }
        let models = Arc::clone(&self);
        let mut reads = tokio::task::spawn_blocking(move || models.follow_preset());
        let waited = tokio::time::timeout(self.patience.file, &mut reads).await;
        if waited.is_err() && !self.preset_stalls.swap(true, Ordering::SeqCst) {
            log_line!(
                "floti host: the preset file for llama.cpp takes long to read, so it counts as it \
                 was last read"
            );
            self.runtime.clone().spawn(async move {
                let _ = reads.await;
                self.preset_stalls.store(false, Ordering::SeqCst);
            });
        }
    }

    /// Reads the user's preset file, and has the models be those `found` in the
    /// folders, or those that were, with what it says. Blocking.
    fn take_preset(&self, found: Option<Found>) {
        self.read_preset(&lock(&self.reading_preset), found);
    }

    /// [`Self::take_preset`], with its lock held.
    fn read_preset(&self, _one: &MutexGuard<'_, ()>, found: Option<Found>) {
        let (in_folders, path) = {
            let now = lock(&self.now);
            let had = || now.in_folders.clone();
            let Some(found) = found.or_else(had) else {
                return;
            };
            (found, self.preset_path(&now.settings))
        };
        let mut read = Preset::default();
        let mut all = in_folders.clone();
        if let Some((path, own)) = path {
            read.stamp = preset_file::stamp(&path);
            match preset_file::read(&path, &self.data.join(server::PRESET)) {
                Ok(file) => {
                    (all, read.sets) = file.among(&self.finder, &in_folders, &self.give_up);
                }
                Err(why) => read.problem = Some(why),
            }
            (read.path, read.own) = (Some(path), own);
        }
        let on_hard_disk = self.on_hard_disk(&all);
        let deleted = self.in_memory().filter(|id| self.is_deleted(id));
        let mut now = lock(&self.now);
        let in_memory = self.in_memory().filter(|id| deleted.as_ref() != Some(id));
        now.take(in_folders, all, on_hard_disk, read, in_memory);
        self.plan_changed(&mut now);
    }

    /// Whether the file of model `id` is no longer there. One that cannot be
    /// looked for may be. Blocking.
    fn is_deleted(&self, id: &str) -> bool {
        let path = lock(&self.now).model(id).map(|model| model.path.clone());
        path.is_ok_and(|path| matches!(path.try_exists(), Ok(false)))
    }

    /// The model llama.cpp has in memory, or is bringing there.
    fn in_memory(&self) -> Option<String> {
        self.server.get()?.standing().holds
    }

    /// The server stands otherwise than it did: what was only for the model it
    /// had in memory goes with that.
    fn stands_otherwise(&self) {
        let mut now = lock(&self.now);
        if now.let_go_but(self.in_memory().as_deref()) {
            self.plan_changed(&mut now);
        } else {
            self.told(&mut now);
        }
    }

    /// Model `id` was loaded, and its context is `held`.
    fn holds(&self, id: &str, held: Held) {
        let mut now = lock(&self.now);
        let is_in_memory = self.in_memory().as_deref() == Some(id);
        let holding = is_in_memory.then(|| (id.to_owned(), held.tokens));
        let is_new = now.contexts.insert(id.to_owned(), held) != Some(held);
        if is_new {
            self.keep_contexts(&now);
        }
        if is_new || now.holding != holding {
            now.holding = holding;
            // Sessions are told of it.
            self.plan_changed(&mut now);
        }
    }

    fn keep_contexts(&self, now: &Now) {
        if let Err(err) = options::write(&self.contexts_file, &now.contexts) {
            log_line!("floti host: what the local models hold was not kept: {err}");
        }
    }

    /// The models on a hard disk, each folder looked at once.
    fn on_hard_disk(&self, found: &Found) -> HashSet<String> {
        let mut folders: HashMap<&Path, bool> = HashMap::new();
        let mut on = HashSet::new();
        for model in &found.models {
            let folder = model.path.parent().unwrap_or(&model.path);
            let is_on = folders
                .entry(folder)
                .or_insert_with(|| self.from.is_on_hard_disk(folder));
            if *is_on {
                on.insert(model.id.clone());
            }
        }
        on
    }

    /// Where llama.cpp is downloaded to.
    fn program_folder(&self, settings: &HostSettings) -> Downloaded {
        match &settings.local_model_program_folder {
            Some(folder) => Downloaded::within(Path::new(folder)),
            None => Downloaded::new(self.data.join(PROGRAM_FOLDER)),
        }
    }

    /// Looks for llama.cpp. It can take long.
    fn find_program(&self) {
        let _one = lock(&self.finding);
        let (hardware, settings) = {
            let now = lock(&self.now);
            (now.hardware.clone(), now.settings.clone())
        };
        let located = settings.local_model_program.as_deref().map(Path::new);
        let theirs = self.program.own(located, &self.asked);
        let folder = self.program_folder(&settings);
        let archives = self
            .program
            .archives(&hardware, &settings, folder.may_use_cuda());
        let of = archives.as_deref();
        let server = of.and_then(|archives| folder.server(archives));
        let here = of.map_or(0, |archives| folder.here(archives));
        let mut now = lock(&self.now);
        let program = &mut now.program;
        program.own = theirs.own;
        program.lost = theirs.lost;
        program.archives = archives;
        program.server = server;
        program.here = here;
        self.plan_changed(&mut now);
    }

    fn download(&self, stop: &Stop, archives: Vec<Piece>, into: &Downloaded) {
        let mut archives = archives;
        let mut ended = self.bring(stop, &archives, into);
        if ended.is_ok() {
            ended = match into.finds_its_card(&archives) {
                Ok(true) => Ok(()),
                Ok(false) => {
                    self.find_program();
                    let instead = lock(&self.now).program.archives.clone();
                    archives = instead.unwrap_or_default();
                    self.bring(stop, &archives, into)
                }
                Err(err) => Err(Ended::Failed(program::not_unpacked(&err))),
            };
        }
        self.find_program();
        {
            let mut now = lock(&self.now);
            now.program.download = None;
            if let Err(Ended::Failed(why)) = &ended {
                log_line!("floti host: llama.cpp was not downloaded: {why}");
                now.program.failed = Some(why.clone());
            }
            self.told(&mut now);
        }
        self.downloaded.notify_all();
        if ended.is_ok() {
            // Builds it stands in for, unless one is in use still.
            for other in into.others(&archives) {
                let server = self.server.get();
                if server.is_none_or(|server| server.let_go_of(&other).is_ok()) {
                    let _ = into.clear(&other);
                }
            }
        }
    }

    /// Brings `archives` and unpacks them, telling how much is here.
    fn bring(&self, stop: &Stop, archives: &[Piece], into: &Downloaded) -> Result<(), Ended> {
        let bytes: u64 = archives.iter().map(|archive| archive.bytes).sum();
        let step = bytes / STEPS;
        let network = (self.networks)().map_err(Ended::Failed)?;
        into.complete(
            archives,
            &mut downloads::Means {
                network: network.as_ref(),
                disk: &Disk,
                stop,
                again: &mut |tries| {
                    let pause = self.pauses.get(tries as usize - 1);
                    pause.is_some_and(|pause| !stop.is_asked_within(*pause))
                },
                came: &mut |here| {
                    let mut now = lock(&self.now);
                    // Fewer than before when a damaged file comes again.
                    if here.abs_diff(now.program.here) >= step {
                        now.program.here = here;
                        self.told(&mut now);
                    }
                },
            },
        )
    }

    /// Has the server follow what changed, and tells it.
    fn plan_changed(&self, now: &mut Now) {
        if let Some(server) = self.server.get() {
            server.follow(plan(now));
        }
        self.told(now);
    }

    /// Tells how it stands, if that is not what was told last.
    fn told(&self, now: &mut Now) {
        let state = self.state(now);
        if now.told.as_ref() != Some(&state) {
            (self.tell)(&state);
            now.told = Some(state);
        }
    }
}

/// Ends a look when it is dropped.
struct Done<'a>(&'a Inner);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        let mut looks = lock(&self.0.looks);
        looks.done = looks.begun;
        self.0.looked.notify_all();
    }
}

impl Now {
    fn models(&self) -> &[Model] {
        self.found
            .as_ref()
            .map_or(&[], |found| found.models.as_slice())
    }

    /// The models of the user's servers, each with its server.
    fn served(&self) -> impl Iterator<Item = (&ModelServer, &servers::Served)> {
        let servers = self.servers.iter();
        servers.flat_map(|server| server.models.iter().map(move |model| (server, model)))
    }

    fn sought<'a>(&'a self, usual: &'a [Usual], ours: Option<u16>) -> Sought<'a> {
        Sought {
            usual,
            own: &self.settings.local_model_servers,
            ours,
        }
    }

    /// Has the servers follow the settings.
    fn arrange_servers(&mut self, usual: &[Usual], ours: Option<u16>) {
        let sought = Sought {
            usual,
            own: &self.settings.local_model_servers,
            ours,
        };
        servers::arrange(&mut self.servers, &sought);
    }

    /// The files a server has too, and lists.
    fn twins(&self) -> HashSet<String> {
        servers::twins(self.models(), &self.servers)
    }

    /// Takes what was found in the folders, and `all` with what the preset file
    /// as it was `read` adds. The model that is `in_memory`, its file still on
    /// the disk, stays as it is here where only the preset file had it and has
    /// it no more. One that a folder had goes with the folder or its file.
    fn take(
        &mut self,
        in_folders: Found,
        mut all: Found,
        mut on_hard_disk: HashSet<String>,
        mut read: Preset,
        in_memory: Option<String>,
    ) {
        let had = self.in_folders.as_ref();
        let in_a_folder =
            |id: &String| had.is_some_and(|had| had.models.iter().any(|model| model.id == *id));
        if let Some(id) = in_memory
            && !in_a_folder(&id)
            && !all.models.iter().any(|model| model.id == id)
            && let Ok(model) = self.model(&id)
        {
            all.models.push(model.clone());
            models::sort(&mut all.models);
            if let Some(sets) = self.preset.sets.remove(&id) {
                read.sets.insert(id.clone(), sets);
            }
            if self.on_hard_disk.contains(&id) {
                on_hard_disk.insert(id.clone());
            }
            read.kept = Some(id);
        }
        self.preset = read;
        self.in_folders = Some(in_folders);
        self.found = Some(all);
        self.on_hard_disk = on_hard_disk;
    }

    /// Lets go of what is here only for a model in memory, unless that is
    /// `in_memory` still. Whether there was anything.
    fn let_go_but(&mut self, in_memory: Option<&str>) -> bool {
        let is_gone = |id: &String| Some(id.as_str()) != in_memory;
        let held = self.holding.take_if(|(id, _)| is_gone(id)).is_some();
        let Some(id) = self.preset.kept.take_if(|id| is_gone(id)) else {
            return held;
        };
        if let Some(found) = &mut self.found {
            found.models.retain(|model| model.id != id);
        }
        self.preset.sets.remove(&id);
        self.on_hard_disk.remove(&id);
        true
    }

    /// `model` as the server's file has it.
    fn entry(&self, model: &Model) -> preset::Entry {
        preset::Entry {
            id: model.id.clone(),
            path: model.path.clone(),
            projector: model.projector.clone(),
            bytes: model.bytes,
            context_max: model.context_length,
            on_hard_disk: self.on_hard_disk.contains(&model.id),
            options: self.options.get(&model.id).cloned(),
            file: self.preset.sets.get(&model.id).cloned().unwrap_or_default(),
        }
    }

    /// What `model` held when it was last loaded, if that was with the options
    /// it has, or what it holds while it is in memory.
    fn held(&self, model: &Model) -> Option<u64> {
        if let Some((id, tokens)) = &self.holding
            && *id == model.id
        {
            return Some(*tokens);
        }
        let held = self.contexts.get(&model.id)?;
        let section = preset::section_of(&self.entry(model), &self.hardware, &self.settings);
        (held.options == preset::mark(&section)).then_some(held.tokens)
    }

    fn model(&self, id: &str) -> Result<&Model, String> {
        let model = self.models().iter().find(|model| model.id == id);
        model.ok_or_else(|| NOT_HERE.to_owned())
    }

    fn given(&self, model: &Model, name: String) -> LocalModelGiven {
        LocalModelGiven {
            id: model.id.clone(),
            name,
            context: self.context_of(model),
            pictures: model.projector.is_some(),
            thinking: model.thinking,
            responses: true,
        }
    }

    /// How many tokens `model`'s context holds: what it held when it was last
    /// loaded with the options it has, else what the user or their preset file
    /// set, else the least it is loaded with.
    fn context_of(&self, model: &Model) -> u64 {
        let set = self.options.get(&model.id);
        let set = set.and_then(|options| options.context_size);
        let file = self.preset.sets.get(&model.id);
        let set = set.or_else(|| file?.context_size).map(u64::from);
        self.held(model)
            .or(set)
            .unwrap_or(preset::CONTEXT_FLOOR.into())
            .min(model.context_length.unwrap_or(u64::MAX))
    }
}

impl Program {
    fn told(&self, folder: &Path) -> LocalModelProgram {
        if let Some(own) = &self.own {
            let folder = own.path.parent().unwrap_or(&own.path);
            let version = own.version.split(" (").next().unwrap_or_default();
            return LocalModelProgram {
                standing: LocalModelProgramStanding::Ready,
                own: true,
                located: own.located,
                lost: self.lost,
                bytes: 0,
                here: 0,
                folder: folder.to_string_lossy().into_owned(),
                version: Some(version.to_owned()),
            };
        }
        let standing = if self.download.is_some() {
            LocalModelProgramStanding::Downloading
        } else if self.server.is_some() {
            LocalModelProgramStanding::Ready
        } else if self.archives.is_none() {
            LocalModelProgramStanding::Unavailable
        } else if let Some(why) = self.failed.clone() {
            LocalModelProgramStanding::Failed { why }
        } else {
            LocalModelProgramStanding::Missing
        };
        let archives = self.archives.as_deref().unwrap_or_default();
        let bytes = archives.iter().map(|archive| archive.bytes).sum();
        LocalModelProgram {
            // Its archives are gone once they are unpacked.
            here: if self.server.is_some() {
                bytes
            } else {
                self.here
            },
            standing,
            own: false,
            located: false,
            lost: self.lost,
            bytes,
            folder: folder.to_string_lossy().into_owned(),
            version: self
                .archives
                .is_some()
                .then(|| Downloaded::version().to_owned()),
        }
    }
}

/// Why `model`, called `name`, cannot be run, a sentence.
fn problem_of(model: &Model, name: &str) -> Option<&'static str> {
    preset::problem(name, &model.path, model.projector.as_deref())
}

/// What there is to run, for the server.
fn plan(now: &Now) -> Plan {
    let program = match (&now.program.own, &now.program.server) {
        (Some(own), _) => Ok(own.path.clone()),
        (None, Some(server)) => Ok(server.clone()),
        (None, None) => Err(NOT_DOWNLOADED.to_owned()),
    };
    let models = now.models().iter().zip(names(now.models()));
    let twins = now.twins();
    Plan {
        program,
        models: models
            .map(|(model, name)| {
                let entry = now.entry(model);
                let options = entry.options.as_ref();
                Planned {
                    problem: problem_of(model, &name),
                    given: now.given(model, name.clone()),
                    listed_by_server: twins.contains(&model.id),
                    fit: computer::fit(model.bytes, options, &now.hardware, &now.settings),
                    entry,
                    name,
                }
            })
            .collect(),
        servers: now.servers.clone(),
        hardware: now.hardware.clone(),
        settings: now.settings.clone(),
    }
}

impl Inner {
    fn state(&self, now: &Now) -> LocalModelsState {
        let standing = self.server.get().map(Server::standing).unwrap_or_default();
        state(now, self.program_folder(&now.settings).folder(), &standing)
    }
}

fn state(now: &Now, program: &Path, standing: &server::Standing) -> LocalModelsState {
    let names = names(now.models());
    let stands = |id: &str| match &standing.loading {
        Some((loading, far)) if loading == id => {
            (LocalModelStanding::Loading, far.map(server::hundredths))
        }
        _ if standing.loaded.as_deref() == Some(id) => (LocalModelStanding::Loaded, None),
        _ => (LocalModelStanding::Unloaded, None),
    };
    let twins = now.twins();
    let files = now
        .models()
        .iter()
        .zip(names)
        .filter(|(model, _)| !twins.contains(&model.id))
        .map(|(model, name)| {
            let options = now.options.get(&model.id);
            let (stands, progress) = stands(&model.id);
            let limit = options.and_then(|options| options.memory_limit);
            let is_limited = limit.or(now.settings.local_model_memory_limit).is_some();
            let file = now.preset.sets.get(&model.id);
            LocalModel {
                id: model.id.clone(),
                name,
                quantization: model.quantization.map(str::to_owned),
                bytes: model.bytes,
                fit: computer::fit(model.bytes, options, &now.hardware, &now.settings),
                standing: stands,
                progress,
                problem: standing.problems.get(&model.id).cloned(),
                context_max: model.context_length,
                options: options.cloned(),
                preset: file.and_then(|set| set.told(is_limited)),
                server: None,
            }
        });
    let served = now.served().map(|(server, model)| LocalModel {
        id: model.id.clone(),
        name: model.given.name.clone(),
        quantization: model.quantization.clone(),
        bytes: model.bytes,
        fit: LocalModelFit::Unknown,
        standing: LocalModelStanding::Unloaded,
        progress: None,
        problem: None,
        context_max: model.context_max,
        options: None,
        preset: None,
        server: Some(server.name.clone()),
    });
    let mut models: Vec<LocalModel> = files.chain(served).collect();
    models.sort_by_cached_key(|model| model.name.to_lowercase());
    LocalModelsState {
        program: now.program.told(program),
        computer: computer::told(&now.hardware, &now.settings),
        models,
        folders: now.folders.clone(),
        servers: now.servers.iter().map(ModelServer::told).collect(),
        preset: Some(LocalModelPreset {
            path: now
                .preset
                .path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            own: now.preset.own,
            problem: now.preset.problem.clone(),
        }),
        partial: now.found.as_ref().is_some_and(|found| found.partial),
        looking: now.looking,
    }
}

/// What each model is called: its name, with its quantization where another
/// has that name, and its file's where that is not enough.
fn names(models: &[Model]) -> Vec<String> {
    let mut names: Vec<String> = models.iter().map(|model| model.name.clone()).collect();
    let quantization = |model: &Model| model.quantization.map(str::to_owned);
    let file = |model: &Model| {
        let stem = model.path.file_stem()?;
        Some(stem.to_string_lossy().into_owned())
    };
    for more in [&quantization as &dyn Fn(&Model) -> Option<String>, &file] {
        let mut count: BTreeMap<String, usize> = BTreeMap::new();
        for name in &names {
            *count.entry(name.to_lowercase()).or_default() += 1;
        }
        for (name, model) in names.iter_mut().zip(models) {
            if count[&name.to_lowercase()] > 1
                && let Some(more) = more(model)
                && !name.to_lowercase().contains(&more.to_lowercase())
            {
                *name = format!("{name} {more}");
            }
        }
    }
    names
}

/// The folders to show: those that are there, and all of the user's.
fn folders_told(env: &UserEnv, own: &[PathBuf], found: &Found) -> Vec<LocalModelFolder> {
    let mut told: Vec<LocalModelFolder> = Vec::new();
    let all = folders(env, own);
    let mut counts = vec![0; all.len()];
    for model in &found.models {
        // The first folder it is in is the one it was found through.
        let at = all.iter().position(|folder| {
            folder.source == model.source && model.path.starts_with(&folder.path)
        });
        if let Some(at) = at {
            counts[at] += 1;
        }
    }
    for (folder, models) in all.into_iter().zip(counts) {
        let own = folder.source == Source::Folder;
        let there = folder.path.is_dir();
        if !own && !there {
            continue;
        }
        let name = match folder.source {
            Source::HuggingFace => "Hugging Face".to_owned(),
            Source::LmStudio => "LM Studio".to_owned(),
            Source::LlamaCpp => "llama.cpp".to_owned(),
            Source::Folder => folder.path.file_name().map_or_else(
                || folder.path.to_string_lossy().into_owned(),
                |name| name.to_string_lossy().into_owned(),
            ),
        };
        told.push(LocalModelFolder {
            readable: there && !found.unreadable.contains(&folder.path),
            path: folder.path.to_string_lossy().into_owned(),
            name,
            own,
            models,
        });
    }
    told
}

#[cfg(test)]
mod tests;
