//! The host's identity, its settings, and setup: `app:info`, `settings:*` and
//! `setup:*`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::present;
use crate::backend::{BackendId, Knowable};
use crate::channels::common::NotifyLevel;

request_channel!(
    /// The host's identity, read once at connect.
    ReadAppInfo = "app:info", () => AppInfo
);
request_channel!(ReadSettings = "settings:read", () => HostSettings);
request_channel!(
    /// Changes the fields the patch carries and answers the settings after.
    WriteSettings = "settings:write", HostSettingsPatch => HostSettings
);
event_channel!(
    /// The settings after any change, whoever made it.
    SettingsChanged = "settings:changed", state HostSettings
);
request_channel!(
    /// First run. Setup is a state, not a wizard the host remembers having
    /// shown: a client shows it whenever there is nothing to scan and no
    /// completion stamp.
    ReadSetupStatus = "setup:status", () => SetupStatus
);
request_channel!(
    /// Uses the executable the client's file picker chose for a backend. The
    /// host runs it for its version before saving it, so a mis-click is a
    /// sentence in `error` rather than a session that opens and closes.
    LocateBackend = "setup:locateBackend", LocateBackendRequest => BackendStatus
);
request_channel!(
    /// Stamps `firstRunCompletedAt`.
    CompleteSetup = "setup:complete", () => HostSettings
);

/// How the host was started, which decides where its data lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum AppMode {
    Dev,
    /// A development build on the installed app's own data.
    DevLive,
    Portable,
    Installed,
}

/// The host's identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub mode: AppMode,
    pub data_dir: String,
    pub db_file: String,
    /// The host's log file (`host.log` in its logs folder), where its
    /// standard error and any panic land.
    pub log_file: String,
    /// Whether a desktop started the host (`floti host --desktop`), rather
    /// than the user's sign-in or a shell.
    pub desktop: bool,
    /// Migration tags this build applied or found already applied.
    pub migrations: Vec<String>,
    /// The Windows build number of the host's machine, for a terminal
    /// renderer's ConPTY quirks; null on any other OS.
    pub windows_build: Option<u32>,
    /// The host's home directory, so a long path can be shown from `~`.
    /// For showing only; every path the host acts on stays absolute.
    pub home: String,
    /// The releases page, opened by the client and never fetched.
    pub releases_url: String,
}

