//! An agent's config as composition reads it - its scopes, their trees and
//! the effective view of a launch - and the file, hash, time and snapshot
//! helpers the host's other surfaces share.
//!
//! Reads come through the backend's
//! [`ConfigSource`](crate::agent::ConfigSource), which lists a credential
//! file without opening it. Nothing here writes into an agent's config
//! folder: it is read-only to Floti. The snapshot-first writer
//! ([`SnapshotWriter`]) is the one a note's save and a template's authoring
//! go through, each with its own [`PathGuard`].

mod agents;
mod effective;
mod files;
mod folders;
mod json;
pub mod snapshots;
pub(crate) mod time;
mod tree;
mod writer;

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use floti_protocol::BackendId;
use floti_protocol::channels::workspace::{
    ConfigScope, ConfigScopeKind, ConfigTree, EffectiveView, EffectiveViewRequest,
};
use rusqlite::params;

use crate::agent::AgentBackend;
use crate::store::Store;

pub use agents::{ConfigAgent, ConfigAgents};
pub(crate) use effective::settings_files;
pub use effective::{EffectiveInput, effective_view};
pub use files::{
    PathGuard, hash_content, mtime_ms, normalize, read_file, read_opened, snapshot_key,
};
pub use folders::AgentConfigFolders;

pub use crate::sha256::hex_digest as sha256_hex;
use json::Json;
pub use tree::{config_unit, project_scope, read_tree, user_scope};
pub use writer::SnapshotWriter;

/// The answer to whatever reads an agent's config on a host none of whose
/// agents has config files Floti can read.
pub const NO_AGENT_CONFIG: &str = "No program on this host has config files Floti can read.";

/// Where an agent keeps its config: its config folder (the user scope) and
/// its global config file (where its `local` and `user` MCP servers live),
/// and the agent's own commands that edit them, which Floti names when it
/// refuses to write there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentConfig {
    pub config_dir: PathBuf,
    pub global_config: PathBuf,
    pub own_commands: Vec<String>,
}

/// Claude Code with its config folder under `dirs`, for tests that
/// read it and never run it.
#[cfg(test)]
pub(crate) fn test_backend(
    dirs: &crate::testkit::TestDirs,
) -> crate::agent::claude_code::ClaudeCodeBackend {
    use crate::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
    let config_dir = dirs.home.join(".claude");
    std::fs::create_dir_all(&config_dir).unwrap();
    ClaudeCodeBackend::new(
        ClaudeCodeSettings {
            program: "claude".into(),
            leading_args: Vec::new(),
            config_dir,
            pass_config_dir: true,
            sign_in_var: None,
            search_first: Vec::new(),
        },
        Arc::new(crate::platform::process_tree::Native),
    )
}

