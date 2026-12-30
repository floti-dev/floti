//! Voice typing: what is said to a client, written down on this computer.
//!
//! - [`pieces`]: what it needs, which this build of Floti names.
//! - [`download`]: how that comes onto the disk, once it is turned on.
//! - `adpcm`: the sound of a phone, made as large again as the engine takes it.
//! - [`engine`]: the program with the speech model in it.
//! - [`talks`]: who talks now, and which text the engine is at.
//! - [`service`]: whether it is on, and how it stands.
//! - [`cleanup`]: what was said turned into what was meant, by a language model
//!   that is turned on by itself.
//!
//! No sound and no text is written to a disk or a log. They are in memory
//! only, from the connection they come on to the one they go back on.

mod adpcm;
pub mod cleanup;
pub mod download;
pub mod engine;
pub mod pieces;
pub mod service;
pub mod talks;

pub use pieces::{Piece, SpeechFrom};
