//! `floti-fake-gui`: a program with no console, which is what a GUI app, or
//! a tool a CLI starts with its window hidden, is on Windows. It is built for
//! the `windows` subsystem, so it attaches to no console and gets none of a
//! console's events; macOS and Linux ignore the subsystem and run it as any
//! other program. The fake agent starts one for `--fake-gui-child`.
//!
//! It does nothing for `--fake-sleep=<ms>` milliseconds (ten minutes by
//! default), then exits 0, or exits 0 sooner once the test process that owns
//! it is gone, as the fake agent does (`owner.rs`).
//!
//! Where a file named as it is, with the extension `env`, stands beside it, it
//! writes there the names of the variables it has that begin with
//! `FLOTI_AGENT_` or `FLOTI_SESSION`: none, where nothing passed a session's on.
//!
//! With `--console-of=<pid>` it only says whether process `pid` has a
//! console, hidden or not, by asking Windows to attach it to that console
//! (`AttachConsole`), which only a program with no console of its own may
//! ask: it exits 0 when `pid` has one, 1 when it has none, 2, with why on
//! standard error, when that could not be told, and 3 on macOS and Linux,
//! which give no process a console
//! (`floti_host::platform::process_tree::console_of`). The tests that a host
//! Floti starts has no console ask it.

#![windows_subsystem = "windows"]

mod owner;

use std::path::PathBuf;
use std::time::Duration;

use floti_host::platform::process_tree::{Native, ProcessTree};
use floti_protocol::Knowable;

const DEFAULT_MS: u64 = 600_000;

/// The fake agent's record folder, which it hands on to its children.
const LOG_VAR: &str = "FLOTI_FAKE_AGENT_LOG";

/// Exits 0 when process `pid` has a console, 1 when it has none, 2 when
/// that could not be told, and 3 where the OS gives no process a console.
fn console_of(pid: u32) -> i32 {
    match floti_host::platform::process_tree::console_of(pid) {
        Ok(Knowable::Known(true)) => 0,
        Ok(Knowable::Known(false)) => 1,
        Ok(Knowable::Unknown) => 3,
        Err(err) => {
            eprintln!("could not tell whether process {pid} has a console: {err}");
            2
        }
    }
}

fn main() {
    if let Some(pid) = std::env::args()
        .skip(1)
        .find_map(|arg| arg.strip_prefix("--console-of=")?.parse().ok())
    {
        std::process::exit(console_of(pid));
    }
    if let Ok(told) = std::env::current_exe().map(|exe| exe.with_extension("env"))
        && told.is_file()
    {
        let names: String = std::env::vars_os()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .filter(|name| name.starts_with("FLOTI_AGENT_") || name.starts_with("FLOTI_SESSION"))
            .map(|name| format!("{name}\n"))
            .collect();
        let _ = std::fs::write(told, names);
    }
    let watched = std::env::var_os(LOG_VAR)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .filter(|folder| owner::find_owner(folder).is_some())
        // macOS's `open` hands on neither the folder nor the variables of the
        // test, but the program it opens is in the test's folders.
        .or_else(|| std::env::current_exe().ok());
    if let Some(folder) = watched {
        owner::exit_when_owner_is_gone(&folder, |pid| {
            Native.is_alive(pid) != Knowable::Known(false)
        });
    }
    let ms = std::env::args()
        .skip(1)
        .find_map(|arg| arg.strip_prefix("--fake-sleep=")?.parse().ok())
        .unwrap_or(DEFAULT_MS);
    std::thread::sleep(Duration::from_millis(ms));
}
