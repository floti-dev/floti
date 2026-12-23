//! Antigravity's commands.
//!
//! The built-in ones are those of agy's command reference
//! (<https://antigravity.google/docs/cli/reference>), but the one it says was
//! removed and those only paid plans have. One is said to open a screen where
//! the reference, or the command's own page, gives it a panel, a picker, a
//! viewer or an editor, or has it show or browse something, also where only one
//! form of it does (`/swarm board`).

use std::path::{Path, PathBuf};

use floti_protocol::channels::workspace::EffectiveEntry;

use super::{AntigravityBackend, config};
use crate::agent::commands::{AgentCommands, BuiltIn, FromFile, flag};
use crate::agent::config_listing::read_head;
use crate::agent_config::EffectiveInput;

const BUILT_IN: &[BuiltIn] = &[
    BuiltIn::acts("add-dir", "Add a directory to the workspace"),
    BuiltIn::opens("agents", "Switch agents and watch subagents"),
    BuiltIn::acts("agy-customizations", "Build or fix customizations"),
    BuiltIn::acts("antigravity-guide", "Answer a question from the docs"),
    BuiltIn::opens("artifact", "Review artifacts"),
    BuiltIn::acts("boost", "Reason deeply with several agents"),
    BuiltIn::acts("browser", "Give a task to a browser subagent"),
    BuiltIn::opens("btw", "Ask a side question"),
    BuiltIn::opens("changelog", "Read the release notes"),
    BuiltIn::acts("clear", "Start again with empty context").or(&["new"]),
    BuiltIn::acts("compact", "Summarize the conversation to free context"),
    BuiltIn::opens("config", "Open settings").or(&["settings"]),
    BuiltIn::opens("context", "Show what fills the context"),
    BuiltIn::acts("copy", "Copy a response to the computer's clipboard"),
    BuiltIn::opens("credentials", "Manage remote agents' secrets").or(&["creds"]),
    BuiltIn::opens("credits", "Show the AI credits left"),
    BuiltIn::acts("detach", "Detach from the shared server"),
    BuiltIn::opens("diff", "Review changes, turns and commits"),
    BuiltIn::opens("effort", "Set the model's reasoning effort"),
    BuiltIn::acts("exit", "Exit Antigravity").or(&["quit"]),
    BuiltIn::opens("feedback", "Send feedback"),
    BuiltIn::acts("fork", "Branch into a new parallel session").or(&["branch"]),
    BuiltIn::acts("goal", "Work until a goal is verified complete"),
    BuiltIn::acts("grill-me", "Be interviewed before the work starts"),
    BuiltIn::opens("help", "List the commands and shortcuts"),
    BuiltIn::opens("hooks", "Browse the hooks"),
    BuiltIn::opens("keybindings", "Edit the keyboard shortcuts"),
    BuiltIn::acts("learn", "Turn corrections into rules or skills"),
    BuiltIn::acts("logout", "Sign out"),
    BuiltIn::opens("mcp", "Manage MCP servers"),
    BuiltIn::acts(
        "migrate-agent-settings",
        "Bring settings from other agent CLIs",
    ),
    BuiltIn::opens("model", "Choose the model"),
    BuiltIn::acts("open", "Open a file in the computer's editor"),
    BuiltIn::opens("permissions", "Manage what tools may do"),
    BuiltIn::acts("plan", "Draft a plan to review"),
    BuiltIn::opens("plugin", "Manage plugins").or(&["plugins"]),
    BuiltIn::opens("projects", "Create and edit projects"),
    BuiltIn::acts("remote-control", "Turn Remote Control on or off"),
    BuiltIn::acts("rename", "Rename the session"),
    BuiltIn::opens("resume", "Open another conversation").or(&["switch", "conversation"]),
    BuiltIn::opens("rewind", "Go back to an earlier message").or(&["undo"]),
    BuiltIn::acts("schedule", "Wake the agent later or on a schedule"),
    BuiltIn::opens("skills", "Browse the skills"),
    BuiltIn::opens("statusline", "Customize the status bar"),
    BuiltIn::opens("swarm", "Run named workers and a verifier"),
    BuiltIn::opens("tasks", "View background tasks"),
    BuiltIn::opens("theme", "Choose the color scheme"),
    BuiltIn::acts("thinking", "Show or hide the model's thinking"),
    BuiltIn::acts("title", "Set the terminal's title"),
    BuiltIn::opens("usage", "Show the model quota used").or(&["quota"]),
    BuiltIn::acts("voice", "Talk or dictate"),
];

impl AgentCommands for AntigravityBackend {
    fn built_in(&self) -> &'static [BuiltIn] {
        BUILT_IN
    }

    /// `disable-slash-command: true` keeps a skill for the agent alone.
    fn typed(&self, _: FromFile, entry: &EffectiveEntry) -> Option<String> {
        (flag(&read_head(Path::new(&entry.path)), "disable-slash-command") != Some(true))
            .then(|| entry.invocation.clone())
    }

    fn folders(&self, input: &EffectiveInput) -> Vec<PathBuf> {
        config::skill_folders(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::antigravity::AntigravitySettings;
    use crate::agent::commands::tests::{assert_well_formed, entry, opening};
    use crate::testkit::TestDirs;

    #[test]
    fn its_own_commands_are_well_formed_and_these_open_a_screen() {
        assert_well_formed(BUILT_IN);
        assert_eq!(
            opening(BUILT_IN),
            [
                "agents",
                "artifact",
                "btw",
                "changelog",
                "config",
                "context",
                "credentials",
                "credits",
                "diff",
                "effort",
                "feedback",
                "help",
                "hooks",
                "keybindings",
                "mcp",
                "model",
                "permissions",
                "plugin",
                "projects",
                "resume",
                "rewind",
                "skills",
                "statusline",
                "swarm",
                "tasks",
                "theme",
                "usage",
            ]
        );
    }

    #[test]
    fn a_skill_that_is_not_for_the_user_has_nothing_to_type() {
        let dirs = TestDirs::new();
        let backend = AntigravityBackend::new(AntigravitySettings {
            program: "floti-no-such-agy".into(),
            leading_args: Vec::new(),
            home: dirs.home.clone(),
            state_dir: dirs.folder("agy state"),
            pass_state_dir: true,
            search_after: Vec::new(),
            path: None,
            ask_within: crate::agent::ask::ASK_WITHIN,
        });
        let file = dirs.folder("skills").join("SKILL.md");
        let typed = |frontmatter: &str| {
            std::fs::write(&file, format!("---\n{frontmatter}\n---\nbody\n")).unwrap();
            backend.typed(FromFile::Skill, &entry("tidy", &file))
        };
        assert_eq!(typed("disable-slash-command: true"), None);
        assert_eq!(typed("disable-slash-command: false"), Some("tidy".into()));
    }
}
