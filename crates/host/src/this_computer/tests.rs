use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::*;
use crate::agent::{ExecutableFixes, Version, claude_code};
use crate::platform::startup::register::{OsCommand, Ran};
use crate::platform::startup::{HostStart, linux, macos, windows};
use crate::platform::user_path::Added;
use crate::testkit::TestDirs;

const RANGE: TestedVersions = TestedVersions {
    min: Version(2, 1, 277),
    below: Version(2, 2, 0),
};

/// A `claude` found at `found`, answering its version with `says`, looked
/// for in `looked_in` before `PATH` and put right with Claude Code's own
/// lines; what it was asked is kept.
struct FakeClaude {
    found: Option<PathBuf>,
    says: Option<&'static str>,
    looked_in: Vec<PathBuf>,
    asked: Mutex<Vec<Option<PathBuf>>>,
}

impl FakeClaude {
    fn new(found: Option<&str>, says: Option<&'static str>) -> Self {
        Self {
            found: found.map(PathBuf::from),
            says,
            looked_in: vec![PathBuf::from("/home/me/.local/bin")],
            asked: Mutex::new(Vec::new()),
        }
    }
}

impl ExecutableSetup for FakeClaude {
    fn discovered(&self) -> Option<PathBuf> {
        self.found.clone()
    }

    fn version(&self, chosen: Option<&Path>) -> Option<String> {
        self.asked
            .lock()
            .unwrap()
            .push(chosen.map(Path::to_path_buf));
        self.says.map(str::to_owned)
    }

    fn version_command(&self) -> &str {
        "claude --version"
    }

    fn use_executable(&self, _chosen: Option<PathBuf>) {}

    fn fixes(&self, shell: ShellFamily) -> ExecutableFixes {
        claude_code::fixes(shell, self.looked_in.clone())
    }
}

const INSTALLED: &str = "/home/me/.local/bin/claude";

fn check(fake: &FakeClaude) -> Finding {
    agent("Claude Code", fake, Some(RANGE), ShellFamily::Posix)
}

#[test]
fn claude_in_the_tested_range_is_fine_and_is_asked_for_its_version_as_it_launches() {
    let fake = FakeClaude::new(Some(INSTALLED), Some("2.1.330 (Claude Code)"));
    assert_eq!(check(&fake), Finding::Fine);
    assert_eq!(
        *fake.asked.lock().unwrap(),
        [None::<PathBuf>],
        "asked as the backend launches it"
    );
    // The first tested version is in the range.
    let first = FakeClaude::new(Some(INSTALLED), Some("2.1.277 (Claude Code)"));
    assert_eq!(check(&first), Finding::Fine);
}

#[test]
fn claude_not_found_is_a_problem_fixed_by_anthropics_installer_in_the_users_shell() {
    let mut fake = FakeClaude::new(None, None);
    assert_eq!(
        check(&fake),
        Finding::Problem {
            problem:
                "Claude Code is not installed: there is no claude on PATH or in /home/me/.local/bin"
                    .to_owned(),
            fix: "curl -fsSL https://claude.ai/install.sh | bash".to_owned(),
        }
    );
    assert!(fake.asked.lock().unwrap().is_empty(), "nothing to ask");
    fake.looked_in.clear();
    let on_windows = agent("Claude Code", &fake, Some(RANGE), ShellFamily::PowerShell);
    assert_eq!(
        on_windows,
        Finding::Problem {
            problem: "Claude Code is not installed: there is no claude on PATH".to_owned(),
            fix: "irm https://claude.ai/install.ps1 | iex".to_owned(),
        }
    );
}

#[test]
fn claude_that_does_not_answer_its_version_is_a_problem_fixed_by_installing_it_again() {
    let fake = FakeClaude::new(Some(INSTALLED), None);
    assert_eq!(
        check(&fake),
        Finding::Problem {
            problem: format!("Claude Code at {INSTALLED} did not answer `claude --version`"),
            fix: "curl -fsSL https://claude.ai/install.sh | bash".to_owned(),
        }
    );
}

#[test]
fn claude_older_than_the_range_is_fixed_by_updating_it_and_newer_by_installing_the_first_tested() {
    let older = FakeClaude::new(Some(INSTALLED), Some("2.0.14 (Claude Code)"));
    assert_eq!(
        check(&older),
        Finding::Problem {
            problem: "Claude Code 2.0.14 is older than Floti was tested with 2.1.277 up to but not including 2.2.0".to_owned(),
            fix: "claude update".to_owned(),
        }
    );
    let newer = FakeClaude::new(Some(INSTALLED), Some("2.2.0 (Claude Code)"));
    assert_eq!(
        check(&newer),
        Finding::Problem {
            problem: "Claude Code 2.2.0 is newer than Floti was tested with 2.1.277 up to but not including 2.2.0; it still launches, and its auto-updater moves a tested version past the range again unless DISABLE_AUTOUPDATER is set".to_owned(),
            fix: "claude install 2.1.277 --force".to_owned(),
        }
    );
}

