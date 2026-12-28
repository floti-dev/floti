//! `floti shown-command <program> [<arg>...]`: runs a program in the plain
//! terminal the host opened for it, and keeps that terminal open while there
//! is something to read. A terminal closes as its program ends, so one that
//! failed waits for Enter with what it said still on the screen.

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::process::Command;

/// The subcommand. A person never types it, so `floti --help` leaves it out.
pub const SUBCOMMAND: &str = "shown-command";

/// Runs it with the terminal as its own, and answers its exit code.
pub fn run(program: &OsString, args: &[OsString]) -> u8 {
    let code = match Command::new(program).args(args).status() {
        Ok(status) if status.success() => return 0,
        Ok(status) => status.code().and_then(|code| u8::try_from(code).ok()),
        Err(err) => {
            println!("{} did not start: {err}", program.to_string_lossy());
            None
        }
    };
    print!("\nPress Enter to close.");
    let _ = std::io::stdout().flush();
    let _ = std::io::stdin().lock().read_line(&mut String::new());
    code.unwrap_or(1)
}
