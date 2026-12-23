//! Claude Code's commands.
//!
//! The built-in ones, its bundled skills among them, are those of its commands
//! reference (<https://code.claude.com/docs/en/commands>) that every tested
//! version has for every user: one that a plan, a platform or a later version
//! brings is left out, as are those it hides or has removed. One is said to
//! open a screen where the reference, or the page on what it does, gives it a
//! menu, a dialog or a view, also one it shows only at times: `/add-dir` and
//! `/cd` ask to trust a folder, `/background` and `/exit` ask what becomes of
//! running work, and `/remote-control` asks once and then has a status panel.

use std::path::{Path, PathBuf};

use floti_protocol::channels::workspace::EffectiveEntry;

use super::ClaudeCodeBackend;
use crate::agent::commands::{AgentCommands, BuiltIn, FromFile, flag};
use crate::agent::config_listing::read_head;
use crate::agent_config::EffectiveInput;

const BUILT_IN: &[BuiltIn] = &[
    BuiltIn::opens("add-dir", "Add a working directory"),
    BuiltIn::acts("agents", "Say how to manage subagents"),
    BuiltIn::opens(
        "autocompact",
        "Set how full the context gets before compacting",
    ),
    BuiltIn::opens("background", "Detach the session to run in the background").or(&["bg"]),
    BuiltIn::acts("batch", "Split a large change into parallel units"),
    BuiltIn::acts("branch", "Branch the conversation to try another direction"),
    BuiltIn::opens("btw", "Ask a side question outside the conversation"),
    BuiltIn::opens("bug", "Report a bug or share the conversation").or(&["share"]),
    BuiltIn::opens("cd", "Move the session to another directory"),
    BuiltIn::opens("chrome", "Configure Claude in Chrome"),
    BuiltIn::acts("claude-api", "Load the Claude API reference"),
    BuiltIn::acts("clear", "Start a new conversation with empty context").or(&["reset", "new"]),
    BuiltIn::acts("code-review", "Review a diff for correctness bugs")
        .or(&["review", "ship:review"]),
    BuiltIn::acts("color", "Set the prompt bar's color"),
    BuiltIn::acts("compact", "Summarize the conversation to free context"),
    BuiltIn::opens("config", "Open settings").or(&["settings"]),
    BuiltIn::opens("context", "Show what fills the context"),
    BuiltIn::opens("copy", "Copy a response to the computer's clipboard"),
    BuiltIn::acts("dataviz", "Design guidance for charts and dashboards"),
    BuiltIn::acts("debug", "Turn on debug logging and troubleshoot"),
    BuiltIn::acts(
        "deep-research",
        "Research a question on the web, with sources",
    ),
    BuiltIn::opens("diff", "Review the working tree's changes"),
    BuiltIn::acts("doctor", "Check the setup and propose fixes").or(&["checkup"]),
    BuiltIn::opens("effort", "Set the effort level"),
    BuiltIn::opens("exit", "Exit Claude Code").or(&["quit"]),
    BuiltIn::opens("export", "Export the conversation as text"),
    BuiltIn::opens("fast", "Turn fast mode on or off"),
    BuiltIn::opens("feedback", "Send feedback about Claude Code"),
    BuiltIn::acts(
        "fewer-permission-prompts",
        "Allow the read-only tools you use often",
    ),
    BuiltIn::acts("fork", "Copy the conversation into a background session"),
    BuiltIn::acts("goal", "Keep working until a condition is met"),
    BuiltIn::opens("help", "Show help and the commands there are"),
    BuiltIn::opens("hooks", "View the hooks"),
    BuiltIn::opens("ide", "Manage IDE integrations"),
    BuiltIn::opens("import", "Bring config from another agent's CLI"),
    BuiltIn::acts("init", "Write a CLAUDE.md for the project"),
    BuiltIn::acts("insights", "Report on your recent sessions"),
    BuiltIn::opens(
        "install-github-app",
        "Install the Claude GitHub app for a repository",
    ),
    BuiltIn::opens("keybindings", "Open the keyboard shortcuts file"),
    BuiltIn::opens("login", "Sign in"),
    BuiltIn::acts("logout", "Sign out"),
    BuiltIn::acts("loop", "Run a prompt again and again").or(&["proactive"]),
    BuiltIn::opens("mcp", "Manage MCP servers"),
    BuiltIn::opens("memory", "Edit the memory files"),
    BuiltIn::opens("mobile", "Show a code to download the Claude app").or(&["ios", "android"]),
    BuiltIn::opens("model", "Switch the model"),
    BuiltIn::opens("output-style", "List the output styles or switch to one"),
    BuiltIn::opens("permissions", "Manage what tools may do").or(&["allowed-tools"]),
    BuiltIn::acts("plan", "Write a plan before starting work"),
    BuiltIn::opens("plugin", "Manage plugins"),
    BuiltIn::opens("powerup", "Learn features in short lessons"),
    BuiltIn::acts("recap", "Summarize the session in a line"),
    BuiltIn::opens("release-notes", "Read what each version changed"),
    BuiltIn::acts("reload-plugins", "Reload the plugins"),
    BuiltIn::acts("reload-skills", "Look for new skills and commands"),
    BuiltIn::opens("remote-control", "Reach the session from claude.ai").or(&["rc"]),
    BuiltIn::opens("remote-env", "Choose the environment of cloud sessions"),
    BuiltIn::acts("rename", "Rename the session"),
    BuiltIn::opens("resume", "Resume another conversation").or(&["continue"]),
    BuiltIn::opens("rewind", "Go back to an earlier point").or(&["checkpoint", "undo"]),
    BuiltIn::acts("run", "Launch the app to see a change working"),
    BuiltIn::acts(
        "run-skill-generator",
        "Teach /run and /verify to launch the project",
    ),
    BuiltIn::opens("sandbox", "Turn the sandbox on or off"),
    BuiltIn::acts("schedule", "Schedule a cloud task").or(&["routines"]),
    BuiltIn::acts("security-review", "Review the branch for security problems"),
    BuiltIn::acts("ship", "Open a pull request, review it and watch it"),
    BuiltIn::acts("simplify", "Clean up the changed code"),
    BuiltIn::opens("skills", "List the skills"),
    BuiltIn::opens("status", "Show the version, model and account"),
    BuiltIn::acts("statusline", "Set up the status line"),
    BuiltIn::acts("steward", "Watch an open pull request and push fixes").or(&["ship:steward"]),
    BuiltIn::acts("stop", "Stop the background session"),
    BuiltIn::acts("subtask", "Start a background subagent that reports here"),
    BuiltIn::opens("tasks", "View and manage background work").or(&["bashes"]),
    BuiltIn::acts(
        "team-onboarding",
        "Write an onboarding guide from your usage",
    ),
    BuiltIn::acts("terminal-setup", "Set up Shift+Enter for new lines"),
    BuiltIn::opens("theme", "Change the color theme"),
    BuiltIn::acts("tui", "Set how the terminal is drawn"),
    BuiltIn::acts("update-config", "Change settings.json as you describe"),
    BuiltIn::opens("usage", "Show plan limits and cost").or(&["cost", "stats"]),
    BuiltIn::acts("verify", "Confirm a change by running the app"),
    BuiltIn::acts("voice", "Turn voice dictation on or off"),
    BuiltIn::opens("workflows", "Watch and manage running workflows"),
];

