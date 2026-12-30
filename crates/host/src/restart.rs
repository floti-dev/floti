//! `floti restart`: restarts Floti on the computer it is typed on, which is
//! the host and, where it is open, the desktop app, while every session and
//! plain terminal runs on in the session keeper.
//!
//! It is the last part of `floti update` with nothing to fetch: it holds the
//! same run file ([`RunLock`]), so the two never run at once and the desktop is
//! asked to quit the way an update asks it, and the host starts again in its
//! own place ([`HostStopReason::Relaunch`]), on the floti installed now, which
//! may be newer than the one that ran.
//!
//! - With no host running it starts one, as this OS starts it, and opens no
//!   desktop.
//! - A keeper that speaks another link version than this floti's ends with
//!   what it holds once the host has restarted. The command names the sessions
//!   and terminals that would end and asks first. Where nobody can be asked (a
//!   script, an agent) it answers with the names, changes nothing and exits
//!   [`WOULD_END_EXIT`]; `--end-sessions` goes on.
//! - A desktop that does not quit, or whose host cannot ask it to, stays open:
//!   it connects again by itself.
//! - The desktop that quit for it is opened again, also where the host did not
//!   come back.
//!
//! An agent restarts Floti by the same command, or by `desktop_restart`, which
//! runs it apart from the host with [`FOR_SESSION`]. Who restarted Floti is
//! left in the data folder ([`By`]) for the host that starts, which tells the
//! user's window ([`take_by`]).
//!
//! It never guesses which host it reaches: [`belongs`] refuses where the
//! folders this process resolves are not those of the host that asked, or of
//! the session it is run in.
//!
//! [`HostStopReason::Relaunch`]: floti_protocol::channels::host::HostStopReason::Relaunch

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use floti_protocol::Knowable;
use floti_protocol::message::RestartState;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::agent_cli::TOKEN_VAR;
use crate::keeper::keeper_link_version;
use crate::platform::folders::UserEnv;
use crate::platform::launcher::{self, ProgramLauncher};
use crate::platform::process_table::ProcessRow;
use crate::platform::process_tree::{self, ENDS_WITH_THIS_PROCESS, Outliving, ProcessTree};
use crate::session::LAUNCH_DIR_ENV;
use crate::sha256::hex_digest;
use crate::update::run_file::{self, Look, RunLock};
use crate::update::{APP_POLL, UpdateError};

/// The command, as an agent's allow rule names it.
pub(crate) const RESTART_COMMAND: &str = "floti restart";

/// Goes on where sessions would end.
pub const END_SESSIONS: &str = "--end-sessions";
/// Only says what a restart would end, for `desktop_restart`.
pub const ASK: &str = "--ask";
/// The number of the session whose agent called `desktop_restart`.
pub const FOR_SESSION: &str = "--for-session";
/// The data folder of the host to restart: any other is refused.
pub const OF: &str = "--of";
/// Started by a `floti restart` that would end with the sessions.
pub const APART: &str = "--apart";

/// The exit status where sessions would end and nobody could be asked.
pub const WOULD_END_EXIT: u8 = 4;

/// Who restarted Floti, in the data folder, for the host that starts.
const BY_FILE: &str = "restarted-by.json";

/// How long the desktop app is waited for once it is asked to quit.
const QUIT_WITHIN: Duration = Duration::from_secs(60);

/// How long a restart nobody waits for holds off, so that the answer of the
/// tool call that started it, or the line of the command that did, is out
/// before the host goes.
const ANSWER_LEAD: Duration = Duration::from_secs(1);

/// What follows `floti restart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub end_sessions: bool,
    pub ask: bool,
    pub for_session: Option<i64>,
    pub of: Option<PathBuf>,
    pub apart: bool,
}

impl Options {
    /// Nobody waits for it, and it runs outside the session keeper.
    fn on_its_own(&self) -> bool {
        self.apart || self.for_session.is_some()
    }
}

pub fn parse(args: &[String]) -> Option<Options> {
    let mut options = Options::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            END_SESSIONS => options.end_sessions = true,
            ASK => options.ask = true,
            APART => options.apart = true,
            FOR_SESSION => options.for_session = Some(args.next()?.parse().ok()?),
            OF => {
                options.of = Some(PathBuf::from(
                    args.next().filter(|folder| !folder.is_empty())?,
                ));
            }
            _ => return None,
        }
    }
    Some(options)
}

