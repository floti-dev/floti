//! Project discovery: `discovery:*`, `scan:status`, `git:updated`,
//! `git:refresh` and `roots:*`. `workspace:create` is served with templates.
//!
//! Scans happen when today's app has them: one when the host starts, as the
//! desktop's main process scans once its window is up, and one whenever a
//! client asks (after it adds or removes a root, say). Git is read again
//! when a client asks with `git:refresh`, which the desktop's window sends
//! each time it gets the focus back. A scan and a refresh read every project
//! on the disk and run `git` in each, so both run off the connection's task:
//! the keys typed into the sessions on that connection, and their output,
//! never wait on them. Refreshes asked for together share their reads
//! ([`DiscoveryService::refresh_git`]). Reading the cache and suggesting
//! roots read the disk too, and accepting or removing a root is a settings
//! write, which takes its turn with every other one.
//!
//! What subscribers see of a scan, in order: `scan:status` running, then the
//! result on `discovery:updated` (and, when it read git, the same git state
//! on `git:updated`, so that snapshot is never older than the scan's), then
//! `scan:status` stopped. Scans that overlap are one running stretch.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use floti_protocol::channel::Router;
use floti_protocol::channels::workspace::{
    AcceptRoot, CachedProject, DiscoveryResult, DiscoveryUpdated, GitUpdated, ReadCachedDiscovery,
    RefreshGit, RemoveRoot, ScanForProjects, ScanStatus, ScanStatusChanged, SuggestRoots,
};

use super::blocking::BlockingRoutes;
use super::{Caller, Feature, FeatureContext, WorkspaceContext};
use crate::server::events::Events;
use crate::workspace::discovery::{AgentProjects, DiscoveryService, GitStates, ScanTicket, scan};

pub(crate) struct Discovery {
    scanner: Arc<Scanner>,
    /// Whose queue `roots:accept` and `roots:remove` join, beside every other
    /// settings write.
    workspace: Arc<WorkspaceContext>,
}

/// The discovery service and what its subscribers are told.
struct Scanner {
    service: DiscoveryService,
    events: Arc<Events>,
    running: Mutex<Running>,
}

#[derive(Default)]
struct Running {
    scans: usize,
    /// Why a scan of the current stretch failed outright, if one did.
    error: Option<String>,
}

impl Discovery {
    /// Serves the discovery channels and starts the host's first scan. Its
    /// roots are decided here; only the walk runs in the background, and a
    /// walk the host outlives writes nothing.
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        let workspace = &context.workspace;
        let service = DiscoveryService::new(
            context.hosted.ledger().shared_store(),
            Arc::clone(&workspace.settings),
            workspace.run.home.clone(),
            AgentProjects::of(context.hosted.backends()),
        );
        context.events.serve_state_from::<DiscoveryUpdated>(&None)?;
        context
            .events
            .serve_state::<ScanStatusChanged, _>(&ScanStatus {
                running: false,
                error: None,
            })?;
        context
            .events
            .serve_state::<GitUpdated, _>(&GitStates::new())?;
        let scanner = Arc::new(Scanner {
            service,
            events: Arc::clone(&context.events),
            running: Mutex::new(Running::default()),
        });
        let ticket = scanner.service.begin_scan()?;
        scanner.started();
        let first = Arc::downgrade(&scanner);
        tokio::task::spawn_blocking(move || first_scan(&first, &ticket));
        Ok(Self {
            scanner,
            workspace: Arc::clone(&context.workspace),
        })
    }

    /// The projects, for what inside the host lists them.
    pub fn handle(&self) -> ProjectsHandle {
        ProjectsHandle(Arc::downgrade(&self.scanner))
    }
}

/// The projects and workspaces the host knows. Holds the feature weakly.
#[derive(Clone)]
pub(crate) struct ProjectsHandle(Weak<Scanner>);

impl ProjectsHandle {
    /// Every one there is now, once new ones have been looked for with
    /// `rescan`, as the user's own scan does. Blocking.
    pub fn list(&self, rescan: bool) -> Result<Vec<CachedProject>, String> {
        let scanner = self
            .0
            .upgrade()
            .ok_or_else(|| "The host is stopping.".to_owned())?;
        if rescan {
            scanner.scan(true)?;
        }
        scanner.service.cached().map_err(|err| err.to_string())
    }
}