#[test]
fn claude_whose_answer_names_no_version_is_could_not_tell_never_a_problem() {
    let fake = FakeClaude::new(Some(INSTALLED), Some("Claude Code"));
    let found = check(&fake);
    assert!(
        matches!(&found, Finding::CouldNotTell { what, why }
            if what == "which version of Claude Code is installed" && why.contains("\"Claude Code\"")),
        "{found:?}"
    );
    assert!(!found.is_problem());
}

#[test]
fn an_agent_with_no_tested_range_is_fine_once_it_answers_its_version() {
    let fake = FakeClaude::new(Some(INSTALLED), Some("whatever it says"));
    assert_eq!(
        agent("Other agent", &fake, None, ShellFamily::Posix),
        Finding::Fine
    );
    let missing = FakeClaude::new(None, None);
    assert!(agent("Other agent", &missing, None, ShellFamily::Posix).is_problem());
}

#[test]
fn signed_in_is_fine_signed_out_is_a_problem_fixed_by_the_agents_own_line_and_unknown_is_no_problem()
 {
    let answer = |signed_in, signal: &str| SignIn {
        signed_in,
        signal: signal.to_owned(),
    };
    assert_eq!(
        signed_in(
            "Codex",
            &answer(Knowable::Known(true), "logged in"),
            "codex login"
        ),
        Finding::Fine
    );
    assert_eq!(
        signed_in(
            "Codex",
            &answer(Knowable::Known(false), "no"),
            "codex login"
        ),
        Finding::Problem {
            problem: "Codex is not signed in".to_owned(),
            fix: "codex login".to_owned(),
        }
    );
    let unknown = signed_in(
        "Codex",
        &answer(Knowable::Unknown, "codex login status did not run"),
        "codex login",
    );
    assert_eq!(
        unknown,
        Finding::CouldNotTell {
            what: "whether Codex is signed in".to_owned(),
            why: "codex login status did not run".to_owned(),
        }
    );
    assert!(!unknown.is_problem());
}

#[test]
fn a_listed_agent_is_a_sentence_and_no_problem() {
    let listed = Finding::Listed("codex 0.174.0 is installed".to_owned());
    assert_eq!(
        listed.sentence().as_deref(),
        Some("Codex 0.174.0 is installed.")
    );
    assert!(!listed.is_problem());
}

#[test]
fn agents_here_without_a_home_folder_could_not_tell() {
    let env = UserEnv {
        home: None,
        vars: Default::default(),
    };
    let found = agents_here(&env, ShellFamily::Posix);
    assert!(
        matches!(found.as_slice(), [Finding::CouldNotTell { what, .. }] if what == "which agents are installed"),
        "{found:?}"
    );
}

#[test]
fn setup_says_a_problem_in_one_sentence_naming_what_to_run_and_nothing_when_fine() {
    let problem = Finding::Problem {
        problem: "claude is old".to_owned(),
        fix: "claude update".to_owned(),
    };
    assert_eq!(
        problem.sentence().as_deref(),
        Some("Claude is old; to fix it, run: claude update")
    );
    assert_eq!(Finding::Fine.sentence(), None);
    let unknown = Finding::CouldNotTell {
        what: "whether it is".to_owned(),
        why: "no home".to_owned(),
    };
    assert_eq!(
        unknown.sentence().as_deref(),
        Some("Could not tell whether it is: no home")
    );
}

// ---------------------------------------------------------------------------
// The start-at-sign-in entry
// ---------------------------------------------------------------------------

/// An OS that answers each command with what `answer` gives, and records
/// them.
struct FakeOs {
    answer: fn(&str) -> io::Result<Ran>,
    wsl: bool,
    runs: RefCell<Vec<String>>,
}

impl FakeOs {
    fn new(answer: fn(&str) -> io::Result<Ran>) -> Self {
        Self {
            answer,
            wsl: false,
            runs: RefCell::new(Vec::new()),
        }
    }
}

impl SignInSystem for FakeOs {
    fn run(&self, command: &OsCommand) -> io::Result<Ran> {
        let line = command.described();
        self.runs.borrow_mut().push(line.clone());
        (self.answer)(&line)
    }

    fn desktop_session(&self) -> io::Result<bool> {
        panic!("looking asks nobody whether they are signed in")
    }

    fn inside_wsl(&self) -> bool {
        self.wsl
    }
}

fn ran(success: bool, stdout: &str, stderr: &str) -> io::Result<Ran> {
    Ok(Ran {
        success,
        stdout: stdout.to_owned(),
        stderr: stderr.to_owned(),
    })
}