/// Who asked for a restart, as [`BY_FILE`] keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum By {
    /// The agent of the session with this number, by its tool.
    Session(i64),
    /// The agent of the session whose agent tools' token has this SHA-256, by
    /// the command in its shell.
    Token(String),
}

fn by(options: &Options, env: &UserEnv) -> Option<By> {
    options.for_session.map(By::Session).or_else(|| {
        let token = env.var(TOKEN_VAR)?.to_str()?;
        Some(By::Token(hex_digest(token.as_bytes())))
    })
}

/// Who restarted the host that is starting on `data`, once: the file is gone
/// after it.
pub(crate) fn take_by(data: &Path) -> Option<By> {
    let file = data.join(BY_FILE);
    let kept = std::fs::read(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    serde_json::from_slice(&kept).ok()
}

/// Checks that `data`, the data folder this process resolves, is that of the
/// host `options` names, and of the session this process runs in.
pub fn belongs(options: &Options, env: &UserEnv, data: &Path) -> Result<(), String> {
    let whole = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mine = whole(data);
    if options.of.as_deref().is_some_and(|of| whole(of) != mine) {
        return Err(format!(
            "this floti's data folder is {}, not that of the host that asked, so nothing was restarted.",
            data.display()
        ));
    }
    // A host that names its folder may itself have been started in a session.
    let launch = env
        .var(LAUNCH_DIR_ENV)
        .filter(|_| options.of.is_none())
        .map(PathBuf::from);
    if launch.is_some_and(|launch| !whole(&launch).starts_with(&mine)) {
        return Err(format!(
            "this session belongs to another Floti host than the one on {}, so nothing was restarted.",
            data.display()
        ));
    }
    Ok(())
}

/// Restarts Floti for the agent of session `session` of the host on `data`,
/// which runs this in the `floti` it starts everything with: asks it first
/// what would end, then starts the restart apart from the host and answers
/// while the host still runs. What the agent reads: that Floti is restarting,
/// or why it is not. Blocking.
pub(crate) fn for_agent(
    floti: &Path,
    data: &Path,
    session: i64,
    end_sessions: bool,
) -> Result<String, String> {
    let of = data.to_string_lossy();
    let end: &[&str] = if end_sessions { &[END_SESSIONS] } else { &[] };
    let not_run = |err: std::io::Error| format!("Floti could not run {}: {err}.", floti.display());
    let mut command = std::process::Command::new(floti);
    command
        .args(["restart", ASK, OF, &of])
        .args(end)
        .stdin(std::process::Stdio::null());
    launcher::Native.windowless(&mut command);
    let asked = command.output().map_err(not_run)?;
    let line = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    match asked.status.code() {
        Some(0) => {}
        Some(code) if code == i32::from(WOULD_END_EXIT) => {
            return Err(format!(
                "{}\nNothing was restarted. To restart anyway, pass endSessions: true.",
                line(&asked.stdout)
            ));
        }
        _ => return Err(line(&asked.stderr)),
    }
    let session = session.to_string();
    let args = ["restart", FOR_SESSION, &session, OF, &of];
    let started = process_tree::Native
        .start_apart(floti, &[&args, end].concat())
        .map_err(not_run)?;
    match started {
        Outliving::InJob {
            ends_with_job: true,
        } => Err(format!(
            "Floti could not restart: {ENDS_WITH_THIS_PROCESS}."
        )),
        _ => Ok(RESTARTING.to_owned()),
    }
}

/// What `desktop_restart` answers once the restart is under way.
const RESTARTING: &str = "Floti is restarting. Your session goes on. Its Floti tools stop answering for a few seconds, then work again.";

/// Whether process `pid` runs in something the session keeper on `data` holds,
/// by the processes above it in `rows`.
pub fn in_the_keeper(rows: &[ProcessRow], pid: u32, data: &Path) -> bool {
    let data = data.to_string_lossy();
    let mut at = pid;
    // No process is its own ancestor, so a chain is no longer than the table.
    for _ in 0..rows.len() {
        let Some(row) = rows.iter().find(|row| row.pid == at) else {
            return false;
        };
        let keeper = row.pid != pid
            && row
                .command_line
                .as_deref()
                .is_some_and(|line| line.contains(" keeper ") && line.contains(&*data));
        if keeper {
            return true;
        }
        at = row.parent_pid;
    }
    false
}

/// What `host:stop` for a relaunch found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// The host has stopped, and starts again.
    Relaunching,
    /// No host ran any more.
    NoHost,
}

