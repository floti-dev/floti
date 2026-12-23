//! Codex's commands.
//!
//! The built-in ones are those of its own list
//! (`codex-rs/tui/src/slash_command.rs`) in the first and the last version
//! Floti was tested with, but its debugging commands, those its own menu hides
//! and those only some platforms, builds or accounts have. What it does with
//! each (`chatwidget/slash_dispatch.rs`) says which open a picker, a prompt or
//! a screen, also those that do only at times: `/new` and `/fork` ask for a
//! checkout where Codex can make a worktree. What only prints into the terminal
//! (`/status`) counts as one, as Codex records none of it.
//!
//! A prompt file is typed `/prompts:<name>`. A skill is not a command: it is
//! mentioned as `$<name>`, or picked in `/skills`, so none is listed.
//!
//! No built-in command reaches Codex's rollouts, so its own memory of the
//! latest ones picked is read beside them: `slash_command_usage.json`, a list
//! of names and nothing else.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use floti_protocol::channels::workspace::EffectiveEntry;

use super::CodexBackend;
use crate::agent::commands::{AgentCommands, BuiltIn, FromFile, Remembered};
use crate::agent_config::EffectiveInput;

/// Codex's memory of the commands picked, in its config folder.
const USAGE_FILE: &str = "slash_command_usage.json";

/// The most read of it, as Codex itself reads.
const MAX_USAGE: u64 = 1024 * 1024;

const BUILT_IN: &[BuiltIn] = &[
    BuiltIn::opens("agents", "Open the agent command center"),
    BuiltIn::opens("archive", "Archive this session"),
    BuiltIn::opens("btw", "Start a side conversation").or(&["side"]),
    BuiltIn::acts("cd", "Change the current working directory"),
    BuiltIn::acts("clear", "Clear the terminal and start a new chat"),
    BuiltIn::acts("compact", "Summarize the conversation to free context"),
    BuiltIn::opens("config", "Configure Codex preferences"),
    BuiltIn::opens("copy", "Copy the last response or part of it"),
    BuiltIn::opens("daemon", "Manage the local background server"),
    BuiltIn::opens("delete", "Permanently delete this session"),
    BuiltIn::opens("diff", "Show the git diff, untracked files included"),
    BuiltIn::acts("exit", "Exit Codex").or(&["quit"]),
    BuiltIn::opens("experimental", "Toggle experimental features"),
    BuiltIn::opens("export", "Export the conversation as markdown"),
    BuiltIn::opens("feedback", "Send logs to maintainers"),
    BuiltIn::opens("fork", "Fork the current chat"),
    BuiltIn::opens("goal", "Set or view the goal for a long-running task"),
    BuiltIn::opens("hooks", "View and manage lifecycle hooks"),
    BuiltIn::acts("ide", "Include context from your IDE"),
    BuiltIn::opens("import", "Import setup and chats from Claude Code"),
    BuiltIn::acts("init", "Create an AGENTS.md file"),
    BuiltIn::opens("keymap", "Remap shortcuts"),
    BuiltIn::acts("logout", "Log out of Codex"),
    BuiltIn::opens("mcp", "List MCP tools"),
    BuiltIn::opens("memories", "Configure memory use and generation"),
    BuiltIn::opens("mention", "Mention a file"),
    BuiltIn::opens("model", "Choose the model and reasoning effort"),
    BuiltIn::opens("new", "Start a new chat"),
    BuiltIn::opens("permissions", "Choose what Codex is allowed to do"),
    BuiltIn::acts("plan", "Switch to Plan mode"),
    BuiltIn::opens("plugins", "Browse plugins"),
    BuiltIn::opens("presets", "Run or save reusable prompts"),
    BuiltIn::opens("ps", "List background terminals"),
    BuiltIn::opens("pwd", "Show the current working directory").or(&["cwd"]),
    BuiltIn::acts("raw", "Toggle raw scrollback for copying"),
    BuiltIn::opens("rc", "Manage remote control").or(&["remote"]),
    BuiltIn::opens("recap", "Summarize the conversation now"),
    BuiltIn::opens("rename", "Rename the current thread"),
    BuiltIn::opens("resume", "Resume a saved chat"),
    BuiltIn::opens("review", "Review my current changes and find issues"),
    BuiltIn::opens("skills", "Browse and use skills"),
    BuiltIn::opens("status", "Show the configuration and token usage"),
    BuiltIn::opens("statusline", "Configure the status line"),
    BuiltIn::acts("stop", "Stop all background terminals").or(&["clean"]),
    BuiltIn::opens("subagents", "Switch between this session's subagents"),
    BuiltIn::opens("theme", "Choose a syntax highlighting theme"),
    BuiltIn::opens("title", "Configure the terminal title"),
    BuiltIn::opens("tui", "Choose the TUI mode for the next launch"),
    BuiltIn::opens("usage", "View account usage"),
    BuiltIn::acts("vim", "Toggle Vim mode"),
    BuiltIn::opens("warnings", "View retained warnings"),
];

