//! Where every channel in `shared/ipc.ts` went.
//!
//! Each ipc.ts channel lands in exactly one place: declared in the protocol
//! under its own name or a recorded backend-neutral rename, carried on a byte
//! stream, or kept by the client ([`CLIENT_ONLY`]). A test reads ipc.ts and
//! fails naming any channel that lands nowhere, so a channel added there is
//! placed here in the same change.
//!
//! The browser pane, clipboard, window, theme, dialogs and diagnostics belong
//! to one client's window and never cross the protocol.

use crate::channel::Catalogue;
use crate::channels::sessions::CARRIED_ON_STREAMS;

/// ipc.ts channels, or `family:*` families, that stay out of the protocol,
/// with why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outside {
    /// A channel name, or a family written `family:*`.
    pub channels: &'static str,
    pub reason: &'static str,
}

impl Outside {
    /// Whether `name` is this channel or in this family.
    pub fn covers(&self, name: &str) -> bool {
        match self.channels.strip_suffix('*') {
            Some(family) => name.starts_with(family),
            None => name == self.channels,
        }
    }
}

const fn outside(channels: &'static str, reason: &'static str) -> Outside {
    Outside { channels, reason }
}

/// Channels that belong to the client: they act on its window, its machine
/// or its own diagnostics.
pub const CLIENT_ONLY: &[Outside] = &[
    outside(
        "browser:*",
        "the browser pane and its sign-ins live in the client; agent browser tools reach it over agentBrowser:*",
    ),
    outside("clipboard:*", "the clipboard of the client's machine"),
    outside("shell:*", "opens a file or a link on the client's machine"),
    outside(
        "path:*",
        "native file and folder pickers; the channel that needs the choice takes the path",
    ),
    outside("theme:*", "the theme of the client's window"),
    outside("themes:*", "theme files the client's window draws with"),
    outside(
        "power:resumed",
        "the client's own computer woke or unlocked its screen, and its window draws its terminals again",
    ),
    outside(
        "window:used",
        "the client's main process telling its window that the user is at it; the window tells each host on client:used",
    ),
    outside(
        "window:unsaved",
        "whether text typed in the client's window is not saved yet, which its main process looks at before it quits for floti update or floti restart",
    ),
    outside(
        "window:keysRest",
        "when the user last pressed a key in the client's windows, which only its main process sees",
    ),
    outside(
        "panelKeys:*",
        "the key for the panels and the ones after it, which the client's main process takes before what has the keyboard in its window sees them",
    ),
    outside(
        "speechKey:*",
        "the key that is held to talk, which the client's main process hears the same way",
    ),
    outside(
        "panelWindow:*",
        "a panel in a window of its own on the client's screens, which the client's main process opens for its window",
    ),
    outside(
        "textMenu:*",
        "a right click on text in the client's own window: its main process hears what is misspelled and which commands apply, and does what the window's menu chose",
    ),
    outside(
        "plugins:theme",
        "the theme plugin pages see is the theme of the window framing them",
    ),
    outside(
        "files:editor",
        "names the editor installed on the client's machine",
    ),
    outside(
        "files:openInEditor",
        "opens a file in the editor on the client's machine",
    ),
    outside(
        "roots:add",
        "opens the client's folder picker; the folder it chose arrives on roots:accept",
    ),
    outside(
        "renderer:ready",
        "the desktop window telling its own main process it has painted",
    ),
    outside(
        "term:*",
        "the desktop's single-terminal spike page, never a hosted session",
    ),
    outside("pty:*", "the desktop's single-terminal spike page's input"),
    outside("probe:*", "the desktop's terminal fidelity diagnostics"),
    outside(
        "content:artifactConsole",
        "a line from an HTML artifact's frame, which the client renders",
    ),
    outside(
        "hostLink:*",
        "a Floti page's own connection to the host, whose protocol frames the desktop's main process pipes to a bridge and never reads",
    ),
    outside(
        "remoteHosts:*",
        "where each host on another computer stands with this device: connected, retrying, its key changed since the client pinned it, or its transport's last line, which the client's main process learns from its own links to those hosts and tells only its own window; and adding one, which the client's main process does by connecting to it through the user's own ssh or command, after reading the Host names of this computer's ssh config",
    ),
    outside(
        "forwards:*",
        "a port a session on another computer listens on, forwarded to the client's own loopback: the client's main process listens there and carries each connection to that host on a sessions:port stream",
    ),
    outside(
        "ownSettings:*",
        "the settings the client keeps for itself: its window, theme, terminal and browser preferences, the programs it picked, which its main process tells the host, and its panels' places, which are kept per device and never reach the host",
    ),
    outside(
        "walkthrough:*",
        "the client's own guided first run: its main process closes the setup window and opens the shell, or opens the setup window again, and keeps the step in the client's own settings",
    ),
    outside(
        "ownApp:info",
        "the client's own build, data folder and runtime versions",
    ),
    outside(
        "ownLog:*",
        "the client's own log, which its main process writes on its machine beside the host's; a session reads it with desktop_log, which the client's window answers over agentDesktop:*",
    ),
    outside(
        "artifactView:*",
        "a picture of the part of the client's own window that shows an artifact's page, taken by its main process; the window sends the host what it took over artifacts:picture",
    ),
    outside(
        "ownArrangements:*",
        "where the panels of each session stand on this device, which its main process keeps in desktop.db and only the client's window reads",
    ),
    outside(
        "ownData:*",
        "where the copy of the client's own database into the host stands: only the client's main process reads that database, and it sends the rows over carry:*",
    ),
    outside(
        "profileDialog:*",
        "the client's own dialogs for exporting and importing a profile, and the file it writes or reads on its machine; the profile itself is the host's",
    ),
    outside(
        "windowSessions:*",
        "what the client's main process keeps of its sessions for its window: the OS notification for an exit nobody saw, the question before it quits with sessions running, the count before it stops the host, what restarting this PC's host for an update ends and the restart itself, which the client's main process sends in place of a hello through a bridge of its own, and the pane layout its last run saved; every client sees every session, and which have a tab is each device's own",
    ),
];

