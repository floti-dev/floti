use floti_protocol::BackendId;

use super::*;
use crate::Result;
use crate::agent::{Launch, LaunchFolder, LaunchRequest};

use Availability::{Missing, NotSetUp, Ready, SignedOut, Unknown};

/// A backend that is only its id and name: what it can do and whether it can
/// run here are the test's.
struct Cli(BackendId, &'static str);

impl AgentBackend for Cli {
    fn id(&self) -> &BackendId {
        &self.0
    }

    fn name(&self) -> &str {
        self.1
    }

    fn launch(&self, _request: &LaunchRequest, _folder: &LaunchFolder) -> Result<Launch> {
        unreachable!("the choice launches nothing")
    }
}

fn backends() -> Vec<Arc<dyn AgentBackend>> {
    vec![
        Arc::new(Cli(BackendId::new("claude-code"), "Claude Code")),
        Arc::new(Cli(BackendId::new("codex"), "Codex")),
        Arc::new(Cli(BackendId::new("other"), "Other")),
    ]
}

fn state(state: Availability) -> BackendAvailability {
    BackendAvailability {
        state,
        executable: None,
        chosen_gone: None,
        sign_in: None,
        sign_in_command: (state == SignedOut).then(|| "cli login".to_owned()),
        setup_command: (state == NotSetUp).then(|| "cli".to_owned()),
    }
}

/// A read the test's candidates never make: their availability is given.
fn unread(backend: &dyn AgentBackend) -> BackendAvailability {
    unreachable!(
        "{} was read though its availability was given",
        backend.id()
    )
}

/// The agent lists the backends in the order given, each with whether it
/// can run the agent (`None`) or why not, and its state here.
fn candidates<'a>(
    backends: &'a [Arc<dyn AgentBackend>],
    each: &[(Option<&str>, Availability)],
) -> Vec<Candidate<'a>> {
    backends
        .iter()
        .zip(each)
        .map(|(backend, (refusal, availability))| {
            let candidate = Candidate::new(backend, refusal.map(str::to_owned), &unread);
            candidate
                .availability
                .set(state(*availability))
                .expect("not read yet");
            candidate
        })
        .collect()
}

