//! What a session takes behind a `/`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::HostSessionKey;
use crate::channel::Catalogue;

pub(super) fn declare(catalogue: &mut Catalogue) {
    catalogue.request::<SessionCommands>();
}

request_channel! {
    /// The commands a session takes, best first: those its user types most,
    /// by how often and how lately, then those built into its agent, then
    /// the rest of its command and skill files, A to Z. One its user cannot
    /// call is not there. Fails with a sentence for a session that is not
    /// known and for a program with no commands Floti knows. Added in 4.21.
    SessionCommands = "session:commands", HostSessionKey => Vec<SessionCommand>
}

/// A command or a skill of a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionCommand {
    /// What is typed for it, without the slash.
    pub name: String,
    /// Other names it is typed by, with the same effect. None is another
    /// command's name.
    pub aliases: Vec<String>,
    pub description: Option<String>,
    /// Whether what it does is seen or answered only in the session's
    /// terminal, such as a picker.
    pub opens_screen: bool,
}
