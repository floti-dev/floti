//! Project discovery: scan roots, workspaces and each project's git state.
//!
//! - [`scan`]: walking the roots into workspaces and projects, and which
//!   cached rows a scan or a removed root proves wrong.
//! - [`inventory`]: what a project holds, and what each agent CLI keeps
//!   there.
//! - [`git`]: a working tree's branch and change counts, by running `git`.
//! - [`suggest`]: first-run guesses for a scan root.
//! - [`sweeps`]: git refreshes asked for together, sharing their reads.
//!
//! [`DiscoveryService`] is what the host keeps between requests: the last
//! scan, the discovery cache in the store (which [`KnownRoots`] reads, so a
//! scan's folders are known the moment it lands), and the scan roots in the
//! host's settings. Pins are settings too, and nothing here writes them: a
//! scan never takes a pin away, one whose folder is gone included.
//!
//! [`KnownRoots`]: crate::workspace::roots::KnownRoots

pub mod git;
pub mod inventory;
pub mod scan;
pub mod suggest;
mod sweeps;

pub use inventory::AgentProjects;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use floti_protocol::channels::workspace::{
    CachedProject, DiscoveryResult, GitState, HostSettingsPatch,
};

use crate::agent_config::time::now_iso;
use crate::store::Store;
use crate::store::projects::{cache_projects, forget_projects, read_cached_projects};
use crate::workspace::settings::SettingsService;
use crate::{Error, Result};
use sweeps::Sweeps;

/// Git state by project path; `None` where the folder is not a repository.
pub type GitStates = BTreeMap<String, Option<GitState>>;

/// A scan that has started: the roots it walks and its place in the order
/// scans started in.
#[derive(Debug, Clone)]
pub struct ScanTicket {
    number: u64,
    pub roots: Vec<String>,
}

#[derive(Default)]
struct Scans {
    /// How many scans have started.
    started: u64,
    /// The ticket of the scan whose result is current.
    applied: u64,
    last: Option<DiscoveryResult>,
}

/// Discovery as the host keeps it.
pub struct DiscoveryService {
    store: Arc<Mutex<Store>>,
    settings: Arc<SettingsService>,
    /// What each of the host's agent CLIs keeps in a project.
    agents: AgentProjects,
    /// Where suggestions look for `~/.harness`.
    home: Option<PathBuf>,
    scans: Mutex<Scans>,
    /// Git read again, one refresh at a time, shared by everyone who asked
    /// for it while the one before ran.
    refreshes: Sweeps<std::result::Result<GitStates, String>>,
}

impl DiscoveryService {
    pub fn new(
        store: Arc<Mutex<Store>>,
        settings: Arc<SettingsService>,
        home: Option<PathBuf>,
        agents: AgentProjects,
    ) -> Self {
        Self {
            store,
            settings,
            agents,
            home,
            scans: Mutex::new(Scans::default()),
            refreshes: Sweeps::default(),
        }
    }

    /// The rows the last scans left, for painting before a fresh one lands.
    pub fn cached(&self) -> Result<Vec<CachedProject>> {
        read_cached_projects(lock(&self.store).connection())
    }

    /// What each of the host's agent CLIs keeps in a project, as scans read
    /// it.
    pub fn agents(&self) -> &AgentProjects {
        &self.agents
    }

    /// The last scan's result, if one has landed.
    pub fn last(&self) -> Option<DiscoveryResult> {
        lock(&self.scans).last.clone()
    }

    /// Scans the roots, reading git state when `include_git`, and keeps the
    /// result.
    pub fn scan(&self, include_git: bool) -> Result<DiscoveryResult> {
        let ticket = self.begin_scan()?;
        let result = scan::scan(&ticket.roots, include_git, &self.agents);
        self.finish_scan(&ticket, result)
    }

    /// Decides what a scan walks and gives it its place in the order: the
    /// roots, adopting what discovery can justify when setup is finished and
    /// there are none (see [`Self::ensure_scan_roots`]).
    pub fn begin_scan(&self) -> Result<ScanTicket> {
        let roots = self.ensure_scan_roots()?;
        let mut scans = lock(&self.scans);
        scans.started += 1;
        Ok(ScanTicket {
            number: scans.started,
            roots,
        })
    }

    /// Keeps `result`, from the scan `ticket` began, unless a scan that
    /// started later has already landed: that one describes the roots as
    /// they are now, so it is the answer, and nothing is written.
    ///
    /// Kept means cached, and the cached rows this walk proves wrong
    /// forgotten ([`scan::disproved_project_paths`]).
    pub fn finish_scan(
        &self,
        ticket: &ScanTicket,
        result: DiscoveryResult,
    ) -> Result<DiscoveryResult> {
        let mut scans = lock(&self.scans);
        if ticket.number < scans.applied
            && let Some(last) = &scans.last
        {
            return Ok(last.clone());
        }
        scans.applied = ticket.number;
        {
            let mut store = lock(&self.store);
            let conn = store.connection_mut();
            cache_projects(conn, &result.projects, &result.workspaces, &now_iso())?;
            let cached: Vec<String> = read_cached_projects(conn)?
                .into_iter()
                .map(|row| row.path)
                .collect();
            forget_projects(conn, &scan::disproved_project_paths(&cached, &result))?;
        }
        scans.last = Some(result.clone());
        Ok(result)
    }

