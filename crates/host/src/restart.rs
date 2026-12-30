//! `floti restart`: restarts Floti on the computer it is typed on, which is
//! the host and, where it is open, the desktop app, while every session and
//! plain terminal runs on in the session keeper.
//!
//! It is the last part of `floti update` with nothing to fetch: it holds the
//! same lock and run file ([`RunLock`]) from its first look at the host until
//! the desktop is open again, so the two never run at once and the desktop is
//! asked to quit the way an update asks it, and the host starts again in its
//! own place ([`HostStopReason::Relaunch`]), on the floti installed now, which
//! may be newer than the one that ran.
//!
//! - With no host running it starts one, as this OS starts it, and opens no
//!   desktop.
//! - A keeper the next host cannot take back ends with what it holds: one that
//!   speaks another link version than this floti's, whether its host runs or
//!   left it by a crash, and one that runs within the host. The command names
//!   the sessions and terminals that would end, and says so where it cannot
//!   tell, and asks first. Where nobody can be asked (a script, an agent) it
//!   answers with the names, changes nothing and exits [`WOULD_END_EXIT`];
//!   `--end-sessions` goes on.
//! - It looks again right before the host goes. Where something would end that
//!   nobody agreed to, it opens the desktop again and restarts nothing.
//! - A desktop with text that is not saved, one that does not quit, and one
//!   whose host cannot ask it to stay open: they connect again by themselves.
//! - The desktop that quit for it is opened again, also where the host did not
//!   come back.
//!
//! Where its own process would end with what it restarts, the restart runs
//! apart ([`APART`]): the one that starts it holds the lock until its answer is
//! out, and the restart waits for the lock. An agent restarts Floti by the same
//! command, or by `desktop_restart`, for which the host starts one apart
//! ([`for_agent`]). Who restarted Floti is left in the data folder ([`By`]) for
//! the host that starts, which tells the user's window ([`take_by`]): by the
//! host for a tool, by the token of the session it runs in for the command.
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
use crate::keeper::{self, Left, keeper_link_version};
use crate::platform::folders::{Folders, UserEnv};
use crate::platform::launcher::{self, ProgramLauncher};
use crate::platform::process_table::ProcessRow;
use crate::platform::process_tree::{self, ProcessTree};
use crate::session::LAUNCH_DIR_ENV;
use crate::sha256::hex_digest;
use crate::store;
use crate::update::run_file::RunLock;
use crate::update::{APP_POLL, UpdateError};

/// The command, as an agent's allow rule names it.
pub(crate) const RESTART_COMMAND: &str = "floti restart";

/// Goes on where sessions would end.
pub const END_SESSIONS: &str = "--end-sessions";
/// Only says what a restart would end, for `desktop_restart`.
pub const ASK: &str = "--ask";
/// The keys ([`Ends::key`]) of what the user agreed to end, with commas.
pub const AGREED: &str = "--agreed";
/// The data folder of the host to restart: any other is refused.
pub const OF: &str = "--of";
/// Started by a `floti restart` that would end with the sessions, or by the
/// host for `desktop_restart`, once that has let go of the lock.
pub const APART: &str = "--apart";

/// The exit status where sessions would end and nobody could be asked.
pub const WOULD_END_EXIT: u8 = 4;

/// Who restarted Floti, in the data folder, for the host that starts.
const BY_FILE: &str = "restarted-by.json";

/// How long the desktop app is waited for once it is asked to quit.
const QUIT_WITHIN: Duration = Duration::from_secs(60);

/// How long a restart apart waits for the one that started it to let go of
/// the lock, and how often it looks.
const LET_GO_WITHIN: Duration = Duration::from_secs(30);
const LET_GO_LOOK: Duration = Duration::from_millis(100);

/// How long the host that starts is waited for, and how often it is looked
/// for: it takes the keeper and its sessions back before it answers.
const BACK_WITHIN: Duration = Duration::from_secs(60);
const BACK_LOOK: Duration = Duration::from_millis(200);

