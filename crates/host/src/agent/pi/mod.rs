//! Pi (`pi`), as Floti binds to it, from the proof recorded against Pi 1.8.0.
//!
//! Pi has no hooks file, no permission modes and no judge of its own: what it
//! has is extensions. Floti gives a launch one of its own ([`extension`]),
//! which puts every tool call to `floti hook pi` ([`hook`]) and does what it
//! answers, by the launch's rules and Floti's mode table.

pub mod extension;
pub mod hook;
