//! The backend a launch runs on when nothing it carries settles it: the
//! host's order, which every launch a person or a plugin makes goes through.
//! An agent's own list of backends is not part of it: an agent narrows what
//! can run, and its start chooses among what it allows
//! ([`Hosted::backend_for`](super::Hosted)).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use floti_protocol::BackendId;

use crate::agent::AgentBackend;
use crate::agent_definitions::is_plain_command;

/// The backend a launch runs on, in the host's order:
///
/// 1. the one the launch names;
/// 2. the one the profile it starts from names;
/// 3. the host's default agent CLI, `default`, where `installed` says it is;
/// 4. the first agent backend `installed` says is, in the host's order;
/// 5. the host's first backend, when none is installed, whose launch then
///    fails saying what is missing.
///
/// A backend the launch or its profile names that this host does not run is
/// refused rather than replaced: a person chose it. The user's shell is no
/// agent CLI, so only a launch that names it runs on it.
pub(super) fn launch_backend(
    backends: &[Arc<dyn AgentBackend>],
    named: Option<&BackendId>,
    profile: Option<&BackendId>,
    default: &BackendId,
    installed: impl Fn(&dyn AgentBackend) -> bool,
) -> Result<Arc<dyn AgentBackend>, String> {
    if let Some(id) = named.or(profile) {
        return backends
            .iter()
            .find(|backend| backend.id() == id)
            .cloned()
            .ok_or_else(|| format!("This Floti host has no agent backend `{id}`."));
    }
    let agents = || {
        backends
            .iter()
            .filter(|backend| !is_plain_command(backend.as_ref()))
    };
    agents()
        .find(|backend| backend.id() == default && installed(backend.as_ref()))
        .or_else(|| agents().find(|backend| installed(backend.as_ref())))
        .or_else(|| backends.first())
        .cloned()
        .ok_or_else(|| "The Floti host has no agent backend to run sessions with.".to_owned())
}