impl AgentCommands for CodexBackend {
    fn built_in(&self) -> &'static [BuiltIn] {
        BUILT_IN
    }

    fn typed(&self, from: FromFile, entry: &EffectiveEntry) -> Option<String> {
        (from == FromFile::Command).then(|| format!("prompts:{}", entry.name))
    }

    fn folders(&self, _: &EffectiveInput) -> Vec<PathBuf> {
        vec![self.settings().config_dir.join("prompts")]
    }

    fn remembered(&self) -> Option<Remembered> {
        remembered(&self.settings().config_dir.join(USAGE_FILE))
    }
}

/// The commands `file` names, or `None` where there is nothing to read.
fn remembered(file: &Path) -> Option<Remembered> {
    let opened = std::fs::File::open(file).ok()?;
    let at_ms = opened
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis();
    let mut text = String::new();
    opened.take(MAX_USAGE).read_to_string(&mut text).ok()?;
    Some(Remembered {
        names: serde_json::from_str(&text).ok()?,
        at_ms: u64::try_from(at_ms).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::codex::CodexSettings;
    use crate::agent::commands::tests::{assert_well_formed, entry, opening};
    use crate::testkit::TestDirs;

    #[test]
    fn its_own_commands_are_well_formed_and_these_open_a_screen() {
        assert_well_formed(BUILT_IN);
        assert_eq!(
            opening(BUILT_IN),
            [
                "agents",
                "archive",
                "btw",
                "config",
                "copy",
                "daemon",
                "delete",
                "diff",
                "experimental",
                "export",
                "feedback",
                "fork",
                "goal",
                "hooks",
                "import",
                "keymap",
                "mcp",
                "memories",
                "mention",
                "model",
                "new",
                "permissions",
                "plugins",
                "presets",
                "ps",
                "pwd",
                "rc",
                "recap",
                "rename",
                "resume",
                "review",
                "skills",
                "status",
                "statusline",
                "subagents",
                "theme",
                "title",
                "tui",
                "usage",
                "warnings",
            ]
        );
    }

    #[test]
    fn a_prompt_is_typed_by_its_full_name_and_a_skill_is_no_command() {
        let dirs = TestDirs::new();
        let backend = CodexBackend::new(CodexSettings {
            program: "floti-no-such-codex".into(),
            config_dir: dirs.folder("codex home"),
            pass_config_dir: true,
            search_first: Vec::new(),
            path: None,
            ask_within: crate::agent::ask::ASK_WITHIN,
        });
        let draft = entry("draft", Path::new("x"));
        assert_eq!(
            backend.typed(FromFile::Command, &draft).as_deref(),
            Some("prompts:draft")
        );
        assert_eq!(backend.typed(FromFile::Skill, &draft), None);
    }

    #[test]
    fn the_commands_it_remembers_are_read_and_a_file_that_is_not_that_is_none() {
        let dirs = TestDirs::new();
        let file = dirs.folder("codex").join(USAGE_FILE);
        assert_eq!(remembered(&file), None);
        std::fs::write(&file, r#"["model","status","model"]"#).unwrap();
        let read = remembered(&file).unwrap();
        assert_eq!(read.names, ["model", "status", "model"]);
        assert!(read.at_ms > 0);
        std::fs::write(&file, r#"{"model":2}"#).unwrap();
        assert_eq!(remembered(&file), None);
    }
}
