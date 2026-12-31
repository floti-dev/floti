//! The models of this computer as clients see them: what the last look found,
//! what of it the computer can run, and what the user set.
//!
//! [`Inner::now`] is held for a moment only, never over work on the disk.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use floti_protocol::channels::local_models::{
    LocalModel, LocalModelFolder, LocalModelOptions, LocalModelProgram, LocalModelProgramStanding,
    LocalModelStanding, LocalModelsState,
};
use floti_protocol::channels::workspace::HostSettings;

use super::computer::{self, Hardware};
use super::options::{self, OptionsFile};
use super::{Finder, Found, Model, Source, folders};
use crate::platform::folders::UserEnv;

/// What Floti keeps for local models, in the data folder.
pub const LOCAL_MODELS_FOLDER: &str = "local-models";
/// Where llama.cpp goes in it, unless the user chose another folder.
const PROGRAM_FOLDER: &str = "llama.cpp";
const OPTIONS_FILE: &str = "options.json";

const NOT_HERE: &str = "That model is not on this computer any more.";
const NO_PROGRAM: &str = "llama.cpp cannot be downloaded for this computer.";

pub type Tell = Box<dyn Fn(&LocalModelsState) + Send + Sync>;

/// Where models are looked for, and what computer they run on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LocalModelsFrom {
    /// In the user's own folders alone, on a computer nothing is known of:
    /// what a test's host is.
    #[default]
    Nowhere,
    /// This computer, and the folders of the programs on it.
    Computer,
    Given(Box<Given>),
}

/// A computer a test describes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given {
    pub env: UserEnv,
    pub hardware: Hardware,
}

impl LocalModelsFrom {
    fn hardware(&self) -> Hardware {
        match self {
            Self::Nowhere => Hardware::default(),
            Self::Computer => Hardware::read(),
            Self::Given(given) => given.hardware.clone(),
        }
    }

    /// The user whose programs' folders are looked in. `home` is theirs.
    fn env(&self, home: Option<PathBuf>) -> UserEnv {
        match self {
            Self::Nowhere => UserEnv::default(),
            Self::Computer => UserEnv {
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
    file: OptionsFile,
    now: Mutex<Now>,
    looks: Mutex<Looks>,
    looked: Condvar,
    give_up: AtomicBool,
    /// Called with `now` held, so nothing older is told after something newer.
    tell: Tell,
}

struct Now {
    settings: HostSettings,
    hardware: Hardware,
    /// `None` until the first look is done.
    found: Option<Found>,
    folders: Vec<LocalModelFolder>,
    looking: bool,
    options: options::ById,
    /// What was told last.
    told: Option<LocalModelsState>,
}

/// The looks made, counted.
#[derive(Default)]
struct Looks {
    begun: u64,
    done: u64,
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
        tell: Tell,
    ) -> Self {
        let data = data.join(LOCAL_MODELS_FOLDER);
        let file = OptionsFile::new(data.join(OPTIONS_FILE));
        let now = Now {
            settings,
            hardware: Hardware::default(),
            found: None,
            folders: Vec::new(),
            looking: true,
            options: file.read(),
            told: None,
        };
        Self(Arc::new(Inner {
            env: from.env(home),
            from,
            data,
            finder: Finder::default(),
            file,
            now: Mutex::new(now),
            looks: Mutex::default(),
            looked: Condvar::new(),
            give_up: AtomicBool::new(false),
            tell,
        }))
    }

    /// How it stands now. Every change after it is told.
    pub fn state(&self) -> LocalModelsState {
        state(&lock(&self.0.now), &self.0.data)
    }

    /// Looks at the computer and in the folders, and answers once a look that
    /// began after this was asked is done. It can take long.
    pub fn look(&self) {
        self.0.look();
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
                models.look();
            }
        });
    }

    /// Follows a change of the settings, looking again where the folders are
    /// others.
    pub fn follow(&self, settings: &HostSettings) {
        let looked = lock(&self.0.looks).begun > 0;
        let folders_changed = {
            let mut now = lock(&self.0.now);
            let changed = now.settings.local_model_folders != settings.local_model_folders;
            now.settings.clone_from(settings);
            self.0.told(&mut now);
            changed
        };
        if folders_changed && looked {
            self.look_in_its_own_time();
        }
    }

    /// Sets how model `id` is run.
    pub fn set_options(&self, id: &str, set: Option<LocalModelOptions>) -> Result<(), String> {
        let set = set.filter(|options| !options.is_automatic());
        if let Some(problem) = set.as_ref().and_then(options::problem) {
            return Err(problem);
        }
        let mut now = lock(&self.0.now);
        now.model(id)?;
        let mut all = now.options.clone();
        match set {
            Some(options) => all.insert(id.to_owned(), options),
            None => all.remove(id),
        };
        self.0
            .file
            .write(&all)
            .map_err(|err| format!("The options could not be saved: {err}."))?;
        now.options = all;
        self.0.told(&mut now);
        Ok(())
    }

    /// Downloads llama.cpp.
    pub fn download(&self) -> Result<(), String> {
        Err(NO_PROGRAM.to_owned())
    }

    /// Stops the download.
    pub fn stop_download(&self) -> Result<(), String> {
        Ok(())
    }

    /// Deletes what was downloaded.
    pub fn remove_program(&self) -> Result<(), String> {
        Ok(())
    }

    /// Takes model `id` out of memory.
    pub fn unload(&self, id: &str) -> Result<(), String> {
        lock(&self.0.now).model(id).map(|_| ())
    }
}

impl Drop for LocalModels {
    fn drop(&mut self) {
        self.0.give_up.store(true, Ordering::Relaxed);
    }
}

impl Inner {
    fn look(&self) {
        let mut looks = lock(&self.looks);
        let mine = looks.begun + 1;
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
        let mut now = lock(&self.now);
        if let (Some(found), Some(folders)) = (found, folders) {
            now.found = Some(found);
            now.folders = folders;
        }
        now.looking = false;
        self.told(&mut now);
    }

    /// Tells how it stands, if that is not what was told last.
    fn told(&self, now: &mut Now) {
        let state = state(now, &self.data);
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

    fn model(&self, id: &str) -> Result<&Model, String> {
        let model = self.models().iter().find(|model| model.id == id);
        model.ok_or_else(|| NOT_HERE.to_owned())
    }
}

fn state(now: &Now, data: &Path) -> LocalModelsState {
    let names = names(now.models());
    let program = match &now.settings.local_model_program_folder {
        Some(folder) => PathBuf::from(folder),
        None => data.join(PROGRAM_FOLDER),
    };
    LocalModelsState {
        program: LocalModelProgram {
            standing: LocalModelProgramStanding::Unavailable,
            own: false,
            bytes: 0,
            here: 0,
            folder: program.to_string_lossy().into_owned(),
            version: None,
        },
        computer: computer::told(&now.hardware, &now.settings),
        models: now
            .models()
            .iter()
            .zip(names)
            .map(|(model, name)| {
                let options = now.options.get(&model.id);
                LocalModel {
                    id: model.id.clone(),
                    name,
                    quantization: model.quantization.map(str::to_owned),
                    bytes: model.bytes,
                    fit: computer::fit(model.bytes, options, &now.hardware, &now.settings),
                    standing: LocalModelStanding::Unloaded,
                    progress: None,
                    problem: None,
                    context_max: model.context_length,
                    options: options.cloned(),
                }
            })
            .collect(),
        folders: now.folders.clone(),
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
