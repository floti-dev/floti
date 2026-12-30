//! Sessions: each one a program in a pty, launched through its agent backend,
//! with its screen kept by an off-screen terminal so a client attaching late
//! draws it as it is. The host keeps the screen and reads nothing in it.
//! The one thing it reads in the output stream is OSC 7501, the status a
//! program reports about itself, and it passes those bytes on untouched.
//!
//! - [`SessionHost`] starts sessions and holds the running ones. A session
//!   outlives its clients: it ends when its program exits or the host ends
//!   it.
//! - [`Session`] is one of them: clients attach to it, type into it and
//!   resize it, and it takes the size of the client that asked for it, or
//!   else of the one that typed last (`sizes`).
//! - [`Screen`] is the kept screen, and [`Screen::redraw`] the bytes that
//!   draw it again.
//! - A terminal's place in its output, and the end of it kept for a client that
//!   was away, are its `track`.
//! - [`session_env`] is the environment every session gets.
//! - [`SessionLedger`] is where a session's row is written, on spawn and
//!   when it ends.
//! - [`ProgramStatus`] reads a session's output for its program's OSC 7501
//!   reports and keeps the latest, as the program sent it.
//! - [`ActivityTracker`] joins the host's sessions to their backends' own
//!   records, or else their programs' reports, for what each is doing and
//!   every live session on the machine.
//! - [`Terminals`] are plain terminals: a shell in a folder, run the same way
//!   with no row, from the shells [`detect_shells`] finds.
//! - [`describe`] says, in words, what one session may be told about the
//!   others, and has no field for anything of a conversation.
//! - [`title`] is what a session's agent may call it: one line, at most
//!   [`TITLE_MAX`] characters.

mod activity;
pub mod describe;
pub(crate) mod env;
mod ledger;
mod live;
mod person;
mod redraw;
mod report;
mod screen;
mod shells;
mod sizes;
mod terminals;
pub mod title;
mod track;
mod turn_signs;

#[cfg(test)]
pub(crate) mod tests;

pub use activity::{ActivityPass, ActivityTracker, HostedView, activity_of_report};
pub use env::{
    LAUNCH_DIR_ENV, SESSION_ENV, STRIPPED_ENV, TERMINAL_ENV, leave_session, session_env,
};
pub use ledger::{
    NewSessionRow, ParentLink, SessionId, SessionLedger, SessionOrigin, allow_starts, extra_starts,
    remote_control_name,
};
pub use live::{
    Attaching, Attachment, ClientId, GRACE, LAST_LINES, Over, Session, SessionExit, SessionHost,
    SessionOutput, StartSession, Touched, View,
};
pub use report::{
    BlockedKind, Heard, MAX_MESSAGE_CHARS, ProgramStatus, ReportState, ReportedStatus, StatusReport,
};
pub use screen::{SCROLLBACK_LINES, Screen, TermSize};
pub use shells::{check_shell, detect_shells, find_shell, shell_args};
pub use terminals::{Described, ShownCommand, TerminalExit, Terminals};
pub use title::{TITLE_MAX, session_title};
pub(crate) use track::position_step;
pub use turn_signs::{TurnSigns, at_rest, epoch_ms};