fn chosen(candidates: &[Candidate<'_>], starter: Starter) -> Result<String, String> {
    automatic(candidates, starter)
        .expect("there are candidates")
        .map(|backend| backend.id().to_string())
}

#[test]
fn a_child_takes_the_first_ready_backend_in_the_agents_order() {
    let host = backends();
    let both = candidates(&host, &[(None, Ready), (None, Ready), (None, Ready)]);
    assert_eq!(chosen(&both, Starter::Child).unwrap(), "claude-code");
    // A Codex-only host: Claude Code is missing, and never advertised.
    let codex_only = candidates(&host, &[(None, Missing), (None, Ready), (None, Missing)]);
    assert_eq!(chosen(&codex_only, Starter::Child).unwrap(), "codex");
    let listed: Vec<String> = runnable(&codex_only)
        .iter()
        .map(|each| each.backend.id().to_string())
        .collect();
    assert_eq!(listed, ["codex"]);
}

#[test]
fn a_ready_backend_comes_before_one_whose_sign_in_could_not_be_told() {
    let host = backends();
    let found = candidates(&host, &[(None, Unknown), (None, SignedOut), (None, Ready)]);
    assert_eq!(chosen(&found, Starter::Child).unwrap(), "other");
    let order: Vec<String> = runnable(&found)
        .iter()
        .map(|each| each.backend.id().to_string())
        .collect();
    assert_eq!(
        order,
        ["other", "claude-code"],
        "the order a start takes them"
    );
    let unknown_only = candidates(
        &host,
        &[(None, SignedOut), (None, Unknown), (None, Missing)],
    );
    assert_eq!(chosen(&unknown_only, Starter::Child).unwrap(), "codex");
}

#[test]
fn what_a_backend_can_do_and_the_agents_policy_come_before_its_state() {
    let host = backends();
    let found = candidates(
        &host,
        &[
            (Some("claude-code cannot enforce the rules"), Ready),
            (None, Unknown),
            (None, Ready),
        ],
    );
    assert_eq!(chosen(&found, Starter::Child).unwrap(), "other");
    // None capable: the first one's refusal, whatever the states.
    let none = candidates(
        &host,
        &[
            (
                Some("The agent gives an effort for claude-code, which has no such level"),
                Ready,
            ),
            (Some("codex cannot"), Ready),
            (Some("other cannot"), Ready),
        ],
    );
    assert_eq!(
        chosen(&none, Starter::Child).unwrap_err(),
        "The agent gives an effort for claude-code, which has no such level, so no agent was started."
    );
}

#[test]
fn a_child_with_no_capable_backend_that_can_run_here_is_refused_naming_each_reason() {
    let host = backends();
    let found = candidates(
        &host,
        &[
            (None, Missing),
            (None, SignedOut),
            (Some("other cannot"), Ready),
        ],
    );
    assert_eq!(
        chosen(&found, Starter::Child).unwrap_err(),
        "No backend that can run it can run here now: Claude Code is not installed on this host; \
         Codex is not signed in on this host (run cli login there to sign in), so no agent was started."
    );
}

#[test]
fn a_person_falls_to_the_first_capable_backend_that_is_there_and_then_the_first() {
    let host = backends();
    let signed_out = candidates(
        &host,
        &[(None, Missing), (None, SignedOut), (None, Missing)],
    );
    assert_eq!(chosen(&signed_out, Starter::Person).unwrap(), "codex");
    let missing = candidates(
        &host,
        &[(Some("no"), Ready), (None, Missing), (None, Missing)],
    );
    assert_eq!(chosen(&missing, Starter::Person).unwrap(), "codex");
    // Ready still comes first for a person.
    let ready = candidates(&host, &[(None, SignedOut), (None, Ready), (None, Unknown)]);
    assert_eq!(chosen(&ready, Starter::Person).unwrap(), "codex");
}

#[test]
fn no_candidates_is_left_to_the_caller_to_word() {
    assert!(automatic(&[], Starter::Child).is_none());
}

#[test]
fn a_named_backend_that_cannot_run_here_is_refused_with_its_reason_and_never_replaced() {
    let codex = Cli(BackendId::new("codex"), "Codex");
    assert_eq!(
        named(&codex, &state(SignedOut)).unwrap_err(),
        "Codex is not signed in on this host (run cli login there to sign in), so no agent was started on codex."
    );
    assert_eq!(
        named(&codex, &state(Missing)).unwrap_err(),
        "Codex is not installed on this host, so no agent was started on codex."
    );
    assert!(named(&codex, &state(Ready)).is_ok());
    assert!(named(&codex, &state(Unknown)).is_ok());
}

#[test]
fn a_child_start_reads_backends_in_order_only_until_one_is_ready() {
    let host = backends();
    let read: std::cell::RefCell<Vec<String>> = std::cell::RefCell::default();
    let states = [Unknown, Ready, Ready];
    let reading = |backend: &dyn AgentBackend| {
        read.borrow_mut().push(backend.id().to_string());
        let at = host
            .iter()
            .position(|each| each.id() == backend.id())
            .expect("one of the host's");
        state(states[at])
    };
    let lazy: Vec<Candidate<'_>> = host
        .iter()
        .map(|backend| Candidate::new(backend, None, &reading))
        .collect();
    assert_eq!(chosen(&lazy, Starter::Child).unwrap(), "codex");
    assert_eq!(*read.borrow(), ["claude-code", "codex"], "never the third");

    // An incapable backend is not read at all.
    read.borrow_mut().clear();
    let refused: Vec<Candidate<'_>> = host
        .iter()
        .enumerate()
        .map(|(at, backend)| {
            Candidate::new(backend, (at == 0).then(|| "cannot".to_owned()), &reading)
        })
        .collect();
    assert_eq!(chosen(&refused, Starter::Child).unwrap(), "codex");
    assert_eq!(*read.borrow(), ["codex"]);
}

#[test]
fn a_backend_whose_own_setup_is_unfinished_is_never_taken_and_says_what_to_run() {
    let host = backends();
    let found = candidates(&host, &[(None, NotSetUp), (None, Ready), (None, Ready)]);
    assert_eq!(chosen(&found, Starter::Child).unwrap(), "codex");
    let only = candidates(
        &host,
        &[(None, NotSetUp), (None, Missing), (Some("no"), Ready)],
    );
    assert_eq!(
        chosen(&only, Starter::Child).unwrap_err(),
        "No backend that can run it can run here now: Claude Code has not finished its own setup on this host \
         (run cli once there to finish its setup); Codex is not installed on this host, so no agent was started."
    );
    let codex = Cli(BackendId::new("codex"), "Codex");
    assert!(named(&codex, &state(NotSetUp)).is_err());
}
