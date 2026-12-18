use std::path::{Path, PathBuf};
use std::sync::Mutex;

use floti_protocol::channels::workspace::ExecutableSource;
use floti_protocol::{BackendId, Knowable};

use super::*;
use crate::Result;
use crate::agent::{
    ExecutableFixes, ExecutableSetup, Launch, LaunchFolder, LaunchRequest, SignIn, SignInCheck,
};
use crate::platform::command_shell::ShellFamily;
use crate::testkit::TestDirs;

/// An agent CLI that is installed where its program file exists, and signed
/// in as the test sets it: `None` is a check that could not tell.
struct Cli {
    id: BackendId,
    program: PathBuf,
    signed_in: Mutex<Option<bool>>,
    has_check: bool,
    asked: Mutex<u32>,
}

impl Cli {
    fn at(program: PathBuf) -> Self {
        Self {
            id: BackendId::new("cli"),
            program,
            signed_in: Mutex::new(Some(true)),
            has_check: true,
            asked: Mutex::new(0),
        }
    }

    fn sign(&self, signed_in: Option<bool>) {
        *self.signed_in.lock().unwrap() = signed_in;
    }

    fn asked(&self) -> u32 {
        *self.asked.lock().unwrap()
    }
}

impl AgentBackend for Cli {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn name(&self) -> &str {
        "Some CLI"
    }

    fn launch(&self, _request: &LaunchRequest, _folder: &LaunchFolder) -> Result<Launch> {
        unreachable!("availability launches nothing")
    }

    fn executable(&self) -> Option<&dyn ExecutableSetup> {
        Some(self)
    }

    fn sign_in(&self) -> Option<&dyn SignInCheck> {
        self.has_check.then_some(self as &dyn SignInCheck)
    }
}

impl ExecutableSetup for Cli {
    fn discovered(&self) -> Option<PathBuf> {
        self.program.is_file().then(|| self.program.clone())
    }

    fn version(&self, _chosen: Option<&Path>) -> Option<String> {
        None
    }

    fn version_command(&self) -> &str {
        "cli --version"
    }

    fn use_executable(&self, _chosen: Option<PathBuf>) {}

    fn fixes(&self, _shell: ShellFamily) -> ExecutableFixes {
        ExecutableFixes {
            program: "cli".into(),
            looked_in: Vec::new(),
            install: String::new(),
            update: String::new(),
            downgrade: String::new(),
            newer: None,
        }
    }
}

impl SignInCheck for Cli {
    fn signed_in(&self) -> SignIn {
        *self.asked.lock().unwrap() += 1;
        let signed_in = match *self.signed_in.lock().unwrap() {
            Some(yes) => Knowable::Known(yes),
            None => Knowable::Unknown,
        };
        SignIn {
            signed_in,
            signal: "the fake's own answer".into(),
        }
    }

    fn sign_in_command(&self) -> &str {
        "cli login"
    }
}

/// The user's shell: nothing to find and nothing to sign in to.
struct Shell(BackendId);

impl AgentBackend for Shell {
    fn id(&self) -> &BackendId {
        &self.0
    }

    fn name(&self) -> &str {
        "Shell"
    }

    fn launch(&self, _request: &LaunchRequest, _folder: &LaunchFolder) -> Result<Launch> {
        unreachable!("availability launches nothing")
    }
}

fn install(path: &Path) {
    std::fs::write(path, b"").unwrap();
}

#[test]
fn a_cli_that_is_not_there_is_missing_and_says_it_is_not_installed() {
    let dirs = TestDirs::new();
    let cli = Cli::at(dirs.root().join("no cli here"));
    let found = availability(&cli, None);
    assert_eq!(found.state, Availability::Missing);
    assert_eq!(found.executable, None);
    assert!(!found.state.runnable());
    assert_eq!(
        found.reason(cli.name()).as_deref(),
        Some("Some CLI is not installed on this host")
    );
}

