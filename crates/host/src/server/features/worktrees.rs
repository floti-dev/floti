//! The agent worktrees of a project: `worktrees:list` and `worktrees:remove`.
//!
//! Every request names a project, which the host checks is one it knows (a
//! scanned project, a workspace root or a saved profile's folder) before git is
//! asked anything; a folder a hosted session merely runs in is not one. git
//! runs as a program, off the connection's task, so nothing else the
//! connection carries waits on it, and removals take effect in the order
//! they were asked for.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use floti_protocol::channel::Router;
use floti_protocol::channels::workspace::{
    AgentWorktrees, ListAgentWorktrees, RemoveAgentWorktree, WorktreeRemoval,
};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::store::Store;
use crate::workspace::roots::{KnownRoots, RootKind, refusal};
use crate::workspace::worktrees;

pub(crate) struct Worktrees {
    projects: Arc<Projects>,
    /// Removals, in the order they were asked for.
    removals: Ordered,
}

/// What a request about a project's worktrees reads.
struct Projects {
    roots: Arc<KnownRoots>,
    store: Arc<Mutex<Store>>,
}

impl Worktrees {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        Ok(Self {
            projects: Arc::new(Projects {
                roots: Arc::clone(&context.workspace.roots),
                store: context.hosted.ledger().shared_store(),
            }),
            removals: Ordered::default(),
        })
    }
}

impl Projects {
    /// The project folder, or the sentence for one the host does not know.
    fn project(&self, project: &str) -> Result<std::path::PathBuf, String> {
        let known = self.roots.known(project)?;
        if known.kind == RootKind::Session {
            return Err(refusal(project));
        }
        Ok(known.path)
    }

    fn list(&self, project: &str) -> Result<AgentWorktrees, String> {
        let project = self.project(project)?;
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        worktrees::list(&project, store.connection())
    }

    fn remove(&self, project: &str, folder: &str) -> Result<WorktreeRemoval, String> {
        let project = self.project(project)?;
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        worktrees::remove(&project, Path::new(folder), store.connection())
    }
}

impl Feature for Worktrees {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let projects = || Arc::clone(&self.projects);
        router
            .handle_blocking::<ListAgentWorktrees, _>(move |request| {
                let projects = projects();
                move || projects.list(&request.project)
            })
            .handle_ordered::<RemoveAgentWorktree, _>(&self.removals, move |request| {
                let projects = projects();
                move || projects.remove(&request.project, &request.folder)
            });
    }
}