fn no_entry() -> Finding {
    Finding::Problem {
        problem: "the host has no start-at-sign-in entry, so it does not start when you sign in"
            .to_owned(),
        fix: "floti setup".to_owned(),
    }
}

#[test]
fn where_a_client_starts_the_host_there_is_no_sign_in_entry_to_find_and_nothing_is_asked() {
    let dirs = TestDirs::new();
    let os = FakeOs::new(|line| panic!("nothing is looked at, not {line}"));
    let start = HostStart::WhenNeeded {
        leftover: windows::LEFTOVER_TASK,
    };
    assert_eq!(sign_in_finding(&os, &start, &dirs.home, &dirs.data), None);
    assert!(os.runs.borrow().is_empty());

    // Where the host starts at sign-in, the entry is what is found.
    let unit = linux::user_unit(Path::new("/home/me/.local/bin/floti")).unwrap();
    let never = FakeOs::new(|line| panic!("no unit file asks nothing, not {line}"));
    assert_eq!(
        sign_in_finding(&never, &HostStart::AtSignIn(unit), &dirs.home, &dirs.data),
        Some(no_entry())
    );
}

#[test]
fn the_launch_agent_is_its_property_list_in_launch_agents_and_runs_no_command() {
    let dirs = TestDirs::new();
    let agent = macos::launch_agent(Path::new("/Users/me/.local/bin/floti")).unwrap();
    let os = FakeOs::new(|line| panic!("looking at a LaunchAgent runs nothing, not {line}"));
    assert_eq!(
        start_at_sign_in(&os, &agent, &dirs.home, &dirs.data),
        no_entry()
    );
    let plist = dirs.home.join("Library/LaunchAgents/dev.floti.host.plist");
    std::fs::create_dir_all(plist.parent().unwrap()).unwrap();
    std::fs::write(&plist, agent.file_bytes()).unwrap();
    assert_eq!(
        start_at_sign_in(&os, &agent, &dirs.home, &dirs.data),
        Finding::Fine
    );
}

#[test]
fn the_user_unit_is_its_file_enabled_by_the_users_service_manager() {
    let dirs = TestDirs::new();
    let unit = linux::user_unit(Path::new("/home/me/.local/bin/floti")).unwrap();
    // No unit file: not there, and systemd is not asked.
    let never = FakeOs::new(|line| panic!("no unit file asks nothing, not {line}"));
    assert_eq!(
        start_at_sign_in(&never, &unit, &dirs.home, &dirs.data),
        no_entry()
    );

    let file = dirs.home.join(".config/systemd/user/floti.service");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, unit.file_bytes()).unwrap();
    let enabled = FakeOs::new(|_| ran(true, "enabled\n", ""));
    assert_eq!(
        start_at_sign_in(&enabled, &unit, &dirs.home, &dirs.data),
        Finding::Fine
    );
    assert_eq!(
        *enabled.runs.borrow(),
        ["systemctl --user is-enabled floti.service"]
    );
    let disabled = FakeOs::new(|_| ran(false, "disabled\n", ""));
    assert_eq!(
        start_at_sign_in(&disabled, &unit, &dirs.home, &dirs.data),
        no_entry()
    );
    // A service manager that answers with no state: could not tell.
    let no_bus = FakeOs::new(|_| ran(false, "", "Failed to connect to bus: No medium found"));
    assert_eq!(
        start_at_sign_in(&no_bus, &unit, &dirs.home, &dirs.data),
        Finding::CouldNotTell {
            what: "whether the host starts at sign-in".to_owned(),
            why: "Failed to connect to bus: No medium found".to_owned(),
        }
    );
}

#[test]
fn in_wsl_without_a_user_manager_the_start_on_connect_record_is_what_starts_the_host() {
    let dirs = TestDirs::new();
    let unit = linux::user_unit(Path::new("/home/me/.local/bin/floti")).unwrap();
    let mut os = FakeOs::new(|line| {
        assert_eq!(line, "systemctl --user show-environment");
        ran(
            false,
            "",
            "System has not been booted with systemd as init system (PID 1).",
        )
    });
    os.wsl = true;
    let found = start_at_sign_in(&os, &unit, &dirs.home, &dirs.data);
    assert!(
        matches!(&found, Finding::Problem { fix, .. } if fix == "floti setup"),
        "{found:?}"
    );
    std::fs::create_dir_all(&dirs.data).unwrap();
    std::fs::write(dirs.data.join(START_ON_CONNECT_FILE), "on connect").unwrap();
    assert_eq!(
        start_at_sign_in(&os, &unit, &dirs.home, &dirs.data),
        Finding::Fine
    );
}

