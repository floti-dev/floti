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
use crate::workspace::worktrees::{self, Worker};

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
        worktrees::list(&project, || self.workers())
    }

    fn remove(&self, project: &str, folder: &str) -> Result<WorktreeRemoval, String> {
        let project = self.project(project)?;
        worktrees::remove(&project, Path::new(folder), || self.workers())
    }

    /// The sessions that work or worked in worktrees, read with the store
    /// held for no longer.
    fn workers(&self) -> Result<Vec<Worker>, String> {
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        worktrees::workers(store.connection())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{GitRepo, TestDirs, eventually};

    /// A path as `sh` reads it on every OS.
    fn in_sh(path: &Path) -> String {
        path.display().to_string().replace('\\', "/")
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_store_is_free_while_git_looks_at_a_worktree() {
        let dirs = TestDirs::new();
        let repo = GitRepo::init(dirs.folder("a repo"));
        repo.write("file.txt", "one\n");
        repo.commit_all("first");
        let worktree = repo.path().join(".floti").join("worktrees").join("one");
        repo.git(&[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/one",
            worktree.to_str().unwrap(),
        ]);
        // git asks this what has changed: it says that git has begun, and
        // answers once it is let go.
        let asked = dirs.folder("asked");
        let [begun, go, script] = ["begun", "go", "script"].map(|name| asked.join(name));
        std::fs::write(
            &script,
            format!(
                ": > \"{}\"\nleft=80\nwhile [ ! -e \"{}\" ] && [ $left -gt 0 ]; do\n  \
                 sleep 0.1\n  left=$((left - 1))\ndone\nexit 1\n",
                in_sh(&begun),
                in_sh(&go)
            ),
        )
        .unwrap();
        repo.git(&[
            "config",
            "core.fsmonitor",
            &format!("sh \"{}\"", in_sh(&script)),
        ]);

        let project = repo.path().display().to_string();
        let store = Store::open(&dirs.data).unwrap();
        store
            .connection()
            .execute(
                "INSERT INTO profiles (name, root, overlays, access) VALUES ('repo', ?1, '[]', '[]')",
                [&project],
            )
            .unwrap();
        let store = Arc::new(Mutex::new(store));
        let projects = Arc::new(Projects {
            roots: Arc::new(KnownRoots::new(Arc::clone(&store), Vec::new)),
            store: Arc::clone(&store),
        });

        let listing = tokio::task::spawn_blocking({
            let (projects, project) = (Arc::clone(&projects), project.clone());
            move || projects.list(&project)
        });
        eventually("git to look at the worktree", || {
            begun.exists().then_some(())
        })
        .await;
        assert!(
            store.try_lock().is_ok(),
            "held while the worktrees are listed"
        );
        std::fs::write(&go, "").unwrap();
        let listed = listing.await.unwrap().unwrap().worktrees;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].uncommitted, Some(false));

        std::fs::remove_file(&begun).unwrap();
        std::fs::remove_file(&go).unwrap();
        let removing = tokio::task::spawn_blocking({
            let folder = listed[0].folder.clone();
            move || projects.remove(&project, &folder)
        });
        eventually("git to look at the worktree again", || {
            begun.exists().then_some(())
        })
        .await;
        assert!(store.try_lock().is_ok(), "held while a worktree is removed");
        std::fs::write(&go, "").unwrap();
        let removal = removing.await.unwrap().unwrap();
        assert_eq!(removal.refusal, None);
        assert!(removal.removed && !worktree.exists());
    }
}
