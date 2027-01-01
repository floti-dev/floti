//! Local models: `localModels:*`. The GGUF models on the host's computer, what
//! of them its graphics card holds, and the llama.cpp server the host runs
//! them with.
//!
//! `localModels:status` says all of it, whole on every change. The first look
//! at the disk is made for the first client that subscribes, and another on
//! `localModels:look`. Nothing is downloaded until `localModels:download` asks
//! for it, and no server runs until a session needs a model.
//!
//! A launch names a local model as [`LOCAL_MODEL_PREFIX`] and its id, wherever
//! it names a model: in `chosen`, a profile or a role. Only a program whose
//! descriptor says `localModels` takes one.
//!
//! Where models are looked for, the card and the memory used, and where
//! llama.cpp goes are settings of the host (`localModel…` in `HostSettings`).
//! Added in 4.48; a llama.cpp the user located ([`LocalModelProgram::located`])
//! in 4.49, and the model servers of the user's ([`LocalModelServer`]) and their
//! preset file ([`LocalModelPreset`]) in 4.50. The servers the host only asks: it starts, loads and sets nothing on one, and
//! refuses `localModels:unload` and `localModels:setOptions` for its models.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::channel::Catalogue;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .event::<LocalModelsStatus>()
        .request::<LocalModelsLook>()
        .request::<LocalModelsDownload>()
        .request::<LocalModelsStopDownload>()
        .request::<LocalModelsRemoveProgram>()
        .request::<LocalModelsUnload>()
        .request::<LocalModelsSetOptions>();
}

/// What stands before a local model's id where a launch names it.
pub const LOCAL_MODEL_PREFIX: &str = "local/";

/// The id of the local model that `model`, as a launch names it, is.
pub fn local_model_id(model: &str) -> Option<&str> {
    model
        .trim()
        .strip_prefix(LOCAL_MODEL_PREFIX)
        .filter(|id| !id.is_empty())
}

event_channel! {
    /// The models, the computer and llama.cpp, whole on every change. A
    /// download tells it at each step of a percent or less.
    LocalModelsStatus = "localModels:status", state LocalModelsState
}

request_channel! {
    /// Looks at the computer and in the folders again. Answers once it has
    /// looked.
    LocalModelsLook = "localModels:look", () => ()
}

request_channel! {
    /// Downloads llama.cpp for this computer. Asked again after a download
    /// failed or was stopped, it goes on where that broke off. Answers once it
    /// has begun. Refused where there is none for the host's computer.
    LocalModelsDownload = "localModels:download", () => ()
}

request_channel! {
    /// Stops the download. What came stays for the next one.
    LocalModelsStopDownload = "localModels:stopDownload", () => ()
}

request_channel! {
    /// Deletes the llama.cpp the host downloaded, ending its server. Refused
    /// while a model answers. One the user installed is not touched.
    LocalModelsRemoveProgram = "localModels:removeProgram", () => ()
}

request_channel! {
    /// Takes a model out of memory. Refused while it answers.
    LocalModelsUnload = "localModels:unload", LocalModelRequest => ()
}

