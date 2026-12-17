//! What `floti setup` and `floti doctor` check on the computer they run on,
//! besides the host itself, each as a [`Finding`]: nothing wrong, a problem
//! with the line that fixes it, or that it could not be told and why. "Could
//! not tell" is never reported as a problem, nor a problem as "could not
//! tell".
//!
//! - [`agent`], for every agent the host has an adapter for
//!   ([`agents_here`]; an agent other than the default is left out when it
//!   is not installed): whether it is installed and its version is in the
//!   range its backend was tested with, found the backend's own way (for
//!   Claude Code its user program folders, then `PATH`) and asked with its
//!   version command, which prints no credential. Nothing here opens or reads
//!   one. A problem's fix is the line the backend names
//!   ([`ExecutableFixes`](crate::agent::ExecutableFixes)): its installer, its
//!   update for a version older than the range, or the first tested version
//!   for one newer; outside the range it still launches, as it does in the
//!   desktop. It is asked as the backend launches it, so the check and a
//!   launch agree. Where the backend has a sign-in check, whether the agent
//!   is signed in ([`signed_in`]), by the backend's own check (for Codex its
//!   `codex login status`), whose fix is the line that signs it in. Every
//!   installed agent is listed ([`Finding::Listed`]) with its version and,
//!   where it has a check, whether it is signed in.
//! - [`start_at_sign_in`]: whether the host's start-at-sign-in entry is
//!   registered, looked at by setup's own registration code
//!   ([`is_registered`]), or, in a WSL distro whose systemd user manager does
//!   not answer, whether setup recorded that the host starts on connect.
//!   Where nothing starts the host at sign-in (Windows: a client starts it
//!   when it needs one) there is nothing to check ([`sign_in_finding`]).
//!   An installed agent whose own first-run setup is unfinished
//!   ([`AgentBackend::unfinished_setup`]) is a problem whose fix is the
//!   command that finishes it, and its sign-in is not asked.
//! - [`floti_on_path`]: whether this floti's folder is on the `PATH` the
//!   user's next terminal gets ([`UserPath`]), not only this process's.
//! - [`auto_run_finding`]: where an installed agent runs its hooks through
//!   the system's command processor in a way that runs the user's own
//!   commands first (Antigravity's `cmd /s /c`, with no `/d`), whether such
//!   a command is set (`CommandShell::system_auto_run`): anything it prints
//!   spoils every hook's answer.
//!
//! Setup checks only the agents, lists each installed one and says what to
//! run when something is wrong; doctor checks all four ([`findings_here`]). Neither starts,
//! registers, writes or changes anything to look.

use std::path::Path;

use floti_protocol::Knowable;

use crate::agent::availability::{Availability, BackendAvailability, availability};
use crate::agent::{AgentBackend, ExecutableSetup, SignIn, TestedVersions, Version, VersionCheck};
use crate::connect::START_ON_CONNECT_FILE;
use crate::platform::command_shell::{AutoRun, ShellFamily};
use crate::platform::folders::UserEnv;
use crate::platform::startup::register::{SignInSystem, is_registered, user_manager_answers};
use crate::platform::startup::{HostStart, StartupDefinition, StartupKind};
use crate::platform::user_path::UserPath;
use crate::server::agent_backends;

/// What the fix for a missing start-at-sign-in entry runs.
pub const SETUP_FIX: &str = "floti setup";

/// What one check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// Nothing wrong.
    Fine,
    /// Nothing wrong, and worth listing: a clause, such as an agent that is
    /// installed with its version.
    Listed(String),
    /// Something wrong, as a clause, and the one line that fixes it.
    Problem { problem: String, fix: String },
    /// `what` could not be told, and why.
    CouldNotTell { what: String, why: String },
}

impl Finding {
    fn could_not_tell(what: &str, why: impl Into<String>) -> Self {
        Self::CouldNotTell {
            what: what.to_owned(),
            why: why.into(),
        }
    }

    pub fn is_problem(&self) -> bool {
        matches!(self, Self::Problem { .. })
    }