/// What a restart does outside its own process.
pub trait World {
    /// What the running host says of a restart, or `None` with none running.
    fn ask(&mut self) -> Result<Option<RestartState>, String>;
    /// What each running session and plain terminal is called.
    fn held(&mut self, host: &RestartState) -> Result<Vec<String>, String>;
    /// The user's yes or no to `question`, or `None` with nobody to ask.
    fn confirm(&mut self, question: &str) -> Option<bool>;
    /// Whether this process ends with the session keeper.
    fn in_keeper(&mut self) -> bool;
    /// Runs the restart in a process that does not end with the keeper.
    fn hand_over(&mut self) -> Result<(), String>;
    /// The variables the desktop app installed here runs with, where it runs.
    fn desktop(&mut self) -> Option<Vec<(String, String)>>;
    /// Has the host follow the run file, by which it asks the desktop to quit.
    fn follow(&mut self, host: &RestartState) -> Result<(), String>;
    fn open_desktop(&mut self, display: &[(String, String)]) -> Result<(), String>;
    /// Asks the host to start again in its place, and answers once it has
    /// stopped serving.
    fn relaunch(&mut self, host: &RestartState) -> Result<Stopped, String>;
    /// Starts a host where none runs.
    fn start(&mut self) -> Result<(), String>;
    /// What the host that comes up says of itself, or why none answered.
    fn back(&mut self) -> Result<RestartState, String>;
    fn is_alive(&self, pid: u32) -> Knowable<bool>;
    fn pause(&mut self, wait: Duration);
}

/// Restarts Floti on `data` as `options` say and answers the exit status:
/// 0 when done, or when the user said no, [`WOULD_END_EXIT`], or 1 with why on
/// standard error.
pub fn run(
    options: &Options,
    env: &UserEnv,
    data: &Path,
    world: &mut dyn World,
    out: &mut dyn Write,
) -> u8 {
    let mut restart = Restart {
        options,
        by: by(options, env),
        data,
        world,
        out,
    };
    match restart.run() {
        Ok(status) => status,
        Err(why) => {
            eprintln!("floti restart: {why}");
            1
        }
    }
}

struct Restart<'a> {
    options: &'a Options,
    by: Option<By>,
    data: &'a Path,
    world: &'a mut dyn World,
    out: &'a mut dyn Write,
}

