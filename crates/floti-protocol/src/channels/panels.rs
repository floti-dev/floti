//! The panels and groups a host keeps: `panels:*` and `groups:*`. Added in
//! 4.31.
//!
//! A panel is a file, a web address, a terminal or another session that was
//! opened beside a session or in a group. Every device shows the same ones:
//! the host keeps which there are, whose they are and which are kept, and
//! where each stands on screen is each device's own.
//!
//! What a session has of itself is not listed here, and a client reads it
//! where it is: the sessions and commands it started are those whose
//! `parentId` names it, and its artifacts are those whose `thread` is its own.
//!
//! A session is named by its `thread` (`SessionRecord.thread`), which stays
//! the same through a crash, a resume and a cleared conversation. A host
//! before 4.31 has none of this, and a client keeps the panels on the device.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::backend::BackendId;
use crate::channel::Catalogue;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .event::<PanelsList>()
        .request::<PanelsAdd>()
        .request::<PanelsKeep>()
        .request::<PanelsRemove>()
        .request::<PanelsOrder>()
        .event::<GroupsList>()
        .request::<GroupsAdd>()
        .request::<GroupsRename>()
        .request::<GroupsRemove>()
        .request::<GroupsOrder>();
}

event_channel! {
    /// The panels of every group and of every session that runs, whole on
    /// every change. An owner that is not in it is not spoken for, and a
    /// client leaves what it shows of that one as it is: a session that ended
    /// is out of the list, and back in it with its panels once it is resumed.
    PanelsList = "panels:list", state KeptPanels
}

request_channel! {
    /// Adds a panel to a session or group, last. One that shows the same
    /// thing there already is answered as it is, and is kept from now on when
    /// this one is to be; it takes no other's place then. Fails with a
    /// sentence for a session or group the host does not know, a session put
    /// in itself, an address that is not a web page's, a path that is not
    /// whole, a terminal that does not run, and past `PANELS_PER_OWNER_MAX`.
    PanelsAdd = "panels:add", PanelAddRequest => KeptPanel
}

request_channel! {
    /// Keeps a panel, so that nothing opened later takes its place. Fails
    /// with a sentence when there is no such panel.
    PanelsKeep = "panels:keep", PanelRequest => ()
}

request_channel! {
    /// Takes a panel away on every device. It ends nothing: not the terminal
    /// or session it shows, and the file stays. One that is gone already is
    /// done.
    PanelsRemove = "panels:remove", PanelRequest => ()
}

request_channel! {
    /// Puts an owner's panels in an order. Those it does not name follow in
    /// the order they had, and an id that is not the owner's is passed over.
    PanelsOrder = "panels:order", PanelOrderRequest => ()
}

event_channel! {
    /// Every group, in the person's order, whole on every change. The
    /// sessions in one are its panels of kind `session`.
    GroupsList = "groups:list", state KeptGroups
}

request_channel! {
    /// Makes a group, last, with the sessions given in it. Fails with a
    /// sentence for a name that is empty or too long, a session the host does
    /// not know, and past `GROUPS_MAX`.
    GroupsAdd = "groups:add", GroupAddRequest => KeptGroup
}

request_channel! {
    /// Names a group. Fails with a sentence for a name that is empty or too
    /// long and when there is no such group.
    GroupsRename = "groups:rename", GroupRenameRequest => ()
}

request_channel! {
    /// Removes a group with its panels. It ends no session and no terminal.
    /// One that is gone already is done.
    GroupsRemove = "groups:remove", GroupRequest => ()
}

request_channel! {
    /// Puts the groups in an order. Those it does not name follow in the
    /// order they had, and an id that is no group's is passed over.
    GroupsOrder = "groups:order", GroupOrderRequest => ()
}

/// The most panels one session or group has.
pub const PANELS_PER_OWNER_MAX: usize = 200;

/// The most groups a host has.
pub const GROUPS_MAX: usize = 200;

/// The most characters in a group's name.
pub const GROUP_NAME_MAX: usize = 60;

/// The session or group a panel belongs to.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PanelOwner {
    /// A session, by its `thread`.
    Session { session: String },
    /// A group, by its id.
    Group { group: String },
}

/// What a panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PanelShows {
    /// A file or folder on the host, by its whole path.
    File { path: String },
    /// A web page, by its `http` or `https` address. Each device opens its
    /// own copy: no cookie, sign-in or content of it is kept here. A name and
    /// password in the address are left out of it.
    Page { address: String },
    /// A plain terminal, by its id in `pterm:list` and when it started: a host
    /// that starts anew uses its ids again. Its panels go when it ends.
    Terminal {
        #[ts(type = "number")]
        id: u64,
        #[ts(type = "number")]
        started_at_ms: u64,
    },
    /// Another session, by its `thread`: one borrowed beside a session, or one
    /// of a group's.
    Session { session: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeptPanels {
    /// One for each group and each session that runs, those with no panels
    /// too.
    pub owners: Vec<OwnerPanels>,
}

/// The panels of one session or group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct OwnerPanels {
    pub owner: PanelOwner,
    /// In their order.
    pub panels: Vec<KeptPanel>,
}

/// One panel. An owner has one of each thing at most.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeptPanel {
    /// Never used again for another panel.
    #[ts(type = "number")]
    pub id: u64,
    pub shows: PanelShows,
    /// The session it was opened by or for, by its `thread`, or null for none.
    pub maker: Option<String>,
    /// Whether it was kept, on any device. One that was not gives its place to
    /// the next its maker opens.
    pub kept: bool,
    /// When it was added, in ISO 8601.
    pub opened_at: String,
    /// The session a panel of kind `session` shows, as its newest row says,
    /// for a client that does not list it because it ended. Null for every
    /// other kind, and when the host has no row of it.
    pub session: Option<PanelSession>,
}

/// A session a panel shows, to draw and to resume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PanelSession {
    /// Its newest row's id: the session itself while it runs.
    #[ts(type = "number")]
    pub id: u64,
    /// What it was called on screen when this list was made: its label, else
    /// its name.
    pub name: String,
    /// The conversation it was in last, which a resume reopens.
    pub conversation_id: Option<String>,
    pub backend: BackendId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PanelAddRequest {
    pub owner: PanelOwner,
    pub shows: PanelShows,
    /// The session it is opened by or for, by its `thread`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub maker: Option<String>,
    /// Whether it is kept from the start.
    #[serde(default)]
    pub kept: bool,
    /// The panel whose place it takes, by its id: that one goes in the same
    /// change. One that was kept meanwhile, or is not this owner's, stays, and
    /// this one is added last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub replaces: Option<u64>,
}

/// One panel, by its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PanelRequest {
    #[ts(type = "number")]
    pub panel: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PanelOrderRequest {
    pub owner: PanelOwner,
    #[ts(type = "number[]")]
    pub panels: Vec<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeptGroups {
    /// In the person's order.
    pub groups: Vec<KeptGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeptGroup {
    /// Its own for as long as it exists, and never another's.
    pub id: String,
    pub name: String,
    /// In ISO 8601.
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct GroupAddRequest {
    pub name: String,
    /// The sessions in it from the start, by their `thread`, in their order.
    #[serde(default)]
    pub sessions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct GroupRenameRequest {
    pub group: String,
    pub name: String,
}

/// One group, by its id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct GroupRequest {
    pub group: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct GroupOrderRequest {
    pub groups: Vec<String>,
}
