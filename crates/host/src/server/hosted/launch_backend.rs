//! The backend a launch runs on when nothing it carries settles it: the
//! host's order, which every launch a person or a plugin makes goes through.
//! An agent's own list of backends is not part of it: an agent narrows what
//! can run, and its start chooses among what it allows
//! ([`Hosted::backend_for`](super::Hosted)).

use std::sync::Arc;

use floti_protocol::BackendId;

use crate::agent::AgentBackend;
use crate::agent::availability::Availability;
use crate::agent_definitions::is_plain_command;

/// The backend a launch runs on, in the host's order:
///
/// 1. the one the launch names;
/// 2. the one the profile it starts from names;
/// 3. of the host's agent backends, the default agent CLI `default` first and
///    then the rest in the host's order, the first `availability` says is
///    Ready, then the first it says is Unknown (could not tell whether it is
///    signed in);
/// 4. the host's first backend, when none is, whose launch then fails saying
///    what is missing, or opens the agent for the person to sign in.
///
/// An agent that is missing, signed out or whose own setup is unfinished is
/// never chosen in 3. A backend the launch or its profile names that this
/// host does not run is refused rather than replaced: a person chose it. The
/// user's shell is no agent CLI, so only a launch that names it runs on it.
pub(super) fn launch_backend(
    backends: &[Arc<dyn AgentBackend>],
    named: Option<&BackendId>,
    profile: Option<&BackendId>,
    default: &BackendId,
    availability: impl Fn(&dyn AgentBackend) -> Availability,
) -> Result<Arc<dyn AgentBackend>, String> {
    if let Some(id) = named.or(profile) {
        return backends
            .iter()
            .find(|backend| backend.id() == id)
            .cloned()
            .ok_or_else(|| format!("This host has no program {id}."));
    }
    let agents = backends
        .iter()
        .filter(|backend| !is_plain_command(backend.as_ref()));
    let candidates: Vec<&Arc<dyn AgentBackend>> = agents
        .clone()
        .filter(|backend| backend.id() == default)
        .chain(agents.filter(|backend| backend.id() != default))
        .collect();
    // Each is read at most once, in order, and only until one is Ready.
    let mut unknown = None;
    for backend in candidates {
        match availability(backend.as_ref()) {
            Availability::Ready => return Ok(Arc::clone(backend)),
            Availability::Unknown => {
                unknown.get_or_insert(backend);
            }
            Availability::SignedOut
            | Availability::NotSetUp
            | Availability::TooOld
            | Availability::Missing => {}
        }
    }
    unknown
        .or_else(|| backends.first())
        .cloned()
        .ok_or_else(|| "This host has no program to run sessions with.".to_owned())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::Result;
    use crate::agent::{Launch, LaunchFolder, LaunchRequest, Resumer};

    /// An agent CLI, whose availability the test gives.
    struct Agent(BackendId);

    impl AgentBackend for Agent {
        fn id(&self) -> &BackendId {
            &self.0
        }

        fn name(&self) -> &str {
            self.0.as_str()
        }

        fn launch(&self, _request: &LaunchRequest, _folder: &LaunchFolder) -> Result<Launch> {
            unreachable!("the order launches nothing")
        }

        fn resumer(&self) -> Option<&dyn Resumer> {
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

    use Availability::{Missing, Ready, SignedOut, Unknown};

    /// A host with Claude Code, Codex and the shell, in that order, each agent
    /// as available as given.
    struct Host {
        backends: Vec<Arc<dyn AgentBackend>>,
        claude: Availability,
        codex: Availability,
    }

    fn host(claude: Availability, codex: Availability) -> Host {
        Host {
            backends: vec![
                Arc::new(Agent(BackendId::new("claude-code"))),
                Arc::new(Agent(BackendId::new("codex"))),
                Arc::new(Shell(BackendId::new("shell"))),
            ],
            claude,
            codex,
        }
    }

    impl Host {
        fn availability(&self, backend: &dyn AgentBackend) -> Availability {
            match backend.id().as_str() {
                "claude-code" => self.claude,
                "codex" => self.codex,
                _ => Ready,
            }
        }

        fn order(
            &self,
            named: Option<&str>,
            profile: Option<&str>,
            default: &str,
        ) -> Result<String, String> {
            launch_backend(
                &self.backends,
                named.map(BackendId::new).as_ref(),
                profile.map(BackendId::new).as_ref(),
                &BackendId::new(default),
                |backend| self.availability(backend),
            )
            .map(|backend| backend.id().to_string())
        }
    }

    #[test]
    fn a_named_backend_runs_whatever_the_profile_and_default_say() {
        let both = host(Ready, Ready);
        assert_eq!(
            both.order(Some("codex"), Some("claude-code"), "claude-code")
                .unwrap(),
            "codex"
        );
        assert_eq!(both.order(Some("shell"), None, "codex").unwrap(), "shell");
        // Named and missing or signed out still runs it: its launch says
        // what is missing, or the person signs in there.
        assert_eq!(
            host(Ready, Missing)
                .order(Some("codex"), None, "claude-code")
                .unwrap(),
            "codex"
        );
        assert_eq!(
            host(Ready, SignedOut)
                .order(None, Some("codex"), "claude-code")
                .unwrap(),
            "codex"
        );
        assert_eq!(
            both.order(Some("gemini"), None, "claude-code").unwrap_err(),
            "This host has no program gemini."
        );
    }

    #[test]
    fn a_profiles_backend_comes_before_the_default() {
        let both = host(Ready, Ready);
        assert_eq!(
            both.order(None, Some("claude-code"), "codex").unwrap(),
            "claude-code"
        );
        assert_eq!(
            both.order(None, Some("codex"), "claude-code").unwrap(),
            "codex"
        );
        assert_eq!(
            both.order(None, Some("gemini"), "codex").unwrap_err(),
            "This host has no program gemini."
        );
    }

    #[test]
    fn the_default_runs_where_it_is_ready() {
        assert_eq!(
            host(Ready, Ready).order(None, None, "codex").unwrap(),
            "codex"
        );
        assert_eq!(
            host(Ready, Ready).order(None, None, "claude-code").unwrap(),
            "claude-code"
        );
        assert_eq!(
            host(Missing, Ready).order(None, None, "codex").unwrap(),
            "codex"
        );
    }

    #[test]
    fn a_default_missing_or_signed_out_falls_to_the_first_ready_agent() {
        // A Codex-only host with Claude Code the default starts Codex.
        assert_eq!(
            host(Missing, Ready)
                .order(None, None, "claude-code")
                .unwrap(),
            "codex"
        );
        assert_eq!(
            host(SignedOut, Ready)
                .order(None, None, "claude-code")
                .unwrap(),
            "codex"
        );
        assert_eq!(
            host(Ready, Missing).order(None, None, "codex").unwrap(),
            "claude-code"
        );
        // A default this host has no adapter for, from settings another host
        // wrote, falls the same way.
        assert_eq!(
            host(Missing, Ready).order(None, None, "gemini").unwrap(),
            "codex"
        );
    }

    #[test]
    fn a_ready_agent_comes_before_the_default_when_the_default_could_not_be_told() {
        assert_eq!(
            host(Unknown, Ready)
                .order(None, None, "claude-code")
                .unwrap(),
            "codex"
        );
        // With nothing Ready, the default that could not be told runs, then
        // the first other that could not.
        assert_eq!(
            host(Unknown, Unknown).order(None, None, "codex").unwrap(),
            "codex"
        );
        assert_eq!(
            host(SignedOut, Unknown)
                .order(None, None, "claude-code")
                .unwrap(),
            "codex"
        );
    }

    #[test]
    fn the_order_stops_reading_at_the_first_ready_agent() {
        let both = host(Ready, Ready);
        let read = RefCell::new(Vec::new());
        launch_backend(
            &both.backends,
            None,
            None,
            &BackendId::new("claude-code"),
            |backend| {
                read.borrow_mut().push(backend.id().to_string());
                both.availability(backend)
            },
        )
        .unwrap();
        assert_eq!(*read.borrow(), ["claude-code"]);
    }

    #[test]
    fn with_no_agent_usable_the_first_adapter_runs_and_never_the_shell() {
        assert_eq!(
            host(Missing, Missing).order(None, None, "codex").unwrap(),
            "claude-code"
        );
        assert_eq!(
            host(SignedOut, Missing).order(None, None, "codex").unwrap(),
            "claude-code"
        );
        // The shell is never the default, even where it is the only backend.
        assert_eq!(
            host(Missing, Missing).order(None, None, "shell").unwrap(),
            "claude-code"
        );
        let shell_only = Host {
            backends: vec![Arc::new(Shell(BackendId::new("shell")))],
            claude: Missing,
            codex: Missing,
        };
        assert_eq!(
            shell_only.order(None, None, "claude-code").unwrap(),
            "shell"
        );
        let empty = Host {
            backends: Vec::new(),
            claude: Missing,
            codex: Missing,
        };
        assert!(empty.order(None, None, "claude-code").is_err());
    }
}
