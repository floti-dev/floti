//! Pi's own configuration on the host's computer (`piSetup:*`, protocol 4.41):
//! the servers in its `models.json`, the choices in its `settings.json`, its
//! packages, and which providers it is signed in to.
//!
//! The two files are Pi's, so `pi` in a terminal and Floti stay in step. The
//! host changes them only when one of these asks, and never a file Pi would
//! ignore. What makes a file Pi's to ignore is in [`PiFile::problem`].
//!
//! No key crosses this protocol: a server's is a variable's name, or only
//! that it has one ([`PiKey`]), and a client gives one as a variable or a
//! command alone.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::channel::Catalogue;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .request::<PiSetupGet>()
        .request::<PiSetupProviders>()
        .request::<PiSetupProbe>()
        .request::<PiSetupSaveServer>()
        .request::<PiSetupRemoveServer>()
        .request::<PiSetupChange>()
        .request::<PiSetupRun>()
        .request::<PiSetupUndo>()
        .event::<PiSetupChanged>();
}

request_channel! {
    /// Pi's configuration as its files have it now. Refused where Pi is not
    /// installed.
    PiSetupGet = "piSetup:get", () => PiSetup
}

request_channel! {
    /// Each provider Pi knows and whether it is signed in. Slower than
    /// `piSetup:get`: Pi itself is asked, without the network.
    PiSetupProviders = "piSetup:providers", () => Vec<PiProvider>
}

request_channel! {
    /// Asks a server which models it has, from the host, within 5 seconds.
    PiSetupProbe = "piSetup:probe", PiProbeRequest => PiProbed
}

request_channel! {
    /// Adds a server to `models.json`, or changes one that is there. Only
    /// what differs is written.
    PiSetupSaveServer = "piSetup:saveServer", PiServerDraft => PiSetupWrote
}

request_channel! {
    /// Takes a server and its models out of `models.json`.
    PiSetupRemoveServer = "piSetup:removeServer", PiServerNamed => PiSetupWrote
}

request_channel! {
    /// Changes what is given in `settings.json`, and nothing else.
    PiSetupChange = "piSetup:change", PiSettingsPatch => PiSetupWrote
}

request_channel! {
    /// Runs one of Pi's own commands. One that asks something or takes a
    /// while runs in a plain terminal, which the answer names; any other has
    /// ended by the time it is answered, and is refused with what Pi said
    /// where it failed.
    PiSetupRun = "piSetup:run", PiRunRequest => PiRan
}

request_channel! {
    /// Undoes a change by the number it was answered with. Refused once the
    /// file has changed since, or the host has restarted.
    PiSetupUndo = "piSetup:undo", PiUndo => PiSetup
}

event_channel! {
    /// Something of it changed: read it again.
    PiSetupChanged = "piSetup:changed", event ()
}

/// Pi's configuration as its files have it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiSetup {
    /// `models.json`, which holds the servers.
    pub models_file: PiFile,
    /// `settings.json`, which holds the rest.
    pub settings_file: PiFile,
    /// The servers of the user's own, in the file's order.
    pub servers: Vec<PiServer>,
    /// The kinds of server a form starts from.
    pub presets: Vec<PiPreset>,
    /// The models Pi switches between, as written: ids or patterns.
    pub favorites: Vec<String>,
    /// Pi's built-in tools, each on or off for a new session.
    pub tools: Vec<PiSwitch>,
    /// Pi's built-in extensions.
    pub extensions: Vec<PiSwitch>,
    /// The packages installed for the user, as written.
    pub packages: Vec<String>,
}

/// One of Pi's files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiFile {
    pub path: String,
    /// Why Pi ignores it, or null where it does not. Nothing is written to it
    /// meanwhile, and what it holds is not listed.
    pub problem: Option<PiFileProblem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiFileProblem {
    /// The line it is on, from 1, or null for the whole file.
    pub line: Option<u32>,
    /// What is wrong, as a sentence. It quotes nothing of the file but names.
    pub message: String,
}

/// Something that is on or off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiSwitch {
    pub id: String,
    pub on: bool,
}