/// What follows `floti restart`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub end_sessions: bool,
    pub ask: bool,
    pub agreed: Vec<String>,
    pub of: Option<PathBuf>,
    pub apart: bool,
}

/// Something a restart would end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ends {
    /// Which it is: `s` or `t` and the number of a session or plain terminal,
    /// or [`Ends::CANNOT_TELL`].
    pub key: String,
    /// What the user is told it is.
    pub name: String,
}

impl Ends {
    const CANNOT_TELL: &str = "unknown";

    pub fn session(id: impl std::fmt::Display, name: String) -> Self {
        Self {
            key: format!("s{id}"),
            name,
        }
    }

    pub fn terminal(id: u64, folder: &str) -> Self {
        Self {
            key: format!("t{id}"),
            name: format!("Terminal in {folder}"),
        }
    }

    /// What may run and could not be told, said as `name`.
    pub fn cannot_tell(name: impl Into<String>) -> Self {
        Self {
            key: Self::CANNOT_TELL.to_owned(),
            name: name.into(),
        }
    }
}

/// What the user agreed to end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Agreed {
    /// Whatever it is.
    All,
    /// What these keys name.
    Only(Vec<String>),
}

impl Agreed {
    fn of(options: &Options) -> Self {
        if options.end_sessions {
            Self::All
        } else {
            Self::Only(options.agreed.clone())
        }
    }

    /// Who said yes to `ends`. A yes to what could not be told is one to
    /// anything.
    fn to(ends: &[Ends]) -> Self {
        if ends.iter().any(|end| end.key == Ends::CANNOT_TELL) {
            Self::All
        } else {
            Self::Only(ends.iter().map(|end| end.key.clone()).collect())
        }
    }

    fn covers(&self, ends: &[Ends]) -> bool {
        match self {
            Self::All => true,
            Self::Only(keys) => ends.iter().all(|end| keys.contains(&end.key)),
        }
    }

