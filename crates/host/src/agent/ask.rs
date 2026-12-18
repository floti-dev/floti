//! Running one of an agent's own commands (Codex's `--version` or
//! `debug models`, Antigravity's `models` or `login --status`, Claude Code's
//! `stop <job>`) with no window and reading
//! what it printed, within a bound.
//!
//! An agent CLI may wait on the network, on a sandbox it sets up or on
//! anything else, and a process it starts can outlive it with its output
//! still open. So an ask is started as the root of a tree of its own,
//! answers only once the program has exited and its output has closed, and
//! past its bound ends the whole tree and answers that it timed out. The
//! output is read on threads of their own, and a pipe that something outside
//! the tree still holds once the tree is ended is left to them: the ask
//! never waits on it past a short grace.

use std::ffi::OsString;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::platform::launcher::{self, ProgramLauncher};
use crate::platform::process_tree::{self, Ending, ProcessTree};

/// How long one ask may take before its tree is ended.
pub const ASK_WITHIN: Duration = Duration::from_secs(10);

/// How long an ask whose tree was ended, or whose program has exited, waits
/// for its output to close before it answers without the rest.
const OUTPUT_GRACE: Duration = Duration::from_secs(2);

/// How often the ask looks whether the program has exited.
const POLL: Duration = Duration::from_millis(10);

/// What the program printed and how it exited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub succeeded: bool,
    /// The exit code, where the program exited with one (not ended by a
    /// signal).
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// How an ask ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// The program exited and this is what it printed.
    Answered(Answer),
    /// The program did not exit within the bound, and its tree was ended.
    TimedOut,
    /// The program could not be started.
    NotStarted,
}

impl Asked {
    /// The answer, when there is one.
    pub fn answer(self) -> Option<Answer> {
        match self {
            Self::Answered(answer) => Some(answer),
            Self::TimedOut | Self::NotStarted => None,
        }
    }
}

/// Runs `executable` with `args` and `env` as the OS has to start it (an npm
/// shim as Node on its script), with nothing on its input and no window, and
/// answers once it has exited, or [`Asked::TimedOut`] with its tree ended
/// once `within` has passed.
pub fn ask(
    executable: &OsString,
    args: &[OsString],
    env: &[(OsString, OsString)],
    within: Duration,
) -> Asked {
    let program = launcher::Native.resolve(executable, args);
    let mut command = Command::new(&program.program);
    command
        .args(&program.args)
        .envs(env.iter().map(|(name, value)| (name, value)))
        .envs(program.env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    launcher::Native.windowless(&mut command);
    process_tree::Native.prepare_root(&mut command);
    let Ok(mut child) = command.spawn() else {
        return Asked::NotStarted;
    };
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < within => std::thread::sleep(POLL),
            // Past the bound, or the OS lost track of it: either way it is
            // not waited on further.
            Ok(None) | Err(_) => break None,
        }
    };
    let Some(status) = status else {
        let _ = process_tree::Native.end_tree(child.id(), Ending::Forced);
        let _ = child.wait();
        return Asked::TimedOut;
    };
    // The program has exited; something it started may still hold its output.
    let deadline = Instant::now() + OUTPUT_GRACE;
    let stdout = stdout.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    let stderr = stderr.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    let (Ok(stdout), Ok(stderr)) = (stdout, stderr) else {
        let _ = process_tree::Native.end_tree(child.id(), Ending::Forced);
        return Asked::TimedOut;
    };
    Asked::Answered(Answer {
        succeeded: status.success(),
        code: status.code(),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

/// Reads `pipe` to its end on a thread of its own, and sends what it read.
fn drain(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (sent, received) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = sent.send(bytes);
    });
    received
}