    /// Reads git again for the projects the last scan found, or the cached
    /// ones before any scan, and records it on the last scan and its cached
    /// rows. One refresh runs at a time. A refresh asked for while one runs
    /// waits for it and is answered by the next, which starts as it ends and
    /// answers everyone who asked meanwhile: a burst of asks reads git at
    /// most twice, and nobody is answered with state read before they asked.
    /// `read` is told what each refresh read, once, by whoever ran it.
    pub fn refresh_git(
        &self,
        read: impl FnOnce(&GitStates),
    ) -> std::result::Result<GitStates, String> {
        self.refreshes.run(|| {
            let states = self.read_git_again().map_err(|err| err.to_string())?;
            read(&states);
            Ok(states)
        })
    }

    /// One refresh: git read for every project, and recorded.
    fn read_git_again(&self) -> Result<GitStates> {
        let paths: Vec<String> = match self.last() {
            Some(last) => last.projects.into_iter().map(|p| p.path).collect(),
            None => self.cached()?.into_iter().map(|row| row.path).collect(),
        };
        let states = git::read_git_states(&paths);
        {
            let mut scans = lock(&self.scans);
            if let Some(last) = &mut scans.last {
                // A project a scan found after the paths were read keeps the
                // git state that scan read.
                for project in &mut last.projects {
                    if let Some(state) = states.get(&project.path) {
                        project.git = state.clone();
                    }
                }
                // The workspaces go in with them: the write is an upsert over
                // the same rows, and the projects alone would put null over
                // every recorded `template:`.
                cache_projects(
                    lock(&self.store).connection_mut(),
                    &last.projects,
                    &last.workspaces,
                    &now_iso(),
                )?;
            }
        }
        Ok(states)
    }

    /// Best guesses for a first-run scan root.
    pub fn suggest(&self) -> Vec<String> {
        let start = std::env::current_dir().unwrap_or_default();
        suggest::suggest_roots(&start, self.home.as_deref())
    }

    /// Adds `path` to the scan roots unless it is one already, compared
    /// ignoring case, and answers the roots after.
    pub fn accept(&self, path: &str) -> std::result::Result<Vec<String>, String> {
        add_roots(&self.settings, &[path.to_owned()])
    }

    /// Takes `path` out of the scan roots, compared ignoring case, and
    /// forgets the cached rows only it covered; rows a remaining root still
    /// covers stay, and nothing on disk is touched. Answers the roots after.
    pub fn remove(&self, path: &str) -> std::result::Result<Vec<String>, String> {
        let after = self
            .settings
            .update(|settings| {
                Some(HostSettingsPatch {
                    scan_roots: Some(
                        settings
                            .scan_roots
                            .iter()
                            .filter(|root| !same_text(root, path))
                            .cloned()
                            .collect(),
                    ),
                    ..HostSettingsPatch::default()
                })
            })
            .map_err(|err| err.to_string())?;
        self.forget_orphans(path, &after.scan_roots)
            .map_err(|err| err.to_string())?;
        Ok(after.scan_roots)
    }

    /// Forgets the cached rows under `removed` that none of `remaining`
    /// covers.
    fn forget_orphans(&self, removed: &str, remaining: &[String]) -> Result<()> {
        let mut store = lock(&self.store);
        let conn = store.connection_mut();
        let cached: Vec<String> = read_cached_projects(conn)?
            .into_iter()
            .map(|row| row.path)
            .collect();
        forget_projects(
            conn,
            &scan::orphaned_project_paths(&cached, removed, remaining),
        )?;
        Ok(())
    }

    /// The scan roots, adopting the suggestions when there are none and
    /// setup has been finished. Before setup nothing is adopted: the
    /// suggestions are offered there, where they can be declined.
    fn ensure_scan_roots(&self) -> Result<Vec<String>> {
        let settings = self
            .settings
            .update(|settings| {
                if !settings.scan_roots.is_empty() || settings.first_run_completed_at.is_none() {
                    return None;
                }
                let suggested = self.suggest();
                (!suggested.is_empty()).then(|| HostSettingsPatch {
                    scan_roots: Some(suggested),
                    ..HostSettingsPatch::default()
                })
            })
            .map_err(|err| Error::Refused(err.to_string()))?;
        Ok(settings.scan_roots)
    }
}

/// Adds each of `paths` that is not a scan root already, compared ignoring
/// case, in order, and answers the roots after. Nothing is written when
/// every one is a root already. A workspace made from a template becomes a
/// root through this too.
pub fn add_roots(
    settings: &SettingsService,
    paths: &[String],
) -> std::result::Result<Vec<String>, String> {
    settings
        .update(|current| {
            let mut merged = current.scan_roots.clone();
            for path in paths {
                if !merged.iter().any(|root| same_text(root, path)) {
                    merged.push(path.clone());
                }
            }
            (merged.len() != current.scan_roots.len()).then(|| HostSettingsPatch {
                scan_roots: Some(merged),
                ..HostSettingsPatch::default()
            })
        })
        .map(|after| after.scan_roots)
        .map_err(|err| err.to_string())
}

/// Two spellings of one root: equal ignoring case, as today's app compares
/// them.
fn same_text(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
