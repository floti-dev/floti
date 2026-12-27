//! Plain terminals: a shell in a project's folder, not a session. No row, no
//! history, no notification.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::SessionActivity;
use crate::channel::Catalogue;
use crate::message::TerminalPosition;

pub(super) fn declare(catalogue: &mut Catalogue) {
    catalogue
        .request::<PtermOpen>()
        .request::<PtermClose>()
        .request::<PtermShells>()
        .request::<PtermCheckShell>()
        .request::<PtermResize>()
        .request::<PtermTakeSize>()
        .request::<PtermGiveSize>()
        .event::<PtermExit>()
        .event::<PtermList>()
        .stream::<PtermTerminal>();
}

request_channel! {
    /// Opens a shell in a folder. Opening a folder that already has one
    /// reattaches to it, unless `separate` asks for a shell of its own.
    PtermOpen = "pterm:open", PtermOpenRequest => PtermOpened, needs Terminal
}

request_channel! {
    /// Kills the shell.
    PtermClose = "pterm:close", PtermCloseRequest => (), needs Terminal
}

request_channel! {
    /// The shells the host's machine has, for the shell pickers.
    PtermShells = "pterm:shells", () => Vec<DetectedShell>
}

request_channel! {
    /// Whether a path the user typed is a shell the host can run, checked the
    /// way the shells it finds are, for the shell pickers to keep.
    PtermCheckShell = "pterm:checkShell", PtermCheckShellRequest => CheckedShell
}

request_channel! {
    /// A plain terminal's grid changed.
    PtermResize = "pterm:resize", PtermResizeRequest => (), needs Terminal
}

request_channel! {
    /// Gives a plain terminal this client's size, though the client may only
    /// watch it, until `pterm:giveSize`: `session:takeSize` for a plain
    /// terminal. Fails with a sentence when it is not open. Added in 4.23.
    PtermTakeSize = "pterm:takeSize", PtermTakeSizeRequest => (), needs Terminal
}

request_channel! {
    /// Gives back the size this client asked for with `pterm:takeSize`, as
    /// `session:giveSize` does. Fails with a sentence when the terminal is not
    /// open. Added in 4.23.
    PtermGiveSize = "pterm:giveSize", PtermGiveSizeRequest => (), needs Terminal
}

event_channel! {
    /// A plain terminal's shell exited.
    PtermExit = "pterm:exit", event PtermExited, needs Terminal
}

event_channel! {
    /// Every plain terminal open on the host, whichever device opened it,
    /// oldest first: the whole list whenever one starts or ends or what is
    /// said of one changes. Added in 4.23.
    PtermList = "pterm:list", state Vec<PlainTerminal>, needs Terminal
}