#[test]
fn an_installed_cli_is_ready_signed_out_or_unknown_as_its_own_check_says() {
    let dirs = TestDirs::new();
    let program = dirs.root().join("cli program");
    install(&program);
    let cli = Cli::at(program.clone());

    let ready = availability(&cli, None);
    assert_eq!(ready.state, Availability::Ready);
    assert_eq!(
        ready.executable,
        Some((program, ExecutableSource::Discovered))
    );
    assert_eq!(ready.reason(cli.name()), None);

    cli.sign(Some(false));
    let out = availability(&cli, None);
    assert_eq!(out.state, Availability::SignedOut);
    assert!(!out.state.runnable());
    assert_eq!(
        out.reason(cli.name()).as_deref(),
        Some("Some CLI is not signed in on this host (run cli login there to sign in)")
    );

    cli.sign(None);
    let unknown = availability(&cli, None);
    assert_eq!(unknown.state, Availability::Unknown);
    assert!(unknown.state.runnable());
    assert_eq!(unknown.reason(cli.name()), None);
}

#[test]
fn an_install_and_a_sign_in_after_the_first_read_are_seen_on_the_next() {
    let dirs = TestDirs::new();
    let program = dirs.root().join("cli program");
    let cli = Cli::at(program.clone());
    cli.sign(Some(false));
    assert_eq!(availability(&cli, None).state, Availability::Missing);
    install(&program);
    assert_eq!(availability(&cli, None).state, Availability::SignedOut);
    cli.sign(Some(true));
    assert_eq!(availability(&cli, None).state, Availability::Ready);
}

#[test]
fn a_chosen_executable_wins_and_one_that_has_gone_is_missing_not_replaced() {
    let dirs = TestDirs::new();
    let found = dirs.root().join("found cli");
    install(&found);
    let chosen = dirs.root().join("my cli.exe");
    install(&chosen);
    let cli = Cli::at(found);

    let picked = availability(&cli, Some(&chosen.display().to_string()));
    assert_eq!(picked.state, Availability::Ready);
    assert_eq!(
        picked.executable,
        Some((chosen.clone(), ExecutableSource::Setting))
    );

    let gone = dirs.root().join("gone.exe");
    let missing = availability(&cli, Some(&gone.display().to_string()));
    assert_eq!(missing.state, Availability::Missing);
    assert_eq!(
        missing.reason(cli.name()),
        Some(format!(
            "The Some CLI executable chosen for this host, {}, is no longer there",
            gone.display()
        ))
    );
    // A blank choice is no choice.
    assert_eq!(availability(&cli, Some("  ")).state, Availability::Ready);
}

#[test]
fn a_backend_with_nothing_to_find_or_no_sign_in_check_is_ready() {
    assert_eq!(
        availability(&Shell(BackendId::new("shell")), None).state,
        Availability::Ready
    );
    let dirs = TestDirs::new();
    let program = dirs.root().join("cli program");
    install(&program);
    let mut cli = Cli::at(program);
    cli.has_check = false;
    let found = availability(&cli, None);
    assert_eq!(found.state, Availability::Ready);
    assert_eq!(found.sign_in, None);
}

#[test]
fn one_question_asks_each_backend_once() {
    let dirs = TestDirs::new();
    let program = dirs.root().join("cli program");
    install(&program);
    let cli = Cli::at(program);
    let chosen = std::collections::BTreeMap::new();
    let looking = Looking::new(&chosen);
    assert_eq!(looking.of(&cli).state, Availability::Ready);
    cli.sign(Some(false));
    assert_eq!(looking.of(&cli).state, Availability::Ready);
    assert_eq!(cli.asked(), 1);
    // The next question reads it again.
    assert_eq!(
        Looking::new(&chosen).of(&cli).state,
        Availability::SignedOut
    );
}

/// Presence reads the disk alone: a CLI that is not there is Missing, one
/// that is there is Ready whether or not it is signed in, and its sign-in
/// check is never asked.
#[test]
fn presence_asks_no_sign_in_and_tells_only_whether_the_cli_is_there() {
    let dirs = TestDirs::new();
    let program = dirs.root().join("cli");
    let cli = Cli::at(program.clone());
    assert_eq!(presence(&cli, None), Availability::Missing);
    install(&program);
    cli.sign(Some(false));
    assert_eq!(presence(&cli, None), Availability::Ready);
    cli.sign(None);
    assert_eq!(presence(&cli, None), Availability::Ready);
    assert_eq!(
        presence(&Shell(BackendId::new("shell")), None),
        Availability::Ready
    );
    assert_eq!(cli.asked(), 0, "no sign-in check was run");
}