fn first_scan(scanner: &Weak<Scanner>, ticket: &ScanTicket) {
    let Some(agents) = scanner
        .upgrade()
        .map(|scanner| scanner.service.agents().clone())
    else {
        return;
    };
    let result = scan::scan(&ticket.roots, true, &agents);
    let Some(scanner) = scanner.upgrade() else {
        return;
    };
    let outcome = scanner.service.finish_scan(ticket, result);
    // Nobody asked for this one: its result goes to the subscribers alone.
    let _ = scanner.landed(outcome, true);
}

impl Scanner {
    fn lock(&self) -> MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn status(&self, status: &ScanStatus) {
        if let Err(err) = self.events.set_state::<ScanStatusChanged, _>(status) {
            log_line!("floti host: {err}");
        }
    }

    /// A scan has started: the first of a stretch says so.
    fn started(&self) {
        let mut running = self.lock();
        running.scans += 1;
        if running.scans == 1 {
            running.error = None;
            self.status(&ScanStatus {
                running: true,
                error: None,
            });
        }
    }

    /// A scan has finished with `outcome`: its result is pushed, and the
    /// last of a stretch says the scans have stopped.
    fn landed(
        &self,
        outcome: crate::Result<DiscoveryResult>,
        read_git: bool,
    ) -> Result<DiscoveryResult, String> {
        let outcome = outcome.map_err(|err| err.to_string());
        if let Ok(result) = &outcome {
            self.publish(result, read_git);
        }
        let mut running = self.lock();
        running.scans = running.scans.saturating_sub(1);
        if let Err(error) = &outcome {
            running.error = Some(error.clone());
        }
        if running.scans == 0 {
            let error = running.error.take();
            self.status(&ScanStatus {
                running: false,
                error,
            });
        }
        outcome
    }

    fn publish(&self, result: &DiscoveryResult, read_git: bool) {
        let pushed = self
            .events
            .set_state_as::<DiscoveryUpdated>(result, &Some(result.clone()));
        if let Err(err) = pushed {
            log_line!("floti host: {err}");
        }
        if read_git {
            let states: GitStates = result
                .projects
                .iter()
                .map(|project| (project.path.clone(), project.git.clone()))
                .collect();
            self.git(&states);
        }
    }

    fn git(&self, states: &GitStates) {
        if let Err(err) = self.events.set_state::<GitUpdated, _>(states) {
            log_line!("floti host: {err}");
        }
    }

    fn scan(&self, include_git: bool) -> Result<DiscoveryResult, String> {
        self.started();
        let outcome = self.service.scan(include_git);
        self.landed(outcome, include_git)
    }

    fn refresh_git(&self) -> Result<GitStates, String> {
        self.service.refresh_git(|states| self.git(states))
    }
}

impl Feature for Discovery {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let scanner = || Arc::clone(&self.scanner);
        let writes = &self.workspace.settings_writes;
        router
            .handle_blocking::<ReadCachedDiscovery, _>(move |()| {
                let scanner = scanner();
                move || scanner.service.cached().map_err(|err| err.to_string())
            })
            .handle_blocking::<ScanForProjects, _>(move |request| {
                let scanner = scanner();
                move || scanner.scan(request.include_git.unwrap_or(true))
            })
            .handle_blocking::<RefreshGit, _>(move |()| {
                let scanner = scanner();
                move || scanner.refresh_git()
            })
            .handle_blocking::<SuggestRoots, _>(move |()| {
                let scanner = scanner();
                move || Ok(scanner.service.suggest())
            })
            .handle_ordered::<AcceptRoot, _>(writes, move |root| {
                let scanner = scanner();
                move || scanner.service.accept(&root.path)
            })
            .handle_ordered::<RemoveRoot, _>(writes, move |root| {
                let scanner = scanner();
                move || scanner.service.remove(&root.path)
            });
    }
}