stream_channel! {
    /// A plain terminal: its output host to client, its input client to host,
    /// as raw bytes.
    PtermTerminal = "pterm:data", opens PtermStreamOpen, needs Terminal
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PtermOpenRequest {
    /// The folder the shell starts in.
    pub path: String,
    pub cols: u16,
    pub rows: u16,
    /// The executable to run. Null means the terminal-shell setting, and
    /// failing that whatever the host detects.
    #[serde(default)]
    pub shell: Option<String>,
    /// A shell of its own, for a terminal's panel, rather than the folder's one.
    #[serde(default)]
    pub separate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PtermOpened {
    #[ts(type = "number")]
    pub id: u64,
    /// The executable actually running.
    pub shell: String,
    /// What was asked for when that is not what runs; null when they agree.
    pub requested: Option<String>,
    /// A sentence about what went wrong, or null.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PtermCloseRequest {
    #[ts(type = "number")]
    pub id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PtermCheckShellRequest {
    /// The executable's full path, as the user typed it.
    pub path: String,
}

/// A typed path checked: the shell as the pickers show it, or a sentence
/// saying why it cannot be one. Exactly one of the two is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct CheckedShell {
    pub shell: Option<DetectedShell>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PtermResizeRequest {
    #[ts(type = "number")]
    pub id: u64,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PtermTakeSizeRequest {
    #[ts(type = "number")]
    pub id: u64,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PtermGiveSizeRequest {
    #[ts(type = "number")]
    pub id: u64,
}

/// A plain terminal open on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PlainTerminal {
    #[ts(type = "number")]
    pub id: u64,
    /// The folder its shell started in.
    pub folder: String,
    /// The shell's executable.
    pub shell: String,
    /// The title the shell or the program in it gave the terminal, or null
    /// when it has none.
    pub title: Option<String>,
    /// The names of the programs its shell has started and that still run,
    /// such as `node.exe`: empty at the shell's prompt, and null when the host
    /// has not looked or could not. It looks while a client is subscribed.
    pub running: Option<Vec<String>>,
    /// When it was opened, epoch ms, or null when that is not known: one taken
    /// over from an older Floti.
    #[ts(type = "number | null")]
    pub started_at_ms: Option<u64>,
    /// The device that opened it, or null when that is not known.
    pub opened_by: Option<TerminalOpener>,
    /// What the program running in it reports about itself (OSC 7501), while
    /// that program runs. Absent where none does. The host looks for the
    /// program while a client is subscribed. Added in 4.25.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub report: Option<TerminalReport>,
}

/// What a program in a plain terminal reports about itself. Added in 4.25.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TerminalReport {
    pub activity: SessionActivity,
    /// How far a `busy` program says it is, 0 to 100. Absent where it does
    /// not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub progress: Option<u8>,
    /// What a `waiting` program waits on, as a session's
    /// [`SessionActivityState::waiting_for`] says it. Null otherwise.
    pub waiting_for: Option<String>,
    /// The program's own message for an `error`, at most 200 characters.
    /// Null otherwise.
    pub message: Option<String>,
    /// When its state last changed, epoch ms.
    #[ts(type = "number")]
    pub since_ms: u64,
}

/// The device a plain terminal was opened from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOpener {
    /// Its key's fingerprint, as `welcome.device` gives each connection its
    /// own.
    pub fingerprint: String,
    /// The name it went by when it opened the terminal.
    pub name: String,
    /// Whether it is a phone. What a phone opened runs until it is closed or
    /// its shell exits; what a computer opened also ends when that computer's
    /// Floti quits and ends its sessions.
    pub phone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PtermExited {
    #[ts(type = "number")]
    pub id: u64,
    /// The shell's exit code as the OS reports it, wrapped to a signed 32-bit
    /// value: Windows' 0xC0000005 reads -1073741819.
    pub exit_code: i32,
}

/// Which plain terminal a `pterm:data` stream carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct PtermStreamOpen {
    #[ts(type = "number")]
    pub id: u64,
    /// Attaches to watch only, as a session's stream does: the client's keys
    /// and sizes reach nothing. Absent reads false (protocol 4.23).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub watch: bool,
    /// Tells the client of the terminal's size and place as they change, and
    /// may take up from where it was (protocol 4.23). Absent, the stream is a
    /// redraw and then output, with nothing told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub follow: Option<TerminalFollow>,
}

/// How a client follows a session's or plain terminal's stream: it is sent a
/// `terminalState` first, and again whenever the size changes or which client
/// answers the program does (protocol 4.23). A host before it ignores this,
/// and sends no `terminalState`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TerminalFollow {
    /// Where the terminal the client kept stands. The host sends only what it
    /// missed when it holds all of it and the size has not changed since, and
    /// a full redraw otherwise. Left out by a client whose terminal is not
    /// whole: a fill or a history cut short, or another size than the last
    /// one told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<TerminalPosition>,
    /// Sends the visible screen before the history, where there is a full
    /// redraw to send. Absent reads false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub screen_first: bool,
}

/// A shell found on the host's machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct DetectedShell {
    /// Absolute path to the executable: what is launched and stored.
    pub path: String,
    /// The file name, such as `pwsh.exe`.
    pub name: String,
    /// A human label, such as "PowerShell 7".
    pub label: String,
    /// The arguments the host would launch it with.
    pub args: Vec<String>,
}