/// Whether `backend` is installed as setup would find it now, `chosen` the
/// executables the user picked: the one they chose where it is still there,
/// else the one the backend finds. A backend with no executable to find
/// always runs. The version is not asked here, as setup asks it: a launch
/// runs no program to choose one.
pub(super) fn installed_now(
    backend: &dyn AgentBackend,
    chosen: &BTreeMap<BackendId, String>,
) -> bool {
    let Some(executable) = backend.executable() else {
        return true;
    };
    match chosen
        .get(backend.id())
        .map(|path| path.trim())
        .filter(|path| !path.is_empty())
    {
        Some(path) => Path::new(path).is_file(),
        None => executable.discovered().is_some(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::Result;
    use crate::agent::{
        ExecutableFixes, ExecutableSetup, Launch, LaunchFolder, LaunchRequest, Resumer,
    };
    use crate::platform::command_shell::ShellFamily;
    use crate::testkit::TestDirs;

    /// An agent CLI that is installed or not as the test says, found at
    /// `found` when it is.
    struct Agent {
        id: BackendId,
        found: Option<PathBuf>,
    }

    impl Agent {
        fn backend(id: &str, installed: bool) -> Arc<dyn AgentBackend> {
            Arc::new(Self {
                id: BackendId::new(id),
                found: installed.then(|| PathBuf::from(format!("/bin/{id}"))),
            })
        }
    }

    impl AgentBackend for Agent {
        fn id(&self) -> &BackendId {
            &self.id
        }

        fn name(&self) -> &str {
            self.id.as_str()
        }

        fn launch(&self, _request: &LaunchRequest, _folder: &LaunchFolder) -> Result<Launch> {
            unreachable!("the order launches nothing")
        }

        fn resumer(&self) -> Option<&dyn Resumer> {
            Some(self)
        }

        fn executable(&self) -> Option<&dyn ExecutableSetup> {
            Some(self)
        }
    }

    impl Resumer for Agent {
        fn resume(
            &self,
            _request: &crate::agent::ResumeRequest,
            _folder: &LaunchFolder,
        ) -> Result<Launch> {
            unreachable!("the order resumes nothing")
        }

        fn command(&self) -> &'static str {
            "agent resume"
        }
    }

    impl ExecutableSetup for Agent {
        fn discovered(&self) -> Option<PathBuf> {
            self.found.clone()
        }

        fn version(&self, _chosen: Option<&Path>) -> Option<String> {
            None
        }

        fn version_command(&self) -> &str {
            "agent --version"
        }

        fn use_executable(&self, _chosen: Option<PathBuf>) {}

        fn fixes(&self, _shell: ShellFamily) -> ExecutableFixes {
            ExecutableFixes {
                program: self.id.to_string(),
                looked_in: Vec::new(),
                install: String::new(),
                update: String::new(),
                downgrade: String::new(),
                newer: None,
            }
        }
    }

    /// The user's shell, as a plain command: it declares nothing but running.
    struct Shell(BackendId);

    impl AgentBackend for Shell {
        fn id(&self) -> &BackendId {
            &self.0
        }

        fn name(&self) -> &str {
            "Shell"
        }

        fn launch(&self, _request: &LaunchRequest, _folder: &LaunchFolder) -> Result<Launch> {
            unreachable!("the order launches nothing")
        }
    }

    /// A host with Claude Code, Codex and the shell, in that order, each agent
    /// installed as given.
    fn host(claude: bool, codex: bool) -> Vec<Arc<dyn AgentBackend>> {
        vec![
            Agent::backend("claude-code", claude),
            Agent::backend("codex", codex),
            Arc::new(Shell(BackendId::new("shell"))),
        ]
    }

    fn found(backend: &dyn AgentBackend) -> bool {
        installed_now(backend, &BTreeMap::new())
    }

    fn order(
        backends: &[Arc<dyn AgentBackend>],
        named: Option<&str>,
        profile: Option<&str>,
        default: &str,
    ) -> Result<String, String> {
        launch_backend(
            backends,
            named.map(BackendId::new).as_ref(),
            profile.map(BackendId::new).as_ref(),
            &BackendId::new(default),
            found,
        )
        .map(|backend| backend.id().to_string())
    }

    #[test]
    fn a_named_backend_runs_whatever_the_profile_and_default_say() {
        let both = host(true, true);
        assert_eq!(
            order(&both, Some("codex"), Some("claude-code"), "claude-code").unwrap(),
            "codex"
        );
        assert_eq!(order(&both, Some("shell"), None, "codex").unwrap(), "shell");
        // Named and not installed still runs it, and its launch says why it failed.
        assert_eq!(
            order(&host(true, false), Some("codex"), None, "claude-code").unwrap(),
            "codex"
        );
        assert_eq!(
            order(&both, Some("gemini"), None, "claude-code").unwrap_err(),
            "This Floti host has no agent backend `gemini`."
        );
    }

    #[test]
    fn a_profiles_backend_comes_before_the_default() {
        let both = host(true, true);
        assert_eq!(
            order(&both, None, Some("claude-code"), "codex").unwrap(),
            "claude-code"
        );
        assert_eq!(
            order(&both, None, Some("codex"), "claude-code").unwrap(),
            "codex"
        );
        assert_eq!(
            order(&both, None, Some("gemini"), "codex").unwrap_err(),
            "This Floti host has no agent backend `gemini`."
        );
    }

    #[test]
    fn the_default_runs_where_it_is_installed() {
        assert_eq!(
            order(&host(true, true), None, None, "codex").unwrap(),
            "codex"
        );
        assert_eq!(
            order(&host(true, true), None, None, "claude-code").unwrap(),
            "claude-code"
        );
        assert_eq!(
            order(&host(false, true), None, None, "codex").unwrap(),
            "codex"
        );
    }

    #[test]
    fn a_default_not_installed_falls_to_the_first_installed_agent() {
        // A Codex-only host with Claude Code the default starts Codex.
        assert_eq!(
            order(&host(false, true), None, None, "claude-code").unwrap(),
            "codex"
        );
        assert_eq!(
            order(&host(true, false), None, None, "codex").unwrap(),
            "claude-code"
        );
        // A default this host has no adapter for, from settings another host
        // wrote, falls the same way.
        assert_eq!(
            order(&host(false, true), None, None, "gemini").unwrap(),
            "codex"
        );
    }

    #[test]
    fn with_nothing_installed_the_first_adapter_runs_and_never_the_shell() {
        assert_eq!(
            order(&host(false, false), None, None, "codex").unwrap(),
            "claude-code"
        );
        // The shell is never the default, even where it is the only backend.
        assert_eq!(
            order(&host(false, false), None, None, "shell").unwrap(),
            "claude-code"
        );
        let shell_only: Vec<Arc<dyn AgentBackend>> = vec![Arc::new(Shell(BackendId::new("shell")))];
        assert_eq!(
            order(&shell_only, None, None, "claude-code").unwrap(),
            "shell"
        );
        assert!(order(&[], None, None, "claude-code").is_err());
    }

    #[test]
    fn installed_is_the_chosen_executable_where_it_is_there_else_the_one_found() {
        let dirs = TestDirs::new();
        let chosen_file = dirs.root().join("my codex.exe");
        std::fs::write(&chosen_file, b"").unwrap();
        let chosen =
            |path: &Path| BTreeMap::from([(BackendId::new("codex"), path.display().to_string())]);
        let missing = Agent::backend("codex", false);
        let found_one = Agent::backend("codex", true);

        assert!(installed_now(missing.as_ref(), &chosen(&chosen_file)));
        assert!(
            !installed_now(found_one.as_ref(), &chosen(&dirs.root().join("gone.exe"))),
            "a chosen executable that has gone is not replaced by the one found, as setup reports it"
        );
        assert!(installed_now(found_one.as_ref(), &BTreeMap::new()));
        assert!(!installed_now(missing.as_ref(), &BTreeMap::new()));
        assert!(
            installed_now(&Shell(BackendId::new("shell")), &BTreeMap::new()),
            "a backend with nothing to find always runs"
        );
    }
}