/// ipc.ts channels the protocol declares under a backend-neutral name, as
/// `(ipc.ts channel, protocol channel)`.
pub const RENAMED: &[(&str, &str)] = &[];

/// Where one ipc.ts channel went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Declared in the protocol under this name.
    Declared(&'static str),
    /// The client-to-host direction of this stream channel.
    CarriedOnStream(&'static str),
    ClientOnly(&'static Outside),
}

/// Where the ipc.ts channel `name` went in `catalogue`, or `None` when it
/// went nowhere: the protocol neither declares it nor lists it as
/// client-only.
pub fn placement(catalogue: &Catalogue, name: &str) -> Option<Placement> {
    if let Some(decl) = catalogue.get(name) {
        return Some(Placement::Declared(decl.name()));
    }
    if let Some(decl) = RENAMED
        .iter()
        .find(|(ipc, _)| *ipc == name)
        .and_then(|(_, renamed)| catalogue.get(renamed))
    {
        return Some(Placement::Declared(decl.name()));
    }
    if let Some(decl) = CARRIED_ON_STREAMS
        .iter()
        .find(|(input, _)| *input == name)
        .and_then(|(_, stream)| catalogue.get(stream))
    {
        return Some(Placement::CarriedOnStream(decl.name()));
    }
    CLIENT_ONLY
        .iter()
        .find(|entry| entry.covers(name))
        .map(Placement::ClientOnly)
}

/// Declared channels that a client-only entry covers. The protocol describes
/// the host, so this is empty.
pub fn declared_client_only(catalogue: &Catalogue) -> Vec<&'static str> {
    catalogue
        .channels()
        .map(|decl| decl.name())
        .filter(|name| CLIENT_ONLY.iter().any(|entry| entry.covers(name)))
        .collect()
}
