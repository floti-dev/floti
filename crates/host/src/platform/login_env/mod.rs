//! The environment a terminal app's new window gets: what the user's login
//! shell makes of the environment it starts with, for every session and
//! plain terminal the host starts or resumes.
//!
//! A process the OS starts at sign-in, or an app opened from the Finder, has
//! the bare environment launchd or systemd gives it. A login shell adds the
//! rest: on macOS `/etc/zprofile` runs `path_helper`, which puts
//! `/usr/local/bin` and the rest of `/etc/paths` on `PATH`, and the user's
//! own startup files add Homebrew, version managers and the like. A session
//! started with the bare one finds none of the programs those put on `PATH`.
//!
//! - Windows: a new process's environment is the one the OS keeps for the
//!   user, so there is nothing to add ([`LoginShell::command`] answers
//!   `None`).
//! - macOS and Linux: `$SHELL -l -i -c` runs this floti's `login-env`
//!   subcommand ([`print`]), which writes its environment between two
//!   markers, NUL-separated, so a value may hold any character but NUL and
//!   whatever a startup file prints around it is left out ([`parse`]). The
//!   shell starts with nothing on its standard input or error and no
//!   terminal, as the root of a tree of its own
//!   ([`ProcessTree::prepare_root`]), in the home folder.
//!
//! [`LoginEnv::read`] reads it once, on threads of its own, and a launch
//! waits for it ([`LoginEnv::wait`]) only while it is being read, never past
//! [`BOUND`] from the start: then the shell's tree is ended. A shell that
//! fails, hangs, prints nothing or is not set leaves sessions with the
//! process's own environment, and the reason is logged once.

#[cfg(unix)]
mod unix;
#[cfg(target_os = "windows")]
mod windows;

pub mod posix;

#[cfg(test)]
mod tests;

#[cfg(unix)]
pub use unix::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::process_tree::{self, Ending, ProcessTree};

/// How long the login shell has, from the start of the read, to print its
/// environment.
pub const BOUND: Duration = Duration::from_secs(10);

/// The subcommand of `floti` the login shell runs to print its environment.
pub const SUBCOMMAND: &str = "login-env";

/// Set in a host's environment, it reads no login shell, where the host was
/// built for tests: the testkit sets it for every host it starts, so no test
/// runs the system's startup files, and the login shell's own tests take it
/// away.
pub const TEST_OFF_VAR: &str = "FLOTI_TEST_NO_LOGIN_ENV";

/// What starts every marker; the rest is random for each read.
const MARKER_PREFIX: &str = "floti-login-env-";

/// Variables, in the order they were read.
pub type Vars = Vec<(OsString, OsString)>;

/// One OS's way to learn a login shell's environment.
pub trait LoginShell {
    /// The command that prints the environment of the login shell the user
    /// `inherited` describes, through `floti`, between two `marker`s; `None`
    /// where there is nothing to add to a session's environment, and why not
    /// when it cannot be built (no `$SHELL`, say).
    fn command(
        &self,
        inherited: &[(OsString, OsString)],
        floti: &Path,
        marker: &str,
    ) -> Option<Result<Command, String>>;

    /// `name` as the bytes the OS keeps it as.
    fn bytes(&self, name: &OsStr) -> Vec<u8>;

    /// `bytes` as the OS keeps a name or value.
    fn os_string(&self, bytes: Vec<u8>) -> OsString;

    /// Whether this OS reads a login shell at all: whether
    /// [`LoginShell::command`] ever answers `Some`.
    fn reads_login_shell(&self) -> bool;
}

/// A marker no startup file prints: [`MARKER_PREFIX`] and 16 random hex
/// digits.
pub fn new_marker() -> String {
    let mut bytes = [0u8; 8];
    // The marker only has to be one no startup file prints; a clock-derived
    // one would do where the OS gives no random bytes.
    if getrandom::fill(&mut bytes).is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        bytes = (nanos as u64 ^ u64::from(std::process::id())).to_le_bytes();
    }
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{MARKER_PREFIX}{digits}")
}