/// The host's settings.
///
/// One set for every client. What belongs to one client's window (theme,
/// layout, the terminal's look, the browser pane) is that client's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HostSettings {
    /// Folders discovery scans. Empty means "not set up yet".
    pub scan_roots: Vec<String>,
    /// Projects lifted out of their workspace group into Pinned, by path.
    pub pinned_projects: Vec<String>,
    /// When setup was finished, ISO 8601, or null while it has not been.
    pub first_run_completed_at: Option<String>,
    /// An executable the user chose for a backend, for a machine where it is
    /// not where the host looks. A backend absent here is found by the host.
    pub backend_paths: BTreeMap<BackendId, String>,
    /// The program plain terminals open with, or null to detect one.
    pub terminal_shell: Option<String>,
    /// How many bytes of the database the transcript archive may hold.
    #[ts(type = "number")]
    pub transcript_archive_max_bytes: u64,
    /// Whether the host serves its browser tools to the sessions it hosts.
    pub browser_mcp: bool,
    /// Whether those tools are confined to the browser's own machine. No
    /// host reads it: it limits a desktop's own browser pane, which keeps it
    /// per device and enforces it on every navigation. Kept here for clients
    /// that still send it.
    pub browser_mcp_local_only: bool,
    /// Whether the host tells a session what other sessions are doing.
    pub session_mcp: bool,
    /// Whether the host serves floti-desktop, which opens Floti's views in an
    /// attached window, to the sessions it hosts. A host before protocol 4.3
    /// sends none, which reads as on.
    #[serde(default = "default_desktop_mcp")]
    pub desktop_mcp: bool,
    /// Whether the host serves floti-artifacts, which keeps the pages agents
    /// make, to the sessions it hosts, with the skill for it. A host before
    /// protocol 4.30 sends none, which reads as on.
    #[serde(default = "default_artifacts")]
    pub artifacts: bool,
    /// Reopen the sessions a crash took without asking first.
    pub restore_without_asking: bool,
    /// Whether the sessions the host starts can start, list and stop
    /// sessions of their own. A profile can turn it off for its own sessions.
    /// A host before protocol 2.1 sends none, which reads as on.
    #[serde(default = "default_session_agents")]
    pub session_agents: bool,
    /// How many children one session may have running at once.
    #[serde(default = "default_agent_children_per_parent")]
    pub agent_children_per_parent: u32,
    /// How many agent-started sessions may run on the host at once.
    #[serde(default = "default_agent_sessions_per_host")]
    pub agent_sessions_per_host: u32,
    /// How many generations of sessions a session may start below it.
    #[serde(default = "default_agent_depth")]
    pub agent_depth: u32,
    /// How many children one session may start in its life.
    #[serde(default = "default_agent_starts_per_parent")]
    pub agent_starts_per_parent: u32,
    /// How many command children one session may have running at once,
    /// counted apart from every agent limit above.
    #[serde(default = "default_agent_commands_per_parent")]
    pub agent_commands_per_parent: u32,
    /// Whether the host looks for a newer floti by itself, at most once a
    /// day, and installs one it finds. A host from before it sends none,
    /// which reads as on.
    #[serde(default = "default_update_check")]
    pub update_check: bool,
    /// The agent CLI a launch that names no backend starts on, where neither
    /// an agent nor a profile names one and this host has it installed; one
    /// it does not have falls back to the first it does. A host before
    /// protocol 4.8 sends none, which reads as the backend such a host
    /// started a launch naming none on: its first.
    #[serde(default = "default_backend")]
    pub default_backend: BackendId,
    /// Whether the host can be reached from anywhere, through a relay
    /// (`route:state`). A host before protocol 4.20 sends none, which reads
    /// as off.
    #[serde(default)]
    pub reach_anywhere: bool,
    /// The port of the computer's own SSH server, which is where that route
    /// ends.
    #[serde(default = "default_reach_ssh_port")]
    pub reach_ssh_port: u16,
    /// The URL of a relay of the user's own to be reached through, or empty
    /// for the public ones.
    #[serde(default)]
    pub reach_relay: String,
    /// The https URL of the relay that hands messages to phones' push
    /// services. Nothing is sent to it while no phone is registered
    /// (`push:register`). A host before protocol 4.21 sends none.
    #[serde(default = "default_push_relay")]
    pub push_relay: String,
    /// What the user's phones are told of a session nobody chose a level for
    /// (`session:setNotify`). A host before protocol 4.21 sends none.
    #[serde(default)]
    pub notify_default: NotifyLevel,
    /// Whether the user's phones are told of sessions also while Floti was
    /// last used on a computer (`client:used`). A host before protocol 4.21
    /// sends none.
    #[serde(default)]
    pub notify_from_computer: bool,
    /// Whether the web pages sessions serve get an address on the user's
    /// tailnet (`shares:state`). A host before protocol 4.27 sends none, which
    /// reads as off.
    #[serde(default)]
    pub share_pages: bool,
    /// Whether the host writes down what is said to it (`speech:*`). Turning
    /// it on downloads the speech model. A host before protocol 4.45 sends
    /// none, which reads as off.
    #[serde(default)]
    pub speech: bool,
    /// For a host whose `speech:status` has a cleanup; another keeps it and
    /// does nothing with it. A host before protocol 4.46 sends none, which
    /// reads as off.
    #[serde(default)]
    pub speech_cleanup: bool,
    /// Words voice typing writes the user's way. A host before protocol 4.45
    /// sends none.
    #[serde(default)]
    pub speech_words: Vec<SpeechWord>,
    /// Folders local models are looked for in beside the programs' own
    /// (`localModels:*`). A host before protocol 4.48 sends none of the
    /// `localModel` settings.
    #[serde(default)]
    pub local_model_folders: Vec<String>,
    /// The graphics card local models run on: `automatic`, `none` for the
    /// processor alone, or a card's id in `localModels:status`.
    #[serde(default = "default_local_model_card")]
    pub local_model_card: String,
    /// The most of the computer's memory local models may take, in bytes, or
    /// null for automatic.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub local_model_memory_limit: Option<u64>,
    /// The folder llama.cpp is downloaded to, or null for one in Floti's own
    /// data.
    #[serde(default)]
    pub local_model_program_folder: Option<String>,
    /// A llama.cpp server the user already has, used before one on the `PATH`
    /// and a downloaded one, or null. Written as the program or a folder it is
    /// in, and kept as the program. A host before protocol 4.49 sends none.
    #[serde(default)]
    pub local_model_program: Option<String>,
    /// The `http(s)` addresses of model servers the user added, on the host's
    /// computer or another. A host before protocol 4.50 sends none.
    #[serde(default)]
    pub local_model_servers: Vec<String>,
    /// A preset file for llama.cpp's router (`--models-preset`) that local
    /// models take their options from, or null for the one the host's
    /// environment names. A host before protocol 4.50 sends none.
    #[serde(default)]
    pub local_model_preset: Option<String>,
}