/// Names ordered as a person reads them: case folded first, then exact.
pub(crate) fn compare_names(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// One saved profile, as the reader needs it.
#[derive(Debug, Clone)]
struct Profile {
    id: u64,
    name: String,
    root: PathBuf,
    overlays: Vec<PathBuf>,
}

impl Profile {
    fn of(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let overlays: String = row.get(3)?;
        Ok(Self {
            id: row.get::<_, i64>(0)?.max(0) as u64,
            name: row.get(1)?,
            root: PathBuf::from(row.get::<_, String>(2)?),
            overlays: Json::parse(&overlays)
                .map(|value| value.strings().into_iter().map(PathBuf::from).collect())
                .unwrap_or_default(),
        })
    }
}

/// The host's agents' config, read for composition: the scopes a template
/// imports from, their trees, and what a launch on one of them would be
/// given.
pub struct ConfigReader {
    agents: ConfigAgents,
    store: Arc<Mutex<Store>>,
}

impl ConfigReader {
    /// The reader for every one of `backends` that has config files,
    /// reading the saved profiles from `store`; `None` when none has.
    pub fn of(backends: &[Arc<dyn AgentBackend>], store: Arc<Mutex<Store>>) -> Option<Self> {
        let agents = ConfigAgents::of(backends);
        (!agents.is_empty()).then_some(Self { agents, store })
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn profiles(&self) -> Result<Vec<Profile>, String> {
        let store = self.store();
        let mut statement = store
            .connection()
            .prepare("SELECT id, name, root, overlays FROM profiles ORDER BY id")
            .map_err(|err| format!("Floti could not read the saved profiles: {err}"))?;
        let rows = statement
            .query_map([], Profile::of)
            .and_then(Iterator::collect)
            .map_err(|err| format!("Floti could not read the saved profiles: {err}"))?;
        Ok(rows)
    }

    fn profile(&self, id: u64) -> Result<Option<Profile>, String> {
        let store = self.store();
        let Ok(id) = i64::try_from(id) else {
            return Ok(None);
        };
        let found = store.connection().query_row(
            "SELECT id, name, root, overlays FROM profiles WHERE id = ?1",
            params![id],
            Profile::of,
        );
        match found {
            Ok(profile) => Ok(Some(profile)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(err) => Err(format!("Floti could not read the saved profile: {err}")),
        }
    }

    /// The scopes a client can choose between: each agent's own config
    /// folder, in the host's order, then every folder a saved profile runs
    /// in or composes, each once. A profile's folders decide what its
    /// sessions see whether or not they are anywhere else.
    pub fn scopes(&self) -> Result<Vec<ConfigScope>, String> {
        let mut out: Vec<ConfigScope> = self.agents.iter().map(ConfigAgent::user_scope).collect();
        let mut seen: Vec<String> = out.iter().map(|scope| scope.path.to_lowercase()).collect();
        let markers = self.agents.project_markers();
        for profile in self.profiles()? {
            for path in std::iter::once(&profile.root).chain(&profile.overlays) {
                let scope = project_scope(path, ConfigScopeKind::Project, None, &markers);
                let key = scope.path.to_lowercase();
                if !seen.contains(&key) {
                    seen.push(key);
                    out.push(scope);
                }
            }
        }
        Ok(out)
    }

    /// The tree of the scope at `scope_path`: an agent's config folder, or
    /// a project, listed or not.
    pub fn tree(&self, scope_path: &str) -> Result<ConfigTree, String> {
        let path = normalize(Path::new(scope_path));
        Ok(self.agents.tree(&self.agents.scope(&path)))
    }

    /// The effective view for a saved profile, read from the store so it is
    /// that composition's and no other, or for a folder and overlays, as a
    /// launch on the agent the request names would be given it (the first
    /// with config files when it names none).
    pub fn effective(&self, request: &EffectiveViewRequest) -> Result<EffectiveView, String> {
        // Which agent is settled first: one that is not here is what is wrong.
        self.agents.agent(request.backend.as_ref())?;
        self.view(request.backend.as_ref(), &self.composition(request)?)
    }

    /// What `request` asks a view of: its profile as it is saved now, or
    /// its folder and overlays.
    pub fn composition(&self, request: &EffectiveViewRequest) -> Result<EffectiveInput, String> {
        match request.profile_id {
            Some(id) => {
                let profile = self
                    .profile(id)?
                    .ok_or_else(|| "That profile no longer exists.".to_owned())?;
                Ok(EffectiveInput {
                    cwd: profile.root,
                    overlays: profile.overlays,
                    profile_id: Some(profile.id),
                    profile_name: Some(profile.name),
                })
            }
            None => {
                let cwd = request.cwd.as_deref().map(str::trim).unwrap_or_default();
                if cwd.is_empty() {
                    return Err(
                        "An effective view needs either a profile or a working directory."
                            .to_owned(),
                    );
                }
                Ok(EffectiveInput {
                    cwd: PathBuf::from(cwd),
                    overlays: request.overlays.iter().map(PathBuf::from).collect(),
                    profile_id: None,
                    profile_name: None,
                })
            }
        }
    }

    /// The effective view of `input` on `backend`, the first agent with
    /// config files when none is named.
    pub fn view(
        &self,
        backend: Option<&BackendId>,
        input: &EffectiveInput,
    ) -> Result<EffectiveView, String> {
        let agent = self.agents.agent(backend)?;
        agent
            .backend
            .config()
            .and_then(|source| source.effective_view(input))
            .ok_or_else(|| {
                format!(
                    "{} has no config files Floti can read.",
                    agent.backend.name()
                )
            })
    }
}
