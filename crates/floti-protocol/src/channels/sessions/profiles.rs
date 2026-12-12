//! Profiles: saved launch compositions.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::BackendId;
use crate::channel::Catalogue;
use crate::channels::common::{PermissionMode, SessionRecord};
use crate::version::ProtocolVersion;

pub(super) fn declare(catalogue: &mut Catalogue) {
    catalogue
        .request::<ProfileList>()
        .request::<ProfileSave>()
        .request::<ProfileDelete>()
        .request::<ProfilePin>()
        .request::<ProfileExport>()
        .request::<ProfileImport>()
        .request::<ProfileLaunch>()
        .event::<ProfilesChanged>();
}

request_channel! {
    ProfileList = "profile:list", () => Vec<Profile>
}

request_channel! {
    /// Creates or updates. A draft with problems is answered with them and
    /// nothing is written.
    ProfileSave = "profile:save", SaveProfileRequest => SaveProfileResult
}

request_channel! {
    ProfileDelete = "profile:delete", ProfileRef => ProfileDeleted
}

request_channel! {
    /// Rewrites the pin order from the given ids; anything left out is
    /// unpinned.
    ProfilePin = "profile:pin", PinProfilesRequest => Vec<Profile>
}

request_channel! {
    /// The profile as a document. Where it is saved is the client's: its save
    /// dialog stays in the client.
    ProfileExport = "profile:export", ProfileRef => ProfileDocument
}

request_channel! {
    /// Adds the profile a document describes. The client's open dialog chose
    /// the document.
    ProfileImport = "profile:import", ProfileDocument => ImportProfileResult
}

request_channel! {
    /// Composes the profile's overlays and spawns its session.
    ProfileLaunch = "profile:launch", LaunchProfileRequest => LaunchedProfile
}

event_channel! {
    /// The whole list after any write.
    ProfilesChanged = "profiles:changed", state Vec<Profile>
}

/// How hard the agent thinks: a word its backend defines, spelled as the
/// agent's own option takes it (Claude Code's `--effort`, Codex's
/// `model_reasoning_effort`). Each backend lists its own words
/// ([`crate::BackendDescriptor::efforts`]); a launch naming one its model
/// lacks is refused.
///
/// Before protocol 4.7 it was a closed set of five words, and a client on
/// 4.6 fails to read any other. The host sends such a client only those five
/// ([`EffortLevel::known_at`], [`efforts_known_at`]).
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(transparent)]
pub struct EffortLevel(String);

/// The protocol from which an effort is any word its backend defines.
pub const EFFORT_WORDS_AT: ProtocolVersion = ProtocolVersion::new(4, 7);

/// The five words every protocol before [`EFFORT_WORDS_AT`] reads, lowest
/// first: Claude Code's levels.
pub const EFFORT_LADDER: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

impl EffortLevel {
    /// The level `word` names, as written.
    pub fn new(word: impl Into<String>) -> Self {
        Self(word.into())
    }

    /// The level a person wrote, trimmed and in lowercase, or `None` for
    /// text that is not one word: empty, or with a space or a control
    /// character in it.
    pub fn parse(text: &str) -> Option<Self> {
        let word = text.trim().to_lowercase();
        (!word.is_empty() && !word.chars().any(|c| c.is_whitespace() || c.is_control()))
            .then_some(Self(word))
    }

    /// The word, as the agent's own option takes it.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The five levels of [`EFFORT_LADDER`].
    pub fn ladder() -> Vec<Self> {
        EFFORT_LADDER.into_iter().map(Self::new).collect()
    }

    /// Whether a connection speaking `protocol` can read this word.
    pub fn known_at(&self, protocol: ProtocolVersion) -> bool {
        protocol >= EFFORT_WORDS_AT || EFFORT_LADDER.contains(&self.as_str())
    }
}

impl std::fmt::Display for EffortLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The channels whose payloads carry an effort, which a client before
/// [`EFFORT_WORDS_AT`] is sent only after [`efforts_known_at`]. A protocol
/// test derives the list from the catalogue and fails naming a channel
/// missing from it.
pub const EFFORT_CHANNELS: &[&str] = &[
    "agents:addShipped",
    "agents:delete",
    "agents:list",
    "agents:read",
    "agents:restore",
    "agents:write",
    "history:resume",
    "plugins:session",
    "profile:import",
    "profile:launch",
    "profile:list",
    "profile:pin",
    "profile:save",
    "profiles:changed",
    "session:exit",
    "session:launch",
    "session:list",
    "session:notify",
    "session:rename",
    "session:restore",
    "session:start",
];

/// The property names an effort sits under: `effort` holds one (or null),
/// `efforts` a list or a map from a backend id to one, and
/// `modelEfforts` a map from a model to a list. A protocol test fails
/// naming any property of these names that holds something else, or an
/// effort under any other name.
pub const EFFORT_PROPERTIES: [&str; 3] = ["effort", "efforts", "modelEfforts"];

/// `message`, sent on `channel` to a connection speaking `protocol`, as that
/// connection can read it: a response, snapshot or event on one of
/// [`EFFORT_CHANNELS`] goes through [`efforts_known_at`]; anything else is
/// left as it is.
pub fn message_efforts_known_at(
    message: &mut crate::Message,
    channel: &str,
    protocol: ProtocolVersion,
) {
    if protocol >= EFFORT_WORDS_AT || !EFFORT_CHANNELS.contains(&channel) {
        return;
    }
    match message {
        crate::Message::Response(response) => efforts_known_at(&mut response.payload, protocol),
        crate::Message::Snapshot(snapshot) => efforts_known_at(&mut snapshot.state, protocol),
        crate::Message::Event(event) => efforts_known_at(&mut event.payload, protocol),
        _ => {}
    }
}