/// A word voice typing writes the user's way, such as a name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechWord {
    pub word: String,
    /// What the speech model writes for it, which is always replaced. What
    /// only sounds like the word is found without it.
    #[serde(default)]
    pub heard: Vec<String>,
    /// What it is, in a few words, or null.
    #[serde(default)]
    pub what: Option<String>,
}

/// What an agents setting reads as when nobody has set it, and when a host
/// before protocol 2.1 sends none.
pub const DEFAULT_SESSION_AGENTS: bool = true;
pub const DEFAULT_AGENT_CHILDREN_PER_PARENT: u32 = 4;
pub const DEFAULT_AGENT_SESSIONS_PER_HOST: u32 = 8;
pub const DEFAULT_AGENT_DEPTH: u32 = 2;
pub const DEFAULT_AGENT_STARTS_PER_PARENT: u32 = 16;
pub const DEFAULT_AGENT_COMMANDS_PER_PARENT: u32 = 4;
/// Whether the host looks for updates by itself when nobody has said.
pub const DEFAULT_UPDATE_CHECK: bool = true;
/// Whether the host serves floti-desktop when nobody has said.
pub const DEFAULT_DESKTOP_MCP: bool = true;
/// Whether the host serves floti-artifacts when nobody has said.
pub const DEFAULT_ARTIFACTS: bool = true;
/// Where the computer's SSH server listens when nobody has said.
pub const DEFAULT_REACH_SSH_PORT: u16 = 22;
/// The relay for phones' messages when nobody has named another.
pub const DEFAULT_PUSH_RELAY: &str = "https://push.floti.dev";

/// The card setting that leaves the choice to the host.
pub const LOCAL_MODEL_CARD_AUTOMATIC: &str = "automatic";
/// The card setting for the processor alone.
pub const LOCAL_MODEL_CARD_NONE: &str = "none";

fn default_local_model_card() -> String {
    LOCAL_MODEL_CARD_AUTOMATIC.to_owned()
}

fn default_session_agents() -> bool {
    DEFAULT_SESSION_AGENTS
}

fn default_agent_children_per_parent() -> u32 {
    DEFAULT_AGENT_CHILDREN_PER_PARENT
}

fn default_agent_sessions_per_host() -> u32 {
    DEFAULT_AGENT_SESSIONS_PER_HOST
}

fn default_agent_depth() -> u32 {
    DEFAULT_AGENT_DEPTH
}

fn default_agent_starts_per_parent() -> u32 {
    DEFAULT_AGENT_STARTS_PER_PARENT
}

