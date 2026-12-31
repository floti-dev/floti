//! The host's identity, settings and setup: `app:info`, `settings:*` and
//! `setup:*`; and what every workspace feature shares ([`WorkspaceContext`]).
//!
//! `settings:changed` carries the whole settings: a subscription starts with
//! them, and every accepted write, whichever client made it and through
//! whichever channel (`settings:write`, `setup:locateBackend`,
//! `setup:complete`), sends them again to every subscriber. A write refused
//! by validation changes nothing and sends nothing.
//!
//! A backend executable the user chose is used from the host's start and
//! from the moment it is chosen or cleared: every launch, version check and
//! config-console command runs it.

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;

use floti_protocol::BackendId;
use floti_protocol::channel::Router;
use floti_protocol::channels::workspace::{
    BackendStatus, CompleteSetup, HostSettings, HostSettingsPatch, LocateBackend,
    LocateBackendRequest, ReadAppInfo, ReadSettings, ReadSetupStatus, SettingsChanged, SetupStatus,
    WriteSettings,
};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::agent::AgentBackend;
use crate::agent_config::AgentConfigFolders;
use crate::agent_config::time::now_iso;
use crate::local_models::program;
use crate::platform::folders::{Folders, UserEnv};
use crate::server::HostRun;
use crate::server::hosted::Hosted;
use crate::workspace::reading::Readable;
use crate::workspace::roots::KnownRoots;
use crate::workspace::settings::SettingsService;
use crate::workspace::{app, setup};

/// What every workspace feature is built with.
pub(crate) struct WorkspaceContext {
    pub settings: Arc<SettingsService>,
    pub roots: Arc<KnownRoots>,
    /// Which files are opened to show.
    pub reading: Arc<Readable>,
    /// Every agent's config on the host, which nothing writes.
    pub agent_config: Arc<AgentConfigFolders>,
    pub folders: Folders,
    pub run: HostRun,
    /// Every write to the host's settings, whichever feature serves it
    /// (`settings:*`, `setup:*`, `roots:*`), in the order it was asked for.
    pub settings_writes: Ordered,
}

impl WorkspaceContext {
    /// The settings over the host's store, with each backend set to run the
    /// executable they choose for it and plain terminals the shell they
    /// choose, and the known folders: the store's and each hosted session's
    /// working directory.
    pub fn new(hosted: &Arc<Hosted>, folders: Folders, run: HostRun) -> crate::Result<Self> {
        let store = hosted.ledger().shared_store();
        let settings = Arc::new(SettingsService::new(Arc::clone(&store)));
        let initial = settings.read()?;
        use_chosen_executables(hosted.backends(), &initial);
        hosted.terminals().use_shell(initial.terminal_shell);
        let backends: Vec<Arc<dyn AgentBackend>> = hosted.backends().to_vec();
        let terminals = Arc::clone(hosted);
        settings.on_change(move |settings| {
            use_chosen_executables(&backends, settings);
            terminals
                .terminals()
                .use_shell(settings.terminal_shell.clone());
        });
        let sessions = Arc::clone(hosted);
        let roots = Arc::new(KnownRoots::new(store, move || {
            sessions
                .list()
                .map(|records| records.into_iter().map(|record| record.cwd).collect())
                .unwrap_or_default()
        }));
        let reading = Arc::new(Readable::of(
            Arc::clone(&roots),
            hosted.backends().to_vec(),
            folders.data.clone(),
            UserEnv {
                home: run.home.clone(),
                ..UserEnv::from_process()
            },
        ));
        Ok(Self {
            settings,
            roots,
            reading,
            agent_config: Arc::new(AgentConfigFolders::of(hosted.backends())),
            folders,
            run,
            settings_writes: Ordered::default(),
        })
    }
}

/// Points every backend that has an executable at the one `settings` choose
/// for it, or back at the one it finds.
fn use_chosen_executables(backends: &[Arc<dyn AgentBackend>], settings: &HostSettings) {
    for backend in backends {
        if let Some(executable) = backend.executable() {
            let chosen = settings
                .backend_paths
                .get(backend.id())
                .map(|path| path.trim())
                .filter(|path| !path.is_empty())
                .map(std::path::PathBuf::from);
            executable.use_executable(chosen);
        }
    }
}

pub(crate) struct Workspace {
    shared: Arc<Shared>,
}

/// What the settings and setup requests read.
struct Shared {
    hosted: Arc<Hosted>,
    context: Arc<WorkspaceContext>,
}