// ---------------------------------------------------------------------------
// floti on the user's PATH
// ---------------------------------------------------------------------------

/// A user `PATH` that holds `holds`, or could not be read when `None`.
struct FakePath {
    holds: Option<&'static str>,
}

impl UserPath for FakePath {
    fn has(&self, _env: &UserEnv, floti: &Path) -> Result<bool, String> {
        self.holds
            .map(|holds| floti.parent() == Some(Path::new(holds)))
            .ok_or_else(|| "the registry would not say".to_owned())
    }

    fn fix(&self, _env: &UserEnv, folder: &Path) -> String {
        format!("add {}", folder.display())
    }

    fn add(&self, _env: &UserEnv, _folder: &Path) -> Result<Added, String> {
        unreachable!("doctor only looks")
    }

    fn remove(&self, _env: &UserEnv, _folder: &Path) -> Result<bool, String> {
        unreachable!("doctor only looks")
    }
}

#[test]
fn floti_is_on_path_when_its_own_folder_is_and_the_fix_names_that_folder() {
    let env = UserEnv {
        home: None,
        vars: Default::default(),
    };
    let floti = Path::new("/home/me/.local/bin/floti");
    assert_eq!(
        floti_on_path(
            &FakePath {
                holds: Some("/home/me/.local/bin")
            },
            &env,
            floti
        ),
        Finding::Fine
    );
    assert_eq!(
        floti_on_path(&FakePath { holds: Some("/usr/bin") }, &env, floti),
        Finding::Problem {
            problem: "floti's folder, /home/me/.local/bin, is not on your PATH, so a new terminal does not find floti".to_owned(),
            fix: "add /home/me/.local/bin".to_owned(),
        }
    );
    assert_eq!(
        floti_on_path(&FakePath { holds: None }, &env, floti),
        Finding::CouldNotTell {
            what: "whether floti is on your PATH".to_owned(),
            why: "the registry would not say".to_owned(),
        }
    );
}

#[test]
fn a_cmd_auto_run_is_a_problem_only_with_an_agent_that_runs_its_hooks_through_cmd() {
    let set = || {
        Some(Ok(vec![AutoRun {
            place: r"HKEY_CURRENT_USER\Software\Microsoft\Command Processor".to_owned(),
            removal: "Remove-ItemProperty -Path 'HKCU:\\Software\\Microsoft\\Command Processor' -Name AutoRun"
                .to_owned(),
        }]))
    };
    let agents = vec!["Antigravity".to_owned()];
    let Some(Finding::Problem { problem, fix }) = auto_run_finding(&agents, set()) else {
        panic!("a problem");
    };
    assert!(problem.contains("Antigravity"), "{problem}");
    assert!(problem.contains("Command Processor"), "{problem}");
    assert!(fix.starts_with("Remove-ItemProperty"), "{fix}");

    // No agent that runs it, none set, or an OS with no cmd: nothing.
    assert_eq!(auto_run_finding(&[], set()), None);
    assert_eq!(auto_run_finding(&agents, Some(Ok(Vec::new()))), None);
    assert_eq!(auto_run_finding(&agents, None), None);
    // A registry that could not be read is could-not-tell, never a problem.
    assert!(matches!(
        auto_run_finding(&agents, Some(Err("denied".to_owned()))),
        Some(Finding::CouldNotTell { .. })
    ));
}

#[test]
fn antigravity_is_listed_with_its_version_and_its_unfinished_setup_is_a_problem_naming_agy() {
    let dirs = TestDirs::new();
    let agy = crate::testkit::FakeAntigravity::install(&dirs);
    let backend = agy.backend();
    let findings = |backend: &crate::agent::antigravity::AntigravityBackend| {
        agent_findings(
            backend,
            backend.executable().unwrap(),
            availability(backend, None),
            ShellFamily::PowerShell,
        )
    };
    assert_eq!(
        findings(&backend),
        [Finding::Listed(
            "Antigravity 1.6.0 is installed and signed in".to_owned()
        )]
    );

    // Newer than the range: listed, a problem, and it still launches.
    agy.report_version("1.7.2");
    let backend = agy.backend();
    let newer = findings(&backend);
    assert_eq!(
        newer[0],
        Finding::Listed("Antigravity 1.7.2 is installed and signed in".to_owned())
    );
    assert!(
        matches!(&newer[1], Finding::Problem { problem, .. } if problem.contains("it still launches")),
        "{newer:?}"
    );

    agy.forget_onboarding();
    let unfinished = findings(&agy.backend());
    assert!(
        unfinished.contains(&Finding::Problem {
            problem:
                "Antigravity has not finished its own setup, so it would wait on its first screen"
                    .to_owned(),
            fix: "agy".to_owned(),
        }),
        "{unfinished:?}"
    );
}