impl Restart<'_> {
    fn run(&mut self) -> Result<u8, String> {
        let Some(host) = self.world.ask()? else {
            if !self.options.ask {
                self.world.start()?;
                let now = self.world.back()?;
                self.say(&format!(
                    "No Floti host was running, so one was started: version {}.",
                    now.host_version
                ));
            }
            return Ok(0);
        };
        let held = if host.keeper_link == keeper_link_version(self.data) {
            Vec::new()
        } else {
            self.world.held(&host)?
        };
        if self.options.ask {
            self.no_update_runs()?;
            if held.is_empty() || self.options.end_sessions {
                return Ok(0);
            }
            self.say(&would_end(&held));
            return Ok(WOULD_END_EXIT);
        }
        if !held.is_empty() {
            if !self.options.end_sessions {
                self.say(&would_end(&held));
                match self.world.confirm("Restart Floti? [y/N] ") {
                    Some(true) => {}
                    Some(false) => {
                        self.say("Nothing was restarted.");
                        return Ok(0);
                    }
                    None => {
                        self.say(&format!(
                            "Nothing was restarted. To restart anyway: {RESTART_COMMAND} {END_SESSIONS}"
                        ));
                        return Ok(WOULD_END_EXIT);
                    }
                }
            }
            if !self.options.on_its_own() && self.world.in_keeper() {
                self.no_update_runs()?;
                self.world.hand_over()?;
                self.say("Floti is restarting. This terminal ends with it.");
                return Ok(0);
            }
        }
        if self.options.on_its_own() {
            self.world.pause(ANSWER_LEAD);
        }
        self.restart(&host)?;
        Ok(0)
    }

    /// Restarts the running `host`, and the desktop app where it is open.
    fn restart(&mut self, host: &RestartState) -> Result<(), String> {
        let mut lock = {
            let world = &*self.world;
            RunLock::take(self.data, std::process::id(), "Restarting Floti.", &|pid| {
                world.is_alive(pid)
            })
        }
        .map_err(|err| match err {
            UpdateError::AlreadyRunning { pid } => updating(pid),
            other => other.to_string(),
        })?;
        let desktop = self.world.desktop();
        if desktop.is_some() {
            self.quit_desktop(&mut lock, host);
        }
        self.step(&mut lock, "Restarting Floti host.", false);
        let back = self.relaunched(host);
        match &back {
            Ok(now) => lock.end(
                Timestamp::now(),
                Ok(&format!("Restarted Floti {}.", now.host_version)),
            ),
            Err(_) => {
                let _ = std::fs::remove_file(self.data.join(BY_FILE));
                drop(lock);
            }
        }
        // Looked at again: one that quit after the wait for it was over is
        // opened too, and one that stayed open is not opened twice.
        if let Some(display) = desktop.filter(|_| self.world.desktop().is_none()) {
            self.say("Opening Floti desktop again.");
            if let Err(why) = self.world.open_desktop(&display) {
                self.say(&format!("Floti desktop could not be opened: {why}."));
            }
        }
        let now = back?;
        self.say(&if now.host_version == host.host_version {
            format!("Floti restarted. Version {} is running.", now.host_version)
        } else {
            format!(
                "Floti restarted. Version {} is running, where {} was.",
                now.host_version, host.host_version
            )
        });
        Ok(())
    }

    /// Asks the desktop app to quit and waits until it has. One that stays
    /// open is said to, and is no reason to stop.
    fn quit_desktop(&mut self, lock: &mut RunLock, host: &RestartState) {
        // The host reads this in the run file when it is asked to follow it.
        self.step(lock, "Waiting for Floti desktop to quit.", true);
        if let Err(why) = self.world.follow(host) {
            self.say(&format!("Floti desktop stays open ({why})."));
            return;
        }
        let mut waited = Duration::ZERO;
        while self.world.desktop().is_some() {
            if waited >= QUIT_WITHIN {
                self.say("Floti desktop did not quit, so it stays open.");
                return;
            }
            self.world.pause(APP_POLL);
            waited += APP_POLL;
        }
    }

    fn relaunched(&mut self, host: &RestartState) -> Result<RestartState, String> {
        if let Some(by) = &self.by {
            // Who it was is only for the toast: the restart goes on without.
            let _ = std::fs::write(
                self.data.join(BY_FILE),
                serde_json::to_vec(by).unwrap_or_default(),
            );
        }
        if self.world.relaunch(host)? == Stopped::NoHost {
            self.world.start()?;
        }
        self.world.back()
    }

    /// Refuses while `floti update`, or another restart, holds the run file.
    fn no_update_runs(&self) -> Result<(), String> {
        match run_file::look(self.data) {
            Look::Running(run) if self.world.is_alive(run.pid) != Knowable::Known(false) => {
                Err(updating(run.pid))
            }
            _ => Ok(()),
        }
    }

    fn step(&mut self, lock: &mut RunLock, line: &str, waiting_for_app: bool) {
        lock.step(line, waiting_for_app);
        self.say(line);
    }

    fn say(&mut self, line: &str) {
        let _ = writeln!(self.out, "{line}").and_then(|()| self.out.flush());
    }
}

fn updating(pid: u32) -> String {
    format!(
        "Floti is being updated or restarted already (process {pid}). Try again once that is done."
    )
}

fn would_end(held: &[String]) -> String {
    format!(
        "Restarting Floti ends what runs in it now:\n  {}\nFloti offers the sessions back afterwards.",
        held.join("\n  ")
    )
}

#[cfg(test)]
mod tests;