impl Workspace {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        let workspace = Arc::clone(&context.workspace);
        context
            .events
            .serve_state::<SettingsChanged, _>(&workspace.settings.read()?)?;
        let events = Arc::clone(&context.events);
        workspace.settings.on_change(move |settings| {
            if let Err(err) = events.set_state::<SettingsChanged, _>(settings) {
                log_line!("floti host: {err}");
            }
        });
        Ok(Self {
            shared: Arc::new(Shared {
                hosted: Arc::clone(&context.hosted),
                context: workspace,
            }),
        })
    }
}

impl Shared {
    fn settings(&self) -> Result<HostSettings, String> {
        self.context.settings.read().map_err(|err| err.to_string())
    }

    /// Writes `patch`. A llama.cpp of the user's own is kept only once it has
    /// answered as one, and as the program, whichever way it was named.
    fn write(&self, patch: &HostSettingsPatch) -> Result<HostSettings, String> {
        let mut patch = Cow::Borrowed(patch);
        // One that is no absolute path is refused with the other values.
        if let Some(Some(path)) = &patch.local_model_program
            && Path::new(path).is_absolute()
        {
            let program = program::locate(Path::new(path))?;
            let program = program.to_string_lossy().into_owned();
            patch.to_mut().local_model_program = Some(Some(program));
        }
        self.context
            .settings
            .write(&patch)
            .map_err(|err| err.to_string())
    }

    fn setup_status(&self) -> Result<SetupStatus, String> {
        Ok(setup::setup_status(
            self.hosted.backends(),
            &self.settings()?.backend_paths,
        ))
    }

    fn backend(&self, id: &BackendId) -> Result<&Arc<dyn AgentBackend>, String> {
        self.hosted
            .backends()
            .iter()
            .find(|backend| backend.id() == id)
            .ok_or_else(|| format!("This host has no program {id}."))
    }

    /// Keeps `request.path` as the backend's executable once it has answered
    /// its version, and answers what setup finds for the backend after. A
    /// file that is not one is the answer's `error`, and nothing is kept.
    fn locate(&self, request: &LocateBackendRequest) -> Result<BackendStatus, String> {
        let backend = self.backend(&request.backend)?;
        let no_status = || format!("{} has no executable to choose.", backend.name());
        let current = self.settings()?.backend_paths;
        if let Err(problem) = setup::check_chosen(backend.as_ref(), &request.path) {
            let mut status = setup::backend_status(
                backend.as_ref(),
                current.get(&request.backend).map(String::as_str),
            )
            .ok_or_else(no_status)?;
            status.error = Some(problem);
            return Ok(status);
        }
        let mut paths = current;
        paths.insert(request.backend.clone(), request.path.clone());
        let after = self.write(&HostSettingsPatch {
            backend_paths: Some(paths),
            ..HostSettingsPatch::default()
        })?;
        setup::backend_status(
            backend.as_ref(),
            after
                .backend_paths
                .get(&request.backend)
                .map(String::as_str),
        )
        .ok_or_else(no_status)
    }
}

impl Feature for Workspace {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let shared = || Arc::clone(&self.shared);
        // A chosen executable is checked before it is kept, and a write
        // asked for after it waits for it.
        let writes = &self.shared.context.settings_writes;
        router
            .handle_blocking::<ReadAppInfo, _>(move |()| {
                let shared = shared();
                move || {
                    let store = shared.hosted.ledger().store();
                    Ok(app::app_info(
                        &shared.context.run,
                        &shared.context.folders,
                        &store,
                    ))
                }
            })
            .handle_blocking::<ReadSettings, _>(move |()| {
                let shared = shared();
                move || shared.settings()
            })
            .handle_ordered::<WriteSettings, _>(writes, move |patch| {
                let shared = shared();
                move || shared.write(&patch)
            })
            .handle_blocking::<ReadSetupStatus, _>(move |()| {
                let shared = shared();
                move || shared.setup_status()
            })
            .handle_ordered::<LocateBackend, _>(writes, move |request| {
                let shared = shared();
                move || shared.locate(&request)
            })
            .handle_ordered::<CompleteSetup, _>(writes, move |()| {
                let shared = shared();
                move || {
                    shared.write(&HostSettingsPatch {
                        first_run_completed_at: Some(Some(now_iso())),
                        ..HostSettingsPatch::default()
                    })
                }
            });
    }
}