request_channel! {
    /// Sets how a model is run. A model that is loaded is loaded again with it
    /// once nothing runs on it.
    LocalModelsSetOptions = "localModels:setOptions", LocalModelSetOptionsRequest => ()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelsState {
    pub program: LocalModelProgram,
    pub computer: LocalModelComputer,
    /// By name.
    pub models: Vec<LocalModel>,
    /// Those that are there, and every one the user added.
    pub folders: Vec<LocalModelFolder>,
    /// The model servers that answered when the host last looked, and every one
    /// the user added. Added in 4.50.
    #[serde(default)]
    pub servers: Vec<LocalModelServer>,
    /// The preset file the models take options from. Null from a host before
    /// 4.50, which takes none.
    #[serde(default)]
    pub preset: Option<LocalModelPreset>,
    /// The look stopped at its limit of files, so there may be more models.
    pub partial: bool,
    /// The host is looking now. Before its first look is done `models` and
    /// `folders` are empty because nothing is known yet.
    pub looking: bool,
}

/// The llama.cpp that runs the models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelProgram {
    pub standing: LocalModelProgramStanding,
    /// It is the user's own, located by them or found on their `PATH`:
    /// nothing is downloaded or removed.
    pub own: bool,
    /// It is the one the setting `localModelProgram` names. Added in 4.49.
    #[serde(default)]
    pub located: bool,
    /// The one that setting names is not there any more, or no longer does, so
    /// another is used where there is one. Added in 4.49.
    #[serde(default)]
    pub lost: bool,
    /// The bytes its download takes, all told. 0 where there is none.
    #[ts(type = "number")]
    pub bytes: u64,
    /// How many of them are on the host's disk.
    #[ts(type = "number")]
    pub here: u64,
    /// The folder the download is in or would go to; for the user's own, the
    /// one the program is in.
    pub folder: String,
    /// The version there is, or that would be downloaded. Null where it is not
    /// known.
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LocalModelProgramStanding {
    /// It is not here, and can be downloaded.
    Missing,
    Downloading,
    Ready,
    /// The download failed: why, as a sentence.
    Failed {
        why: String,
    },
    /// It is not here, and there is no download for the host's computer.
    Unavailable,
}

/// The computer as it was found, with what the settings choose of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelComputer {
    pub cards: Vec<LocalModelCard>,
    /// Whether the cards could be looked for. Where not, `cards` is empty and
    /// says nothing.
    pub card_known: bool,
    /// The id of the card in use, chosen by the user or by itself. Null for
    /// the processor alone.
    pub card: Option<String>,
    /// All the memory there is, in bytes. Null where the OS would not say.
    #[ts(type = "number | null")]
    pub memory: Option<u64>,
    /// The most of it models may take, as set. Null is automatic.
    #[ts(type = "number | null")]
    pub memory_limit: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelCard {
    /// What the setting `localModelCard` names it by. The same after a
    /// restart.
    pub id: String,
    pub name: String,
    /// Its memory. Null where it is not known.
    #[ts(type = "number | null")]
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModel {
    /// The same after a restart. A launch names the model
    /// [`LOCAL_MODEL_PREFIX`] and this.
    pub id: String,
    /// What to show. Models that would read the same have their quantization
    /// in it.
    pub name: String,
    pub quantization: Option<String>,
    /// All its files together. 0 where a server of the user's has it and does
    /// not say.
    #[ts(type = "number")]
    pub bytes: u64,
    pub fit: LocalModelFit,
    pub standing: LocalModelStanding,
    /// How far a load is, 0 to 100, where that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub progress: Option<u8>,
    /// Why it could not be loaded the last time, as a sentence, until it is
    /// loaded or its options change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub problem: Option<String>,
    /// The longest context it was trained for, in tokens. Null where its file
    /// does not say.
    #[ts(type = "number | null")]
    pub context_max: Option<u64>,
    /// What the user set for it. Null while all of it is automatic.
    pub options: Option<LocalModelOptions>,
    /// What the user's preset file sets for it, which `options` go before.
    /// Absent where it sets nothing. Added in 4.50.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preset: Option<LocalModelOptions>,
    /// The name of the user's server that runs it. Absent for one Floti runs.
    /// Its `fit` is `unknown`, as that is not the host's to say. Added in 4.50.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub server: Option<String>,
}

/// Where a model would run, by its size and what is chosen of the computer:
/// an estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum LocalModelFit {
    /// The card holds all of it.
    Card,
    /// Some or all of it runs from the computer's memory, which is slower.
    Partly,
    /// There is not enough memory for it.
    TooBig,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum LocalModelStanding {
    Unloaded,
    Loading,
    Loaded,
}

/// How a model is run. Each is null for automatic.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelOptions {
    /// In tokens.
    #[serde(default)]
    pub context_size: Option<u32>,
    /// The most of the card's memory it may take, in bytes.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub card_limit: Option<u64>,
    /// The most of the computer's memory it may take, in bytes, instead of the
    /// limit for all models.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub memory_limit: Option<u64>,
    /// How long it stays loaded once no open session uses it. 0 is not at all.
    /// Automatic is [`KEEP_LOADED_MINUTES`].
    #[serde(default)]
    pub keep_loaded_minutes: Option<u32>,
    /// Further options of llama.cpp's server, word for word as its command
    /// line takes them.
    #[serde(default)]
    pub extra: Option<Vec<String>>,
}

impl LocalModelOptions {
    pub fn is_automatic(&self) -> bool {
        *self == Self::default()
    }
}

/// The user's own preset file for llama.cpp's router. It is only read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelPreset {
    /// Null where there is none.
    pub path: Option<String>,
    /// The user chose it (`localModelPreset`). Otherwise the host's environment
    /// names it.
    pub own: bool,
    /// Why it is not used, as a sentence.
    pub problem: Option<String>,
}

/// How many minutes a model stays loaded where nobody set another number.
pub const KEEP_LOADED_MINUTES: u32 = 10;

/// A folder models are looked for in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelFolder {
    pub path: String,
    /// The program whose folder it is, or the folder's own name.
    pub name: String,
    /// The user added it (`localModelFolders`).
    pub own: bool,
    /// How many models were found in it.
    pub models: u32,
    /// Whether it could be read. A folder the user added that is not there
    /// could not.
    pub readable: bool,
}

/// A server of the user's that runs models: Ollama, LM Studio, llama.cpp or any
/// other that speaks OpenAI's chat completions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelServer {
    /// The program's name, or the host and port where it does not tell which
    /// it is.
    pub name: String,
    /// As the user wrote it, for one they added.
    pub address: String,
    /// The user added it (`localModelServers`). The others were found at the
    /// usual ports of the host's computer.
    pub own: bool,
    /// How many of its models can be used.
    pub models: u32,
    pub standing: LocalModelServerStanding,
}

/// What a server said when the host last asked it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum LocalModelServerStanding {
    /// The user added it, and it is being asked for the first time.
    Looking,
    Answers,
    /// Nothing, or nothing a model server says.
    Silent,
    /// It wants a key, and the host keeps none for a server.
    WantsKey,
}

/// Names a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelRequest {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelSetOptionsRequest {
    pub id: String,
    /// All of them, in place of those there were. Null makes all automatic.
    pub options: Option<LocalModelOptions>,
}