/// What `floti login-env <marker>` writes: `marker`, each variable of
/// `vars` as `NUL name=value`, then `NUL marker`.
pub fn write_env(
    marker: &str,
    vars: impl IntoIterator<Item = (OsString, OsString)>,
    out: &mut impl Write,
) -> io::Result<()> {
    out.write_all(marker.as_bytes())?;
    for (name, value) in vars {
        out.write_all(b"\0")?;
        out.write_all(&Native.bytes(&name))?;
        out.write_all(b"=")?;
        out.write_all(&Native.bytes(&value))?;
    }
    out.write_all(b"\0")?;
    out.write_all(marker.as_bytes())?;
    out.flush()
}

/// `floti login-env <marker>`: this process's environment, as
/// [`write_env`] writes it, on standard output. A marker that is not one
/// [`new_marker`] makes prints nothing and fails.
pub fn print(marker: &str) -> u8 {
    if !is_marker(marker) {
        return 2;
    }
    let mut out = io::stdout().lock();
    match write_env(marker, std::env::vars_os(), &mut out) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

fn is_marker(marker: &str) -> bool {
    marker
        .strip_prefix(MARKER_PREFIX)
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The variables `output` holds between its first two `marker`s, each name
/// and value as bytes, or `None` until both markers have arrived. Anything
/// before the first marker or after the second is a startup file's, and
/// left out, as is an entry with no name or no `=`.
pub fn parse(output: &[u8], marker: &str) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
    let marker = marker.as_bytes();
    let start = find(output, marker)? + marker.len();
    let length = find(&output[start..], marker)?;
    let entries = output[start..start + length]
        .split(|&byte| byte == 0)
        .filter_map(|entry| {
            let equals = entry.iter().position(|&byte| byte == b'=')?;
            (equals > 0).then(|| (entry[..equals].to_vec(), entry[equals + 1..].to_vec()))
        })
        .collect();
    Some(entries)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The login shell's environment, being read or read.
#[derive(Clone)]
pub struct LoginEnv {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    settled: Condvar,
    /// Ends the tree of the shell given up on.
    end: Box<dyn Fn(u32) + Send + Sync>,
    /// Says why the environment could not be read, once.
    report: Box<dyn Fn(&str) + Send + Sync>,
}

enum State {
    /// Being read, by the shell with this process id once it has started.
    Reading { shell: Option<u32> },
    /// Read: the variables, or `None` when sessions keep their own.
    Settled(Option<Arc<Vars>>),
}

impl LoginEnv {
    /// Nothing to add: every session keeps the environment it inherits.
    pub fn nothing() -> Self {
        Self::settled_with(None)
    }

    /// The variables `vars`, read already.
    pub fn of(vars: Vars) -> Self {
        Self::settled_with(Some(Arc::new(vars)))
    }

    fn settled_with(vars: Option<Arc<Vars>>) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::Settled(vars)),
                settled: Condvar::new(),
                end: Box::new(|_| {}),
                report: Box::new(|_| {}),
            }),
        }
    }

    /// Starts reading the login shell's environment of the user `inherited`
    /// describes, through `floti` (this program, or `None` when it could
    /// not be found), in the background, given up after [`BOUND`]. Why it
    /// could not be read goes to `report`, once.
    pub fn read(
        floti: Option<&Path>,
        inherited: &[(OsString, OsString)],
        report: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        let marker = new_marker();
        let command = match floti {
            Some(floti) => Native.command(inherited, floti, &marker),
            None if Native.reads_login_shell() => {
                Some(Err("the floti program could not be found".to_owned()))
            }
            None => None,
        };
        let Some(command) = command else {
            return Self::nothing();
        };
        Self::start(
            move |env| command.and_then(|command| run(command, &marker, env)),
            |env| env.give_up_after(BOUND),
            |shell| {
                let _ = process_tree::Native.end_tree(shell, Ending::Forced);
            },
            report,
        )
    }

    /// Reads through `read` on a thread of its own, and runs `expire` on
    /// another, which gives up ([`LoginEnv::give_up`]) when the bound has
    /// passed. A shell given up on is ended through `end`.
    fn start(
        read: impl FnOnce(&LoginEnv) -> Result<Vars, String> + Send + 'static,
        expire: impl FnOnce(&LoginEnv) + Send + 'static,
        end: impl Fn(u32) + Send + Sync + 'static,
        report: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        let env = Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::Reading { shell: None }),
                settled: Condvar::new(),
                end: Box::new(end),
                report: Box::new(report),
            }),
        };
        let timer = env.clone();
        if let Err(err) = std::thread::Builder::new()
            .name("login shell bound".to_owned())
            .spawn(move || expire(&timer))
        {
            env.give_up(&format!("its bound could not be kept: {err}"));
            return env;
        }
        let reader = env.clone();
        if let Err(err) = std::thread::Builder::new()
            .name("login shell environment".to_owned())
            .spawn(move || {
                let read = read(&reader);
                reader.finish(read);
            })
        {
            env.give_up(&format!("it could not be read: {err}"));
        }
        env
    }

    /// The login shell's variables once they have been read, waiting while
    /// they are being read; `None` when sessions keep their own.
    pub fn wait(&self) -> Option<Arc<Vars>> {
        let mut state = self.lock();
        loop {
            match &*state {
                State::Settled(vars) => return vars.clone(),
                State::Reading { .. } => {
                    state = self
                        .shared
                        .settled
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
    }

    /// The shell `shell` has started. `false` when the read was given up
    /// already, and the caller ends it.
    fn started(&self, shell: u32) -> bool {
        match &mut *self.lock() {
            State::Reading { shell: running } => {
                *running = Some(shell);
                true
            }
            State::Settled(_) => false,
        }
    }

    /// The read ended with `read`, unless it was given up on already.
    fn finish(&self, read: Result<Vars, String>) {
        match read {
            Ok(vars) => self.settle(Some(Arc::new(vars)), None, false),
            Err(why) => self.settle(None, Some(&why), false),
        }
    }

    /// Gives the read up, for `why`, unless it has ended: sessions keep
    /// their own environment and the shell's tree is ended.
    fn give_up(&self, why: &str) {
        self.settle(None, Some(why), true);
    }

    /// Waits until the read has ended or `bound` has passed, then gives it
    /// up if it has not ended.
    fn give_up_after(&self, bound: Duration) {
        let state = self.lock();
        let (state, _) = self
            .shared
            .settled
            .wait_timeout_while(state, bound, |state| matches!(state, State::Reading { .. }))
            .unwrap_or_else(PoisonError::into_inner);
        drop(state);
        self.give_up(&format!(
            "the login shell did not finish within {} s",
            bound.as_secs()
        ));
    }

    /// Settles on `vars` while it is being read, reporting `why` and, with
    /// `end`, ending the shell's tree first, so a launch that waited finds
    /// both done.
    fn settle(&self, vars: Option<Arc<Vars>>, why: Option<&str>, end: bool) {
        let mut state = self.lock();
        let State::Reading { shell } = &*state else {
            return;
        };
        if let Some(why) = why {
            (self.shared.report)(why);
        }
        if let (true, Some(shell)) = (end, *shell) {
            (self.shared.end)(shell);
        }
        *state = State::Settled(vars);
        drop(state);
        self.shared.settled.notify_all();
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.shared
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Runs `command`, the login shell, and reads what it prints until both
/// markers have arrived or it closes its output.
fn run(mut command: Command, marker: &str, env: &LoginEnv) -> Result<Vars, String> {
    process_tree::Native.prepare_root(&mut command);
    let mut child = command
        .spawn()
        .map_err(|err| format!("the login shell could not be started: {err}"))?;
    if !env.started(child.id()) {
        let _ = process_tree::Native.end_tree(child.id(), Ending::Forced);
        let _ = child.wait();
        return Err("it was given up on".to_owned());
    }
    let Some(mut out) = child.stdout.take() else {
        let _ = child.wait();
        return Err("the login shell's output could not be read".to_owned());
    };
    let mut seen = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut parsed = None;
    let mut failed = None;
    // Read until both markers have arrived, not to the end: a program a
    // startup file left running can hold the output open after the shell
    // has gone.
    while parsed.is_none() {
        match out.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                seen.extend_from_slice(&chunk[..read]);
                parsed = parse(&seen, marker);
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) => {
                failed = Some(err);
                break;
            }
        }
    }
    drop(out);
    let status = child.wait();
    match (parsed, failed) {
        (Some(entries), _) => Ok(entries
            .into_iter()
            .map(|(name, value)| (Native.os_string(name), Native.os_string(value)))
            .collect()),
        (None, Some(err)) => Err(format!("the login shell's output could not be read: {err}")),
        (None, None) => Err(match status {
            Ok(status) => format!("the login shell printed no environment ({status})"),
            Err(err) => format!("the login shell printed no environment: {err}"),
        }),
    }
}
