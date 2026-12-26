//! What the host shares of its sessions' servers: `shares:state` and
//! `shares:ask`.
//!
//! While its `sharePages` setting is on, a host gives each web page a
//! running session serves an address on the user's tailnet, until it is told
//! to stop. Another server is listed and not shared until the user or its
//! session's agent asks for it. A debugger's port is never shared.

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
    /// lasts until it is asked for again or the session ends.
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
}