/// `payload`, a channel's payload on one of [`EFFORT_CHANNELS`], as a
/// connection speaking `protocol` can read it: before [`EFFORT_WORDS_AT`],
/// an effort not on the ladder becomes null, is left out of a list or a
/// map, and `modelEfforts`, which such a client does not know, is left out.
/// Nothing changes for a later protocol.
pub fn efforts_known_at(payload: &mut crate::Payload, protocol: ProtocolVersion) {
    use ciborium::Value;
    if protocol >= EFFORT_WORDS_AT {
        return;
    }
    let readable = |value: &Value| {
        value
            .as_text()
            .is_some_and(|word| EffortLevel::new(word).known_at(protocol))
    };
    match payload {
        Value::Map(entries) => {
            entries.retain(|(key, _)| key.as_text() != Some("modelEfforts"));
            for (key, value) in entries.iter_mut() {
                match key.as_text() {
                    Some("effort") if value.is_text() && !readable(value) => *value = Value::Null,
                    Some("efforts") => match value {
                        Value::Array(levels) => levels.retain(readable),
                        Value::Map(by_backend) => by_backend.retain(|(_, level)| readable(level)),
                        _ => {}
                    },
                    _ => efforts_known_at(value, protocol),
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                efforts_known_at(item, protocol);
            }
        }
        Value::Tag(_, inner) => efforts_known_at(inner, protocol),
        _ => {}
    }
}

/// A saved launch composition. `overlays` are composed into the session so
/// their skills and agents resolve; `access` is which folders the session
/// may touch. The two are not the same thing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[ts(type = "number")]
    pub id: u64,
    pub name: String,
    /// The folder the session runs in.
    pub root: String,
    /// Project paths composed into the session as plugins.
    pub overlays: Vec<String>,
    /// Folders the session may also touch.
    pub access: Vec<String>,
    pub model: Option<String>,
    pub effort: Option<EffortLevel>,
    pub permission_mode: Option<PermissionMode>,
    pub agent: Option<String>,
    /// MCP server names.
    pub mcp: Vec<String>,
    /// Submitted as the session's first message.
    pub opening_prompt: Option<String>,
    /// Launcher ordering; null means unpinned.
    pub pinned_order: Option<u32>,
    /// Whether this profile's sessions can start agents: null follows the
    /// host's setting, false turns the agents tools off for them. A profile
    /// cannot turn them on against the setting, so the host keeps true as
    /// null.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub session_agents: Option<bool>,
    /// Whether this profile's sessions run with Remote Control, under their
    /// own names: true turns it on, null is off. A session started from it
    /// gives its children Remote Control too, named for the whole line. The
    /// host keeps false as null.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub remote_control: Option<bool>,
    /// The agent backend its sessions run on (protocol 4.4); null for the
    /// launcher's default, Claude Code. A host before 4.4 sends none, which
    /// reads as null.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub backend: Option<BackendId>,
    /// ISO 8601.
    pub created_at: String,
    /// ISO 8601.
    pub updated_at: String,
}

/// A profile before the host has given it an identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDraft {
    pub name: String,
    pub root: String,
    pub overlays: Vec<String>,
    pub access: Vec<String>,
    pub model: Option<String>,
    pub effort: Option<EffortLevel>,
    pub permission_mode: Option<PermissionMode>,
    pub agent: Option<String>,
    pub mcp: Vec<String>,
    pub opening_prompt: Option<String>,
    pub pinned_order: Option<u32>,
    /// Whether this profile's sessions can start agents, as a saved
    /// profile's `sessionAgents` says. A client before protocol 2.1 sends
    /// none, which follows the host's setting.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub session_agents: Option<bool>,
    /// Whether this profile's sessions run with Remote Control, as a saved
    /// profile's `remoteControl` says. A client before protocol 2.1 sends
    /// none, which is off.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub remote_control: Option<bool>,
    /// The agent backend its sessions run on, as a saved profile's `backend`
    /// says. A client before protocol 4.4 sends none, which is the
    /// launcher's default.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub backend: Option<BackendId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveProfileRequest {
    /// Null to create; an id to update that profile in place.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub id: Option<u64>,
    pub draft: ProfileDraft,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveProfileResult {
    pub profile: Option<Profile>,
    /// Field-level problems. Non-empty means nothing was written.
    pub problems: Vec<String>,
}

/// Names one profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRef {
    #[ts(type = "number")]
    pub id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDeleted {
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PinProfilesRequest {
    /// The pinned profiles, in order.
    #[ts(type = "number[]")]
    pub ids: Vec<u64>,
}

/// A profile as a portable document: what `profile:export` returns and
/// `profile:import` takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDocument {
    /// From export, the file name to suggest; on import, the name of the file
    /// it was read from, so an error can name it.
    pub file_name: String,
    /// The profile, as YAML.
    pub yaml: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportProfileResult {
    /// The profile added, or null when the document was not one.
    pub profile: Option<Profile>,
    /// Why the document was not a profile, or null.
    #[serde(default)]
    pub error: Option<String>,
    /// The name it was given because its own was taken, or null.
    #[serde(default)]
    pub renamed_to: Option<String>,
}

/// Launching a profile: the profile supplies the folder, the overlays and
/// every flag, so the client sends an id and a grid and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProfileRequest {
    #[ts(type = "number")]
    pub profile_id: u64,
    pub cols: u16,
    pub rows: u16,
}

/// What a profile launch composed, for the pane to report before the terminal
/// paints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LaunchedProfile {
    pub session: SessionRecord,
    pub profile: Profile,
    /// Plugin namespaces the session was given.
    pub overlays: Vec<String>,
    /// Whether composed project instructions were passed.
    pub composed_instructions: bool,
    /// Problems that did not stop the launch.
    pub warnings: Vec<String>,
}