/// A server of the user's own in `models.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiServer {
    /// Its key in the file, which its models' names begin with.
    pub id: String,
    pub name: String,
    /// Its address, without a password one may hold.
    pub base_url: String,
    /// How it is spoken to, as Pi names it: `openai-completions`,
    /// `anthropic-messages`. Empty where the file does not say.
    pub api: String,
    pub key: PiKey,
    /// Whether it takes system messages in OpenAI's `developer` role.
    pub developer_role: bool,
    /// Whether it takes OpenAI's `reasoning_effort`.
    pub reasoning_effort: bool,
    /// Its chat models.
    pub models: Vec<PiServerModel>,
}

/// A server's key, as far as anybody is told it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PiKey {
    /// It needs none.
    None,
    /// It is in the environment variable `name`.
    Variable { name: String },
    /// A command prints it.
    Command,
    /// It is written in the file.
    Set,
}

/// One model of a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiServerModel {
    pub id: String,
    /// In tokens; null leaves it to Pi, which takes 128000.
    #[ts(type = "number | null")]
    pub context_window: Option<u64>,
    /// The longest answer, in tokens; null leaves it to Pi, which takes 16384.
    #[ts(type = "number | null")]
    pub max_tokens: Option<u64>,
    /// Whether it thinks.
    pub reasoning: bool,
}

/// What a form for a server starts from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiPreset {
    pub id: String,
    pub name: String,
    /// Where it listens unless it was told otherwise; empty for none.
    pub base_url: String,
    pub api: String,
    pub developer_role: bool,
    pub reasoning_effort: bool,
}

/// A server to add or change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiServerDraft {
    /// The one it changes, or null for a new one, whose id is made of its
    /// name.
    pub id: Option<String>,
    pub name: String,
    pub base_url: String,
    pub api: String,
    /// `$NAME` for a variable, `!command` for a command, or empty for none;
    /// null keeps the one it has. Anything else is refused: Floti takes no
    /// key.
    pub key: Option<String>,
    pub developer_role: bool,
    pub reasoning_effort: bool,
    /// All its chat models: one left out is taken away.
    pub models: Vec<PiServerModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiServerNamed {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiProbeRequest {
    /// The server being changed, whose key is used where `key` is null and
    /// the address is still on its host; null for a new one.
    pub id: Option<String>,
    pub base_url: String,
    pub api: String,
    /// As in [`PiServerDraft`].
    pub key: Option<String>,
}

/// What a server answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiProbed {
    /// The address as Pi takes it.
    pub base_url: String,
    /// Its models, each with the context window where the server says it.
    pub models: Vec<PiServerModel>,
}

/// A change to `settings.json`: what is null stays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct PiSettingsPatch {
    /// The models Pi switches between, whole; empty for all of them.
    pub favorites: Option<Vec<String>>,
    pub tools: Option<Vec<PiSwitch>>,
    pub extensions: Option<Vec<PiSwitch>>,
}

/// What a change came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiSetupWrote {
    pub setup: PiSetup,
    /// What `piSetup:undo` takes, or null where nothing changed.
    #[ts(type = "number | null")]
    pub undo: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiUndo {
    #[ts(type = "number")]
    pub undo: u64,
}

/// A provider Pi knows by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiProvider {
    pub id: String,
    pub name: String,
    /// Whether it is signed in, by an account or a key; null where Pi could
    /// not say.
    pub signed_in: Option<bool>,
    /// Whether a list shows it before the rest.
    pub common: bool,
}

/// One of Pi's own commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "command", rename_all = "camelCase")]
pub enum PiRun {
    /// `pi auth login <provider>`, in a terminal.
    SignIn { provider: String },
    /// `pi install <source>`, in a terminal.
    Install { source: String },
    /// `pi remove <source>`.
    Remove { source: String },
    /// `pi update --extensions`, in a terminal.
    UpdatePackages,
    /// `pi update --models`.
    RefreshModels,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiRunRequest {
    pub run: PiRun,
    /// The size of the terminal it may run in.
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiRan {
    /// The plain terminal it runs in, or null where it has ended.
    pub terminal: Option<PiTerminal>,
    /// What `piSetup:undo` takes, or null where it cannot be undone.
    #[ts(type = "number | null")]
    pub undo: Option<u64>,
}

/// A plain terminal, as `pterm:list` names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiTerminal {
    #[ts(type = "number")]
    pub id: u64,
    #[ts(type = "number")]
    pub started_at_ms: u64,
    /// The folder it is in.
    pub folder: String,
}
