//! What OpenCode takes behind a `/`: the commands of its screen, and those it
//! lists itself, of its config, plugins and skills. A session's are in its note
//! ([`super::note`]), which outlives its run with the launch folder.

use std::path::PathBuf;

use floti_protocol::channels::sessions::SessionCommand;
use floti_protocol::channels::workspace::EffectiveEntry;

use super::{OpenCodeBackend, note};
use crate::agent::commands::{AgentCommands, BuiltIn, FromFile};
use crate::agent::live::LaunchedWith;
use crate::agent_config::EffectiveInput;

/// The commands of OpenCode's screen.
const BUILT_IN: &[BuiltIn] = &[
    BuiltIn::acts("new", "Start a new session"),
    BuiltIn::acts("clear", "Start a new session"),
    BuiltIn::opens("sessions", "Reopen another session").or(&["resume", "continue"]),
    BuiltIn::opens("open", "Open another project").or(&["projects", "project"]),
    BuiltIn::opens("models", "Choose the model"),
    BuiltIn::opens("variants", "Choose the effort").or(&["thinking", "effort"]),
    BuiltIn::opens("agents", "Choose the agent"),
    BuiltIn::acts("compact", "Compact the session"),
    BuiltIn::acts("undo", "Take back the last message and its changes"),
    BuiltIn::acts("redo", "Bring back what was undone"),
    BuiltIn::opens("rename", "Rename the session"),
    BuiltIn::opens("timeline", "Go to a message"),
    BuiltIn::opens("find", "Find in the session"),
    BuiltIn::opens("fork", "Fork the session"),
    BuiltIn::acts("copy", "Copy the last answer"),
    BuiltIn::opens("export", "Export the session"),
    BuiltIn::opens("diff", "Show the changes"),
    BuiltIn::opens("btw", "Ask something on the side").or(&["side"]),
    BuiltIn::opens("skills", "Choose a skill"),
    BuiltIn::opens("mcps", "Manage the MCP servers"),
    BuiltIn::opens("plugins", "Manage the plugins"),
    BuiltIn::opens("connect", "Sign in to a provider").or(&["login", "auth"]),
    BuiltIn::opens("usage", "Show the use of your plan"),
    BuiltIn::opens("stats", "Show statistics"),
    BuiltIn::opens("status", "Show the status"),
    BuiltIn::opens("settings", "Change OpenCode's settings"),
    BuiltIn::opens("themes", "Choose the theme"),
    BuiltIn::opens("worktrees", "Manage the worktrees"),
    BuiltIn::opens("editor", "Write the message in your editor"),
    BuiltIn::acts("reload", "Load the config again"),
    BuiltIn::opens("help", "Show the help"),
    BuiltIn::acts("exit", "Quit OpenCode").or(&["quit", "q"]),
];

impl AgentCommands for OpenCodeBackend {
    fn built_in(&self) -> &'static [BuiltIn] {
        BUILT_IN
    }

    fn given(&self, launched: &LaunchedWith) -> Option<Vec<SessionCommand>> {
        let note = launched.folder.as_deref().and_then(note::read);
        let listed = note.unwrap_or_default().commands.into_iter();
        Some(
            listed
                .map(|command| SessionCommand {
                    name: command.name,
                    aliases: Vec::new(),
                    description: command.description,
                    opens_screen: false,
                })
                .collect(),
        )
    }

    fn typed(&self, _: FromFile, _: &EffectiveEntry) -> Option<String> {
        None
    }

    fn folders(&self, _: &EffectiveInput) -> Vec<PathBuf> {
        Vec::new()
    }
}