/// Where a config folder keeps commands and skills.
const PLACES: [&str; 2] = ["commands", "skills"];

impl AgentCommands for ClaudeCodeBackend {
    fn built_in(&self) -> &'static [BuiltIn] {
        BUILT_IN
    }

    /// `user-invocable: false` keeps a skill for the agent alone.
    fn typed(&self, _: FromFile, entry: &EffectiveEntry) -> Option<String> {
        (flag(&read_head(Path::new(&entry.path)), "user-invocable") != Some(false))
            .then(|| entry.invocation.clone())
    }

    fn folders(&self, input: &EffectiveInput) -> Vec<PathBuf> {
        let config_dir = &self.settings().config_dir;
        let user = PLACES.iter().map(|place| config_dir.join(place));
        let projects = std::iter::once(&input.cwd)
            .chain(&input.overlays)
            .flat_map(|project| {
                PLACES
                    .iter()
                    .map(|place| project.join(".claude").join(place))
                    .chain([project.join(".agents").join("skills")])
            });
        user.chain(projects).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::commands::tests::{assert_well_formed, entry, opening};
    use crate::testkit::TestDirs;

    #[test]
    fn its_own_commands_are_well_formed_and_these_open_a_screen() {
        assert_well_formed(BUILT_IN);
        assert_eq!(
            opening(BUILT_IN),
            [
                "add-dir",
                "autocompact",
                "background",
                "btw",
                "bug",
                "cd",
                "chrome",
                "config",
                "context",
                "copy",
                "diff",
                "effort",
                "exit",
                "export",
                "fast",
                "feedback",
                "help",
                "hooks",
                "ide",
                "import",
                "install-github-app",
                "keybindings",
                "login",
                "mcp",
                "memory",
                "mobile",
                "model",
                "output-style",
                "permissions",
                "plugin",
                "powerup",
                "release-notes",
                "remote-control",
                "remote-env",
                "resume",
                "rewind",
                "sandbox",
                "skills",
                "status",
                "tasks",
                "theme",
                "usage",
                "workflows",
            ]
        );
    }

    #[test]
    fn a_skill_that_is_not_for_the_user_has_nothing_to_type() {
        let dirs = TestDirs::new();
        let backend = crate::agent_config::test_backend(&dirs);
        let folder = dirs.folder("skills");
        let typed = |name: &str, frontmatter: &str| {
            let file = folder.join(format!("{name}.md"));
            std::fs::write(&file, format!("---\n{frontmatter}\n---\nbody\n")).unwrap();
            backend.typed(FromFile::Skill, &entry(name, &file))
        };
        assert_eq!(typed("background", "user-invocable: false"), None);
        assert_eq!(typed("ship", "user-invocable: true"), Some("ship".into()));
        // This one keeps it from the agent, not from the user.
        assert_eq!(
            typed("deploy", "disable-model-invocation: true"),
            Some("deploy".into())
        );
    }
}