fn default_agent_commands_per_parent() -> u32 {
    DEFAULT_AGENT_COMMANDS_PER_PARENT
}

fn default_update_check() -> bool {
    DEFAULT_UPDATE_CHECK
}

fn default_backend() -> BackendId {
    BackendId::claude_code()
}

fn default_desktop_mcp() -> bool {
    DEFAULT_DESKTOP_MCP
}

fn default_artifacts() -> bool {
    DEFAULT_ARTIFACTS
}

fn default_reach_ssh_port() -> u16 {
    DEFAULT_REACH_SSH_PORT
}

fn default_push_relay() -> String {
    DEFAULT_PUSH_RELAY.to_owned()
}

/// A change to some settings. A field left out is unchanged; a nullable
/// field sent as null is cleared.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct HostSettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub scan_roots: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pinned_projects: Option<Vec<String>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    #[ts(optional)]
    pub first_run_completed_at: Option<Option<String>>,
    /// Replaces the whole map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub backend_paths: Option<BTreeMap<BackendId, String>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    #[ts(optional)]
    pub terminal_shell: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub transcript_archive_max_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub browser_mcp: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub browser_mcp_local_only: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub session_mcp: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub desktop_mcp: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub artifacts: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub restore_without_asking: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub session_agents: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent_children_per_parent: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent_sessions_per_host: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent_depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent_starts_per_parent: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent_commands_per_parent: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub update_check: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_backend: Option<BackendId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reach_anywhere: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reach_ssh_port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reach_relay: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub push_relay: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notify_default: Option<NotifyLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notify_from_computer: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub share_pages: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub speech: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub speech_cleanup: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub speech_words: Option<Vec<SpeechWord>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub local_model_folders: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub local_model_card: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<u64>")]
    #[ts(optional, type = "number | null")]
    pub local_model_memory_limit: Option<Option<u64>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    #[ts(optional)]
    pub local_model_program_folder: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    #[ts(optional)]
    pub local_model_program: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub local_model_servers: Option<Vec<String>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>")]
    #[ts(optional)]
    pub local_model_preset: Option<Option<String>>,
}

/// What setup found for each agent backend the host can run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatus {
    pub backends: BTreeMap<BackendId, BackendStatus>,
}

/// Where a backend's executable came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ExecutableSource {
    /// The user chose it.
    Setting,
    /// The host found it.
    Discovered,
}

/// The versions of a backend this host was tested against, inclusive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TestedRange {
    pub min: String,
    pub max: String,
}

/// What the host found out about one backend's executable.
///
/// Carries no credential. Whether the backend is signed in is decided from a
/// sign-in artefact existing, never from opening one, and the remedy for "no"
/// is a sentence naming the backend's own command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackendStatus {
    /// Whether an executable was found and ran.
    pub installed: bool,
    /// The executable, or null when there is not one.
    pub path: Option<String>,
    pub source: Option<ExecutableSource>,
    /// The executable's own version output.
    pub version: Option<String>,
    /// The `x.y.z` parsed out of it, or null when it carried none.
    pub semver: Option<String>,
    /// Whether that version is inside `testedRange`.
    pub tested: bool,
    pub tested_range: TestedRange,
    /// The backend's config folder, or null for a backend that has none.
    pub config_dir: Option<String>,
    pub config_dir_exists: bool,
    /// Signed in, not signed in, or Unknown: a backend that cannot be asked
    /// without opening a credential store, or that declares no sign-in check.
    pub signed_in: Knowable<bool>,
    /// Which signal decided `signedIn`, so a client can say why.
    pub sign_in_signal: String,
    /// What went wrong locating or running the executable, if anything.
    pub error: Option<String>,
}

/// An executable for a backend, as the client's file picker produced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocateBackendRequest {
    pub backend: BackendId,
    pub path: String,
}
