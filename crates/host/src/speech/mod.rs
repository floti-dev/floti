//! Voice typing: what is said to a client, written down on this computer.
//!
//! - [`pieces`]: what it needs, which this build of Floti names.
//! - [`crate::downloads`]: how that comes onto the disk, once it is turned on.
//! - `adpcm`: the sound of a phone, made as large again as the engine takes it.
//! - [`engine`]: the program with the models in it.
//! - [`talks`]: who talks now, and which text the engine is at.
//! - [`samples`]: the dictations a user has kept, by a folder they made.
//! - [`service`]: whether it is on, and how it stands.
//! - `earlier`: what an earlier Floti left on the disk.
//! - `sets`: a folder of its own for each set of files.
//! - `packed`: the folders with the models laid out for this computer.
//!
//! No sound and no text is written to a disk or a log, but by [`samples`], which
//! has none to write unless the user made the folder for it. They are in memory
//! only, from the connection they come on to the one they go back on.

mod adpcm;
mod earlier;
pub mod engine;
mod packed;
pub mod pieces;
pub mod samples;
pub mod service;
mod sets;
pub mod talks;

pub use pieces::{Piece, SpeechFrom};