    /// The finding as the one sentence setup says, or `None` when nothing is
    /// wrong.
    pub fn sentence(&self) -> Option<String> {
        match self {
            Self::Fine => None,
            Self::Listed(what) => Some(format!("{}.", capitalized(what))),
            Self::Problem { problem, fix } => {
                Some(capitalized(&format!("{problem}; to fix it, run: {fix}")))
            }
            Self::CouldNotTell { what, why } => Some(format!("Could not tell {what}: {why}")),
        }
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Whether the agent `name` names, whose executable `executable` finds, is
/// installed and, where it was tested against a range of versions (`range`),
/// in it; `shell` is the kind of shell the fix is typed in.
pub fn agent(
    name: &str,
    executable: &dyn ExecutableSetup,
    range: Option<TestedVersions>,
    shell: ShellFamily,
) -> Finding {
    asked(name, executable, range, shell).1
}

/// [`agent`]'s finding, and what the executable said its version is when it
/// is installed and answered.
fn asked(
    name: &str,
    executable: &dyn ExecutableSetup,
    range: Option<TestedVersions>,
    shell: ShellFamily,
) -> (Option<String>, Finding) {
    let fixes = executable.fixes(shell);
    let Some(path) = executable.discovered() else {
        let folders: Vec<String> = fixes
            .looked_in
            .iter()
            .map(|folder| folder.display().to_string())
            .collect();
        let where_ = if folders.is_empty() {
            "on PATH".to_owned()
        } else {
            format!("on PATH or in {}", folders.join(" or "))
        };
        return (
            None,
            Finding::Problem {
                problem: format!(
                    "{name} is not installed: there is no {} {where_}",
                    fixes.program
                ),
                fix: fixes.install,
            },
        );
    };
    // Asked as the backend launches it, so this check and a launch agree.
    let Some(said) = executable.version(None) else {
        return (
            None,
            Finding::Problem {
                problem: format!(
                    "{name} at {} did not answer `{}`",
                    path.display(),
                    executable.version_command()
                ),
                fix: fixes.install,
            },
        );
    };
    let Some(range) = range else {
        return (Some(said), Finding::Fine);
    };
    let tested = format!(
        "Floti was tested with {} up to but not including {}",
        range.min, range.below
    );
    let finding = match range.check(&said) {
        VersionCheck::Tested(_) => Finding::Fine,
        VersionCheck::Untested { version, .. } if version < range.min => Finding::Problem {
            problem: format!("{name} {version} is older than {tested}"),
            fix: fixes.update,
        },
        VersionCheck::Untested { version, .. } => Finding::Problem {
            problem: match fixes.newer {
                Some(newer) => {
                    format!(
                        "{name} {version} is newer than {tested}; it still launches, and {newer}"
                    )
                }
                None => format!("{name} {version} is newer than {tested}; it still launches"),
            },
            fix: fixes.downgrade,
        },
        VersionCheck::Unknown => Finding::could_not_tell(
            &format!("which version of {name} is installed"),
            format!(
                "{} answered `{}` with {said:?}, which names no version",
                path.display(),
                executable.version_command()
            ),
        ),
    };
    (Some(said), finding)
}

/// Whether the agent `name` names is signed in, as its own check answered
/// (`answer`), with `command` the line that signs it in: fine, a problem
/// whose fix is that line, or could not tell, with the check's reason.
pub fn signed_in(name: &str, answer: &SignIn, command: &str) -> Finding {
    match answer.signed_in {
        Knowable::Known(true) => Finding::Fine,
        Knowable::Known(false) => Finding::Problem {
            problem: format!("{name} is not signed in"),
            fix: command.to_owned(),
        },
        Knowable::Unknown => Finding::could_not_tell(
            &format!("whether {name} is signed in"),
            answer.signal.clone(),
        ),
    }
}

/// What setup and doctor say of `backend`'s agent, found by `executable`:
/// a line listing it with its version and, where it has a sign-in check,
/// whether it is signed in, once it is installed and answers its version;
/// then [`agent`]'s finding and [`signed_in`]'s, each when it is not fine.
fn agent_findings(
    backend: &dyn AgentBackend,
    executable: &dyn ExecutableSetup,
    available: BackendAvailability,
    shell: ShellFamily,
) -> Vec<Finding> {
    let name = backend.name();
    let (said, version) = asked(name, executable, backend.tested_range(), shell);
    let Some(said) = said else {
        return vec![version];
    };
    let sign_in = available.sign_in.zip(available.sign_in_command);
    let version_text = Version::find_in(&said).map_or_else(
        || format!("{name} is installed"),
        |version| format!("{name} {version} is installed"),
    );
    // Not signed in, or not known to be, is a finding of its own below.
    let listed = match sign_in.as_ref().map(|(answer, _)| &answer.signed_in) {
        Some(Knowable::Known(true)) => format!("{version_text} and signed in"),
        _ => version_text,
    };
    let mut findings = vec![Finding::Listed(listed)];
    findings.extend((version != Finding::Fine).then_some(version));
    if let Some(command) = available.setup_command {
        findings.push(Finding::Problem {
            problem: format!(
                "{name} has not finished its own setup, so it would wait on its first screen"
            ),
            fix: command,
        });
    }
    if let Some((answer, command)) = sign_in {
        let finding = signed_in(name, &answer, &command);
        findings.extend((finding != Finding::Fine).then_some(finding));
    }
    findings
}

/// What [`agent_findings`] finds of every agent the host has an adapter
/// for, in the order the host lists them, each found as the host's backend
/// finds it, for the user `env` describes. A backend with no executable to
/// find is left out. Only the first agent, the default a launch naming none
/// gets, is one Floti needs: missing, it is a problem. Any other is an agent
/// the user may add: one that is not installed is listed as not installed,
/// which fails nothing.
pub fn agents_here(env: &UserEnv, shell: ShellFamily) -> Vec<Finding> {
    if env.home.is_none() {
        return vec![Finding::could_not_tell(
            "which agents are installed",
            "there is no home folder to look for them from",
        )];
    }
    agent_backends(env)
        .iter()
        .enumerate()
        .filter_map(|(index, backend)| {
            let executable = backend.executable()?;
            let optional = index > 0;
            // The host's one answer, which a launch and a child's start read.
            let available = availability(backend.as_ref(), None);
            if optional && available.state == Availability::Missing {
                return Some(vec![Finding::Listed(format!(
                    "{} is not installed",
                    backend.name()
                ))]);
            }
            Some(agent_findings(
                backend.as_ref(),
                executable,
                available,
                shell,
            ))
        })
        .flatten()
        .collect()
}

/// What doctor finds of how the host starts, as `start` says: whether its
/// start-at-sign-in entry is there ([`start_at_sign_in`]), or `None` where
/// nothing starts it at sign-in, which leaves nothing to check and nothing
/// to say.
pub fn sign_in_finding(
    system: &dyn SignInSystem,
    start: &HostStart,
    home: &Path,
    data: &Path,
) -> Option<Finding> {
    match start {
        HostStart::AtSignIn(definition) => Some(start_at_sign_in(system, definition, home, data)),
        HostStart::WhenNeeded { .. } => None,
    }
}

/// Whether the host starts on its own: `definition` is registered through
/// `system`, for the user whose home and Floti data folder are `home` and
/// `data`; or, in a WSL distro whose systemd user manager does not answer,
/// setup recorded that the host starts when a client connects.
pub fn start_at_sign_in(
    system: &dyn SignInSystem,
    definition: &StartupDefinition,
    home: &Path,
    data: &Path,
) -> Finding {
    if definition.kind == StartupKind::SystemdUserUnit
        && system.inside_wsl()
        && !user_manager_answers(system)
    {
        let record = data.join(START_ON_CONNECT_FILE);
        return match std::fs::metadata(&record) {
            Ok(_) => Finding::Fine,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Finding::Problem {
                problem: "the host is not set to start when a client connects, and this distro runs no systemd user manager to start it".to_owned(),
                fix: SETUP_FIX.to_owned(),
            },
            Err(err) => Finding::could_not_tell(
                "whether the host starts when a client connects",
                format!("could not look at {}: {err}", record.display()),
            ),
        };
    }
    match is_registered(system, definition, home) {
        Ok(true) => Finding::Fine,
        Ok(false) => Finding::Problem {
            problem:
                "the host has no start-at-sign-in entry, so it does not start when you sign in"
                    .to_owned(),
            fix: SETUP_FIX.to_owned(),
        },
        Err(why) => Finding::could_not_tell("whether the host starts at sign-in", why),
    }
}

/// Whether `floti`'s folder is on the `PATH` the next terminal of the user
/// `env` describes gets.
pub fn floti_on_path(path: &dyn UserPath, env: &UserEnv, floti: &Path) -> Finding {
    let Some(folder) = floti
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
    else {
        return Finding::could_not_tell(
            "whether floti is on your PATH",
            format!("{} is not in a folder", floti.display()),
        );
    };
    match path.has(env, floti) {
        Ok(true) => Finding::Fine,
        Ok(false) => Finding::Problem {
            problem: format!(
                "floti's folder, {}, is not on your PATH, so a new terminal does not find floti",
                folder.display()
            ),
            fix: path.fix(env, folder),
        },
        Err(why) => Finding::could_not_tell("whether floti is on your PATH", why),
    }
}

/// What doctor says of the commands of the user's own that the system's
/// command processor runs first (`auto_run`, as
/// `CommandShell::system_auto_run` read them) for the installed agents
/// named `agents`, each of which runs its hooks there that way: a problem
/// for every one set, whose fix takes it out, since anything it prints is
/// read as every hook's answer; could not tell when they could not be read;
/// and nothing with no such agent installed, none set, or on an OS where
/// none is known of.
pub fn auto_run_finding(
    agents: &[String],
    auto_run: Option<Result<Vec<AutoRun>, String>>,
) -> Option<Finding> {
    if agents.is_empty() {
        return None;
    }
    let named = agents.join(" and ");
    match auto_run? {
        Err(why) => Some(Finding::could_not_tell(
            &format!("whether cmd runs an AutoRun command before every {named} hook"),
            why,
        )),
        Ok(set) if set.is_empty() => None,
        Ok(set) => {
            let places: Vec<&str> = set.iter().map(|each| each.place.as_str()).collect();
            let removals: Vec<&str> = set.iter().map(|each| each.removal.as_str()).collect();
            Some(Finding::Problem {
                problem: format!(
                    "cmd runs the AutoRun command set in {} before every {named} hook, since {named} starts its hooks without /d, so anything it prints spoils the hook's answer",
                    places.join(" and ")
                ),
                fix: removals.join("; "),
            })
        }
    }
}

/// The names of the installed agents, for the user `env` describes, that
/// run their hooks through the system's command processor in a way that
/// runs the user's own commands first. Found without asking them anything.
fn agents_running_auto_run(env: &UserEnv) -> Vec<String> {
    agent_backends(env)
        .iter()
        .filter(|backend| {
            backend
                .hook()
                .is_some_and(crate::agent::HookBinding::runs_auto_run_first)
        })
        .filter(|backend| {
            backend
                .executable()
                .and_then(ExecutableSetup::discovered)
                .is_some()
        })
        .map(|backend| backend.name().to_owned())
        .collect()
}

/// What doctor reports of this computer, for the user `env` describes with
/// Floti's data folder `data`, in the order it prints them: the
/// start-at-sign-in entry where the host has one, floti on `PATH`, then
/// every agent ([`agents_here`]), then the system command processor's own
/// commands where an installed agent's hooks run them ([`auto_run_finding`]).
pub fn findings_here(env: &UserEnv, data: &Path, shell: ShellFamily) -> Vec<Finding> {
    let (entry, path) = os_findings(env, data);
    let agents = agents_running_auto_run(env);
    let auto_run = if agents.is_empty() {
        None
    } else {
        auto_run_here()
    };
    entry
        .into_iter()
        .chain([path])
        .chain(agents_here(env, shell))
        .chain(auto_run_finding(&agents, auto_run))
        .collect()
}

/// The commands this OS's command processor runs first, read from the OS.
#[cfg(not(feature = "testkit"))]
fn auto_run_here() -> Option<Result<Vec<AutoRun>, String>> {
    use crate::platform::command_shell::CommandShell;
    crate::platform::command_shell::Native.system_auto_run()
}

/// In a test build of floti they are not read, as on an OS with none: a
/// test never reads this computer's registry. The finding itself is tested
/// apart.
#[cfg(feature = "testkit")]
fn auto_run_here() -> Option<Result<Vec<AutoRun>, String>> {
    None
}

/// This computer's start-at-sign-in entry, where the host has one, and
/// `PATH`, asked of the OS.
#[cfg(not(feature = "testkit"))]
fn os_findings(env: &UserEnv, data: &Path) -> (Option<Finding>, Finding) {
    use crate::platform::startup::register::NativeSystem;
    use crate::platform::startup::{self, HostStartup};
    use crate::platform::user_path;

    let floti = match std::env::current_exe() {
        Ok(floti) => floti,
        Err(err) => {
            let why = format!("could not tell where this floti is: {err}");
            return (
                Some(Finding::could_not_tell(
                    "whether the host starts at sign-in",
                    why.clone(),
                )),
                Finding::could_not_tell("whether floti is on your PATH", why),
            );
        }
    };
    let entry = match (startup::Native.host_start(&floti), env.require_home()) {
        (Ok(start), Ok(home)) => sign_in_finding(&NativeSystem, &start, home, data),
        (Err(err), _) | (_, Err(err)) => Some(Finding::could_not_tell(
            "whether the host starts at sign-in",
            err.to_string(),
        )),
    };
    (entry, floti_on_path(&user_path::Native, env, &floti))
}

/// In a test build of floti, which the crate's tests run as a program,
/// neither is asked: a test never reads this computer's sign-in entries or
/// the user's `PATH`. The checks themselves are tested against a fake OS.
#[cfg(feature = "testkit")]
fn os_findings(_env: &UserEnv, _data: &Path) -> (Option<Finding>, Finding) {
    let why = TEST_BUILD_LOOKS_AT_NOTHING;
    (
        Some(Finding::could_not_tell(
            "whether the host starts at sign-in",
            why,
        )),
        Finding::could_not_tell("whether floti is on your PATH", why),
    )
}

/// Why a test build of floti says it could not tell either.
#[cfg(feature = "testkit")]
pub const TEST_BUILD_LOOKS_AT_NOTHING: &str =
    "a test build of floti does not look at this computer's sign-in entries or PATH";

#[cfg(test)]
mod tests;
