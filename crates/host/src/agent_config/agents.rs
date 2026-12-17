//! Every agent CLI on the host that has config files Floti can read, and
//! which of them a scope belongs to.
//!
//! A user scope is one agent's config folder, so it is read through that
//! agent alone. A project or workspace scope is a folder every agent reads
//! in its own shape (Claude Code's `.claude`, Codex's `.codex`, the shared
//! `AGENTS.md` and `.agents/skills`), so its tree is every agent's listing of
//! it, each file once.

use std::path::Path;
use std::sync::Arc;

use floti_protocol::BackendId;
use floti_protocol::channels::workspace::{ConfigFile, ConfigScope, ConfigScopeKind, ConfigTree};

use super::files::normalize;
use super::time::now_iso;
use super::tree::{project_scope, scope_files, user_scope};
use super::{AgentConfig, NO_AGENT_CONFIG};
use crate::agent::AgentBackend;
use crate::agent::config_listing::{is_credential, sort_files};

/// One agent CLI and where it keeps its config.
#[derive(Clone)]
pub struct ConfigAgent {
    pub backend: Arc<dyn AgentBackend>,
    pub config: AgentConfig,
}

impl ConfigAgent {
    /// Its user scope: its config folder, named as its own.
    pub fn user_scope(&self) -> ConfigScope {
        ConfigScope {
            backend: Some(self.backend.id().clone()),
            ..user_scope(&self.config.config_dir)
        }
    }

    /// Whether `path` is its config folder.
    fn owns(&self, path: &Path) -> bool {
        normalize(path)
            .as_os_str()
            .eq_ignore_ascii_case(normalize(&self.config.config_dir).as_os_str())
    }
}

/// The host's agent CLIs that have config files, in the host's order.
#[derive(Clone, Default)]
pub struct ConfigAgents {
    agents: Vec<ConfigAgent>,
}

impl ConfigAgents {
    /// Each of `backends` whose config source says where it keeps its config.
    pub fn of(backends: &[Arc<dyn AgentBackend>]) -> Self {
        let agents = backends
            .iter()
            .filter_map(|backend| {
                let config = backend.config()?.agent_config()?;
                Some(ConfigAgent {
                    backend: Arc::clone(backend),
                    config,
                })
            })
            .collect();
        Self { agents }
    }

    pub fn is_empty(&self) -> bool {
        self.agents.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ConfigAgent> {
        self.agents.iter()
    }

    /// The agent `backend` names, or the first when it names none. An agent
    /// the host does not run, or one without config files, is refused by
    /// name.
    pub fn agent(&self, backend: Option<&BackendId>) -> Result<&ConfigAgent, String> {
        let first = self
            .agents
            .first()
            .ok_or_else(|| NO_AGENT_CONFIG.to_owned())?;
        let Some(wanted) = backend else {
            return Ok(first);
        };
        self.agents
            .iter()
            .find(|agent| agent.backend.id() == wanted)
            .ok_or_else(|| format!("{wanted} has no config files Floti can read on this host."))
    }

    /// The agent whose config folder `path` is.
    pub fn owning(&self, path: &Path) -> Option<&ConfigAgent> {
        self.agents.iter().find(|agent| agent.owns(path))
    }

    /// The scope at `path`: an agent's user scope where it is that agent's
    /// config folder, else a project scope.
    pub fn scope(&self, path: &Path) -> ConfigScope {
        self.owning(path).map_or_else(
            || {
                project_scope(
                    path,
                    ConfigScopeKind::Project,
                    None,
                    &self.project_markers(),
                )
            },
            ConfigAgent::user_scope,
        )
    }

    /// `scope`'s files: its own agent's for a user scope, every agent's for
    /// a project, each file once and sorted as one listing. A folder an
    /// agent could not read is an error beside the files the others listed.
    pub fn tree(&self, scope: &ConfigScope) -> ConfigTree {
        let mut files: Vec<ConfigFile> = Vec::new();
        let mut errors = Vec::new();
        let readers: Vec<&ConfigAgent> = match (&scope.backend, scope.kind) {
            (Some(id), ConfigScopeKind::User) => self
                .agents
                .iter()
                .filter(|agent| agent.backend.id() == id)
                .collect(),
            _ => self.agents.iter().collect(),
        };
        for agent in readers {
            match scope_files(agent.backend.as_ref(), scope) {
                Ok(listed) => {
                    for file in listed {
                        if !files
                            .iter()
                            .any(|seen| seen.path.eq_ignore_ascii_case(&file.path))
                        {
                            files.push(file);
                        }
                    }
                }
                Err(error) => errors.push(error),
            }
        }
        sort_files(&mut files);
        ConfigTree {
            scope: scope.clone(),
            files,
            errors,
            scanned_at: now_iso(),
        }
    }

    /// Whether `path` is one of any agent's credential files, which nothing
    /// opens.
    pub fn is_credential(&self, path: &Path) -> bool {
        self.agents
            .iter()
            .any(|agent| is_credential(&agent.backend.credential_paths(), path))
    }

    /// Why any agent keeps a project's file at `rel_path` out of templates,
    /// as the first that does says.
    pub fn kept_out_of_project(&self, rel_path: &str) -> Option<&'static str> {
        self.agents.iter().find_map(|agent| {
            agent
                .backend
                .config()
                .and_then(|source| source.kept_out_of_project(rel_path))
        })
    }

    /// The top-level names a project file may sit under in a template: each
    /// agent's project markers (`.claude`, `.codex`, `AGENTS.md`, ...).
    pub fn project_markers(&self) -> Vec<String> {
        let mut markers: Vec<String> = Vec::new();
        for agent in &self.agents {
            for marker in agent.backend.workspace().project_markers() {
                if !markers.iter().any(|seen| seen.eq_ignore_ascii_case(marker)) {
                    markers.push(marker.to_owned());
                }
            }
        }
        markers
    }
}
