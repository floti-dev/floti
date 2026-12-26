//! The terminals the phone draws itself. What a program writes goes from the
//! connection into a screen kept here and never through JavaScript, and the
//! app's own view reads that screen.
//!
//! - `engine`: one screen, with the lines that scrolled off it counted.
//! - `screens`: a terminal: the screen its views show, and the next one while
//!   the host sends it.
//! - `feed`: a stream's bytes, into its terminal.
//! - `held`: the terminals in memory, which outlive their views and streams.
//! - `frame`: a window of rows, as a view reads it.
//! - `strip`: what a full-screen program has shown of the text it scrolls.
//! - `scroll`: moves that with the finger, and has the program keep ahead.
//! - `select`: what a finger selects of the text, and the links in it.
//! - `place`: where a line went when the lines were numbered anew.
//! - [`view`]: what a view holds, and its C interface.
//! - `android`: that, as the Android view calls it.
//!
//! No terminal's output is written to the phone. A terminal answers what a
//! program asks of it only while the host says that this is the one to.

#[cfg(target_os = "android")]
mod android;
mod engine;
mod feed;
mod frame;
mod held;
mod place;
mod screens;
mod scroll;
mod select;
mod strip;
pub mod view;

pub use feed::{TerminalListener, TerminalStream};
pub use held::{
    TerminalKey, TerminalKind, TerminalModes, TerminalWheel, terminal_held, terminal_modes,
    terminals_let_go,
};

pub(crate) use feed::Opening;