    /// As a restart apart is given it.
    fn args(&self) -> Vec<String> {
        match self {
            Self::All => vec![END_SESSIONS.to_owned()],
            Self::Only(keys) if keys.is_empty() => Vec::new(),
            Self::Only(keys) => vec![AGREED.to_owned(), keys.join(",")],
        }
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
            AGREED => {
                options.agreed = args.next()?.split(',').map(str::to_owned).collect();
            }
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

fn by(env: &UserEnv) -> Option<By> {
    let token = env.var(TOKEN_VAR)?.to_str()?;
    Some(By::Token(hex_digest(token.as_bytes())))
}

/// Leaves `by` in `data` for the host that starts, or that it was nobody's
/// agent. It is only for the toast: a restart goes on without.
fn leave_by(data: &Path, by: Option<&By>) {
    let file = data.join(BY_FILE);
    let _ = match by {
        Some(by) => std::fs::write(file, serde_json::to_vec(by).unwrap_or_default()),
        None => std::fs::remove_file(file),
    };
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
/// while the host still runs. What the agent reads, and the lock, which the
/// restart waits for: to be dropped once the agent has its answer. Or why
/// Floti does not restart. Blocking.
pub(crate) fn for_agent(
    floti: &Path,
    data: &Path,
    session: i64,
    end_sessions: bool,
) -> Result<(String, RunLock), String> {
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
    let lock = RunLock::take(data, std::process::id(), RESTARTING_LINE, &|pid| {
        process_tree::Native.is_alive(pid)
    })
    .map_err(refused)?;
    leave_by(data, Some(&By::Session(session)));
    let args = [&["restart", APART, OF, &of], end].concat();
    if let Err(err) = process_tree::Native.start_lasting(floti, &args) {
        leave_by(data, None);
        return Err(not_run(err));
    }
    Ok((RESTARTING.to_owned(), lock))
}

/// The arguments of the restart that runs apart for a `floti restart` on
/// `data` whose user agreed to `agreed`.
pub fn apart_args(data: &Path, agreed: &Agreed) -> Vec<String> {
    let mut args = ["restart", APART, OF].map(str::to_owned).to_vec();
    args.push(data.to_string_lossy().into_owned());
    args.extend(agreed.args());
    args
}

/// What `desktop_restart` answers once the restart is under way.
const RESTARTING: &str = "Floti is restarting. Your session goes on. Its Floti tools stop answering for a few seconds, then work again.";

/// What the run file says from the first look at the host.
const RESTARTING_LINE: &str = "Restarting Floti.";

/// Whether process `pid` runs in something the session keeper on `data` holds,
/// by the processes above it in `rows`.
pub fn in_the_keeper(rows: &[ProcessRow], pid: u32, data: &Path) -> bool {
    let mut at = pid;
    // No process is its own ancestor, so a chain is no longer than the table.
    for _ in 0..rows.len() {
        let Some(row) = rows.iter().find(|row| row.pid == at) else {
            return false;
        };
        if row.pid != pid && is_keeper_of(row, data) {
            return true;
        }
        at = row.parent_pid;
    }
    false
}

/// Whether `row` is the session keeper of the host on `data`. The folder is one
/// word of its command line, in quotes or between spaces, so another folder
/// that starts the same is not taken for it.
fn is_keeper_of(row: &ProcessRow, data: &Path) -> bool {
    let data = data.to_string_lossy();
    row.command_line.as_deref().is_some_and(|line| {
        [format!(" keeper \"{data}\" "), format!(" keeper {data} ")]
            .iter()
            .any(|named| line.contains(named.as_str()))
    })
}

/// What starting a host on `folders`, on which none runs, would end: what a
/// session keeper holds that the last host left when it crashed, and that the
/// next cannot take back. `rows` are the processes, for a keeper that does not
/// answer.
pub fn left_by_a_crash(folders: &Folders, rows: crate::Result<Vec<ProcessRow>>) -> Vec<Ends> {
    match keeper::left_keeper(folders) {
        Left::Ours => Vec::new(),
        Left::Other { version } => {
            let mut ends = left_running(&folders.data);
            ends.push(Ends::cannot_tell(format!(
                "Anything else that floti {version} left running"
            )));
            ends
        }
        Left::None => match rows {
            Ok(rows) if rows.iter().any(|row| is_keeper_of(row, &folders.data)) => {
                vec![Ends::cannot_tell(
                    "What the last host left running, whose session keeper does not answer",
                )]
            }
            Ok(_) => Vec::new(),
            Err(err) => vec![Ends::cannot_tell(format!(
                "What the last host may have left running ({err})"
            ))],
        },
    }
}

/// The sessions the store in `data` says run, or none where it cannot be read:
/// a floti of another version may have written it.
fn left_running(data: &Path) -> Vec<Ends> {
    let read = || -> Option<Vec<Ends>> {
        let store = store::reader(&data.join(store::DB_FILE)).ok()?;
        let mut rows = store
            .prepare(
                "SELECT id, coalesce(nullif(label, ''), nullif(title, ''), name)
                 FROM sessions WHERE status = 'running' ORDER BY id",
            )
            .ok()?;
        let named = rows
            .query_map([], |row| {
                Ok(Ends::session(row.get::<_, i64>(0)?, row.get(1)?))
            })
            .ok()?;
        named.collect::<Result<_, _>>().ok()
    };
    read().unwrap_or_default()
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
    /// Each running session and plain terminal of `host`.
    fn held(&mut self, host: &RestartState) -> Result<Vec<Ends>, String>;
    /// What starting a host would end while none runs ([`left_by_a_crash`]).
    fn left(&mut self) -> Vec<Ends>;
    /// The user's yes or no to `question`, or `None` with nobody to ask.
    fn confirm(&mut self, question: &str) -> Option<bool>;
    /// Whether this process ends with the session keeper.
    fn in_keeper(&mut self) -> bool;
    /// Runs the restart in a process that does not end with the keeper, which
    /// may end what the user agreed to.
    fn hand_over(&mut self, agreed: &Agreed) -> Result<(), String>;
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
    /// The folder the host's log is in.
    fn logs(&self) -> &Path;
    fn is_alive(&self, pid: u32) -> Knowable<bool>;
    /// How long this has run: what a wait is measured by.
    fn now(&self) -> Duration;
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
        by: by(env),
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

/// How the host was restarted.
enum Went {
    Back(RestartState),
    /// Something would have ended that nobody agreed to.
    GaveUp,
}

impl Restart<'_> {
    fn run(&mut self) -> Result<u8, String> {
        let went = match self.take() {
            Ok(mut lock) => self.locked(&mut lock),
            Err(why) if self.options.apart => Err(why),
            // The file may be that of the restart that holds the lock.
            Err(why) => return Err(why),
        };
        if !self.options.ask && !matches!(went, Ok(0)) {
            leave_by(self.data, None);
        }
        went
    }

    /// The lock, which a restart apart waits for: the one that started it
    /// lets go once its answer is out.
    fn take(&mut self) -> Result<RunLock, String> {
        let mut waited = Duration::ZERO;
        loop {
            if self.options.apart {
                // Taking the lock would make the folder again.
                self.folder_is_there()?;
            }
            let taken = {
                let world = &*self.world;
                RunLock::take(self.data, std::process::id(), RESTARTING_LINE, &|pid| {
                    world.is_alive(pid)
                })
            };
            match taken {
                Err(UpdateError::AlreadyRunning { .. })
                    if self.options.apart && waited < LET_GO_WITHIN =>
                {
                    self.world.pause(LET_GO_LOOK);
                    waited += LET_GO_LOOK;
                }
                taken => return taken.map_err(refused),
            }
        }
    }

    fn locked(&mut self, lock: &mut RunLock) -> Result<u8, String> {
        let (host, ends) = self.look()?;
        let mut agreed = Agreed::of(self.options);
        let covered = agreed.covers(&ends);
        if self.options.ask {
            if covered {
                return Ok(0);
            }
            self.say(&would_end(&ends));
            return Ok(WOULD_END_EXIT);
        }
        if !covered {
            self.say(&would_end(&ends));
            match self.world.confirm("Restart Floti? [y/N] ") {
                Some(true) => agreed = Agreed::to(&ends),
                Some(false) => {
                    self.say(NOTHING_RESTARTED);
                    return Ok(0);
                }
                None => {
                    self.say(&format!(
                        "{NOTHING_RESTARTED} To restart anyway: {RESTART_COMMAND} {END_SESSIONS}"
                    ));
                    return Ok(WOULD_END_EXIT);
                }
            }
        }
        if !ends.is_empty() && !self.options.apart && self.world.in_keeper() {
            leave_by(self.data, self.by.as_ref());
            self.world.hand_over(&agreed)?;
            self.say("Floti is restarting. This terminal ends with it.");
            return Ok(0);
        }
        self.restart(lock, host.as_ref(), &agreed)
    }

    /// The running host, if one runs, and what would end if it were restarted
    /// or one started now.
    fn look(&mut self) -> Result<(Option<RestartState>, Vec<Ends>), String> {
        let Some(host) = self.world.ask()? else {
            return Ok((None, self.world.left()));
        };
        let kept = host.keeper_link.is_some() && host.keeper_link == keeper_link_version(self.data);
        let ends = if kept {
            Vec::new()
        } else {
            self.world.held(&host).unwrap_or_else(|why| {
                vec![Ends::cannot_tell(format!(
                    "What runs in it, which it did not say ({why})"
                ))]
            })
        };
        Ok((Some(host), ends))
    }

    /// Restarts the `host` that ran at the first look, and the desktop app
    /// where it is open, or starts one where none ran.
    fn restart(
        &mut self,
        lock: &mut RunLock,
        host: Option<&RestartState>,
        agreed: &Agreed,
    ) -> Result<u8, String> {
        let desktop = host.and_then(|_| self.world.desktop());
        if let (Some(_), Some(host)) = (&desktop, host) {
            self.quit_desktop(lock, host);
        }
        let went = self.host_again(lock, agreed);
        match &went {
            Ok(Went::Back(now)) => lock.end(
                Timestamp::now(),
                Ok(&format!("Restarted Floti {}.", now.host_version)),
            ),
            _ => lock.leave(),
        }
        // Looked at again: one that quit after the wait for it was over is
        // opened too, and one that stayed open is not opened twice.
        if let Some(display) = desktop.filter(|_| self.world.desktop().is_none()) {
            self.say("Opening Floti desktop again.");
            if let Err(why) = self.world.open_desktop(&display) {
                self.say(&format!("Floti desktop could not be opened: {why}."));
            }
        }
        let now = match went? {
            Went::Back(now) => now.host_version,
            Went::GaveUp => return Ok(WOULD_END_EXIT),
        };
        self.say(&match host.map(|host| &host.host_version) {
            None => format!("No Floti host was running, so one was started: version {now}."),
            Some(was) if *was == now => format!("Floti restarted. Version {now} is running."),
            Some(was) => {
                format!("Floti restarted. Version {now} is running, where {was} was.")
            }
        });
        Ok(0)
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
            if lock.app_stays() {
                self.say("Floti desktop has text that is not saved, so it stays open.");
                return;
            }
            if waited >= QUIT_WITHIN {
                self.say("Floti desktop did not quit, so it stays open.");
                return;
            }
            self.world.pause(APP_POLL);
            waited += APP_POLL;
        }
    }

    /// Restarts the host that runs now, or starts one, unless something would
    /// end that `agreed` does not cover: sessions start while a question is
    /// open and while the desktop quits.
    fn host_again(&mut self, lock: &mut RunLock, agreed: &Agreed) -> Result<Went, String> {
        self.folder_is_there()?;
        let (host, ends) = self.look()?;
        if !agreed.covers(&ends) {
            self.say(&would_end(&ends));
            self.say(NOTHING_RESTARTED);
            return Ok(Went::GaveUp);
        }
        if !self.options.apart {
            leave_by(self.data, self.by.as_ref());
        }
        let relaunched = match &host {
            Some(host) => {
                self.step(lock, "Restarting Floti host.", false);
                self.world.relaunch(host)? == Stopped::Relaunching
            }
            None => false,
        };
        if !relaunched {
            self.world.start()?;
        }
        self.back().map(Went::Back)
    }

    /// What the host that comes up says of itself, or why none answered.
    fn back(&mut self) -> Result<RestartState, String> {
        let deadline = self.world.now() + BACK_WITHIN;
        loop {
            self.folder_is_there()?;
            let why = match self.world.ask() {
                Ok(Some(state)) => return Ok(state),
                Ok(None) => "nothing answers".to_owned(),
                Err(why) => why,
            };
            if self.world.now() >= deadline {
                return Err(format!(
                    "Floti host did not come back within {BACK_WITHIN:?}: {why}. Its log is in {}.",
                    self.world.logs().display()
                ));
            }
            self.world.pause(BACK_LOOK);
        }
    }

    /// An error once the data folder is gone, as after an uninstall: no host
    /// runs on it again, and none is to be started on it.
    fn folder_is_there(&self) -> Result<(), String> {
        if self.data.is_dir() {
            Ok(())
        } else {
            Err(format!(
                "Floti's data folder {} is gone.",
                self.data.display()
            ))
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

const NOTHING_RESTARTED: &str = "Nothing was restarted.";

/// Why a restart that could not take the lock does nothing, as a sentence.
fn refused(err: UpdateError) -> String {
    match err {
        UpdateError::AlreadyRunning { .. } => format!("{err}. Try again once that is done."),
        other => other.to_string(),
    }
}

fn would_end(ends: &[Ends]) -> String {
    let names: Vec<&str> = ends.iter().map(|end| end.name.as_str()).collect();
    format!(
        "Restarting Floti ends what runs in it now:\n  {}\nFloti offers the sessions back afterwards.",
        names.join("\n  ")
    )
}

#[cfg(test)]
mod tests;
