//! What the host shares of its sessions' servers: `shares:state` and
//! `shares:ask`.
//!
//! While its `sharePages` setting is on, a host gives each web page a
//! running session serves an address on the user's tailnet, until it is told
//! to stop. Another server is listed and not shared until the user or its
//! session's agent asks for it. Either can also make a server a public link,
//! which opens for anybody on the internet. Nothing is made public by itself,
//! and a debugger's port is never shared.
//!
//! The state also has the links of the artifacts the host keeps, which
//! `artifacts:share` makes and stops.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::channel::Catalogue;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .event::<SharesStateChanged>()
        .request::<SharesAsk>();
}

event_channel! {
    /// What the host shares now, whole on every change.
    SharesStateChanged = "shares:state", state SharesState
}

request_channel! {
    /// Shares a session's port, whatever it serves, or stops. Refused while
    /// `sharePages` is off, for a port the session does not listen on and
    /// for a debugger's. What was asked lasts as long as the server; a stop
    /// lasts until it is asked for again or the session ends. `public` (4.29)
    /// says which of a server's two links is meant.
    SharesAsk = "shares:ask", SharesAskRequest => ()
}

/// What a host shares, and whether it can.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SharesState {
    /// Whether the setting is on.
    pub on: bool,
    /// Why the host can share nothing, as one sentence, or null.
    pub problem: Option<String>,
    /// Each server it shares or could, by source. Empty with the setting off
    /// or a problem.
    pub shares: Vec<Share>,
    /// Each artifact that is shared, by its id. With the setting off, each one
    /// that is shared again once it is on, its links `failed`. Absent when there
    /// is none, and from a host before protocol 4.32.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<ArtifactShare>>", optional)]
    pub artifacts: Vec<ArtifactShare>,
}

/// The links one artifact is shared by. Each is null when it has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactShare {
    pub artifact: String,
    /// For the user's tailnet.
    pub tailnet: Option<ArtifactShareLink>,
    /// For anybody on the internet who has it.
    pub public: Option<ArtifactShareLink>,
}

/// A link to an artifact's newest version. It stays until it is stopped, and
/// opens nothing while the host cannot share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactShareLink {
    /// `shared`, `starting`, `failed` while it is not up and is tried again, or
    /// `private` where a public one was asked for and could not be made: that
    /// one is no link, and says why.
    pub phase: SharePhase,
    /// Where it opens, while it is shared; null otherwise.
    pub address: Option<String>,
    /// Who asked for it.
    pub asked_by: ShareAsker,
    /// Why it is not up, as one sentence, or null when there is no more to
    /// say.
    pub problem: Option<String>,
    /// The page where the user can allow public links, when they are not.
    pub allow_at: Option<String>,
    /// Whether it is so new that it may not open yet, as a public one is for
    /// up to a minute.
    pub settling: bool,
}

/// One thing the host shares, or could.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    pub source: ShareSource,
    pub scope: ShareScope,
    pub phase: SharePhase,
    /// Where it opens, while it is shared; null otherwise.
    pub address: Option<String>,
    /// Who asked for it, or null when it was shared by itself, or not at all.
    pub asked_by: Option<ShareAsker>,
    /// Its public link, beside the one on the tailnet: null while nobody has
    /// asked for one, and absent from a host before protocol 4.29, which
    /// makes none.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub public: Option<PublicLink>,
}

/// A link that opens a server for anybody on the internet who has it. It is
/// only ever asked for, and once ended it is not made again by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PublicLink {
    /// `starting`, `shared`, or why it ended or never was: `failed`,
    /// `refused` or `debugger`.
    pub phase: SharePhase,
    /// Where it opens, while it is shared; null otherwise.
    pub address: Option<String>,
    /// Who asked for it.
    pub asked_by: ShareAsker,
    /// Why it failed, as one sentence, or null when there is no more to say.
    pub problem: Option<String>,
    /// The page where the user can allow public links, when they are not.
    pub allow_at: Option<String>,
    /// Whether it is so new that it may not open yet: its name takes up to a
    /// minute to be known everywhere.
    pub settling: bool,
}

/// Who asked for a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ShareAsker {
    /// The user, from a client.
    User,
    /// An agent, by its tool.
    Agent,
}

/// What is shared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ShareSource {
    /// A port a running session's own process tree listens on.
    SessionPort {
        /// The session's row id.
        #[ts(type = "number")]
        session: u64,
        port: u16,
    },
}

/// Who can open a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ShareScope {
    /// Every device on the user's tailnet that the tailnet's rules let.
    Tailnet,
}

/// How far a share is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum SharePhase {
    /// It answers with no web page, so it is not shared unless asked for.
    Private,
    /// It is a page the user or an agent stopped sharing.
    Stopped,
    /// It is a debugger's, and never shared: whoever reaches one runs code as
    /// the user.
    Debugger,
    /// It is a server that refuses to be opened under this computer's name.
    Refused,
    /// It is being shared.
    Starting,
    /// It opens at its address.
    Shared,
    /// It could not be shared; the host tries again.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SharesAskRequest {
    /// The session's row id.
    #[ts(type = "number")]
    pub session: u64,
    pub port: u16,
    /// Whether to share it, or to stop.
    pub share: bool,
    /// Whether its public link is meant, or the one on the tailnet. Absent,
    /// as from a client before protocol 4.29, a share is on the tailnet and a
    /// stop ends both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub public: Option<bool>,
}
