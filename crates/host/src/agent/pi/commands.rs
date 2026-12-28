//! What Pi takes behind a `/`: the commands of its TUI, and those it lists
//! itself, of its extensions, prompt templates and skills. A running session's
//! are in its note ([`super::note`]). For one that has ended they are read
//! from where Pi finds templates and skills; what its extensions and packages
//! add is not known then.

use std::path::{Path, PathBuf};

use floti_protocol::channels::sessions::SessionCommand;

use super::{PiSettings, note};
use crate::agent::commands::BuiltIn;
use crate::agent::config_listing::{frontmatter_field, read_head};
use crate::agent::live::LaunchedWith;

/// The commands of Pi's TUI, and those of the extensions it comes with.
pub(super) const BUILT_IN: &[BuiltIn] = &[
    BuiltIn::opens("settings", "Change Pi's settings"),
    BuiltIn::opens("model", "Choose the model"),
    BuiltIn::opens("thinking", "Set the thinking level"),
    BuiltIn::opens("scoped-models", "Choose the models Ctrl+P switches between"),
    BuiltIn::acts("compact", "Compact the conversation"),
    BuiltIn::acts("new", "Start a new conversation"),
    BuiltIn::opens("resume", "Reopen another conversation"),
    BuiltIn::opens("tree", "Go back in the conversation"),
    BuiltIn::opens("fork", "Fork from an earlier message"),
    BuiltIn::acts("clone", "Copy the conversation and go on in the copy"),
    BuiltIn::acts("name", "Name the conversation"),
    BuiltIn::opens("session", "Show the conversation's file and use"),
    BuiltIn::acts("export", "Export the conversation to a file"),
    BuiltIn::opens("import", "Open a conversation from a file"),
    BuiltIn::opens("share", "Share the conversation by a link"),
    BuiltIn::acts("copy", "Copy the last answer"),
    BuiltIn::acts(
        "reload",
        "Load extensions, skills, prompts and context again",
    ),
    BuiltIn::opens("mcp", "Manage the MCP servers"),
    BuiltIn::opens("llama", "Manage local models"),
    BuiltIn::opens("trust", "Decide whether to trust the project"),
    BuiltIn::opens("login", "Sign in to a provider"),
    BuiltIn::opens("logout", "Sign out of a provider"),
    BuiltIn::opens("hotkeys", "Show the keys"),
    BuiltIn::opens("changelog", "Show what changed in Pi"),
    BuiltIn::opens("bug", "Report a bug to Pi's developers"),
    BuiltIn::acts("quit", "Quit Pi"),
];

/// How deep a folder of skills is looked into.
const DEEPEST: usize = 6;

/// How much of a template's first line stands for its description.
const LINE_CHARS: usize = 60;

/// The commands of `launched`'s extensions, templates and skills.
pub(super) fn given(settings: &PiSettings, launched: &LaunchedWith) -> Vec<SessionCommand> {
    match launched.folder.as_deref().and_then(note::read) {
        Some(note) => note
            .commands
            .into_iter()
            .map(|command| typed(command.name, command.description))
            .collect(),
        None => on_disk(settings, launched),
    }
}

fn typed(name: String, description: Option<String>) -> SessionCommand {
    SessionCommand {
        name,
        aliases: Vec::new(),
        description,
        opens_screen: false,
    }
}

/// The templates and skills where Pi looks for them, in its order.
fn on_disk(settings: &PiSettings, launched: &LaunchedWith) -> Vec<SessionCommand> {
    let project = launched.cwd.join(".pi");
    let mut found = Vec::new();
    for folder in [&project, &settings.agent_dir] {
        templates(&folder.join("prompts"), &mut found);
    }
    skills(&project.join("skills"), true, 0, &mut found);
    for folder in up_to_the_repository(&launched.cwd) {
        skills(&folder.join(".agents").join("skills"), false, 0, &mut found);
    }
    skills(&settings.agent_dir.join("skills"), true, 0, &mut found);
    let shared = settings.home.join(".agents").join("skills");
    skills(&shared, false, 0, &mut found);
    for pair in launched.argv.windows(2) {
        if pair[0] == "--skill" {
            skills(Path::new(&pair[1]), true, 0, &mut found);
        }
    }
    found
}

/// `cwd` and the folders above it, up to the repository's root.
fn up_to_the_repository(cwd: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for folder in cwd.ancestors() {
        folders.push(folder.to_path_buf());
        if folder.join(".git").exists() {
            break;
        }
    }
    folders
}

/// The files and folders in `folder`, by name.
fn entries_in(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut entries: Vec<(String, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .collect();
    entries.sort();
    entries
}

/// Adds the prompt templates in `folder`, each typed by its file's name.
fn templates(folder: &Path, found: &mut Vec<SessionCommand>) {
    for (name, path) in entries_in(folder) {
        let Some(name) = name.strip_suffix(".md").filter(|_| path.is_file()) else {
            continue;
        };
        let head = read_head(&path);
        let description = frontmatter_field(&head, "description").or_else(|| first_line(&head));
        found.push(typed(name.to_owned(), description));
    }
}

/// The first line of a template under its frontmatter, cut as Pi cuts it.
fn first_line(head: &str) -> Option<String> {
    let mut lines = head.trim_start_matches('\u{feff}').lines().peekable();
    if lines.next_if(|line| line.trim() == "---").is_some() {
        lines.find(|line| line.trim() == "---")?;
    }
    let line = lines.map(str::trim).find(|line| !line.is_empty())?;
    let cut: String = line.chars().take(LINE_CHARS).collect();
    Some(if cut.len() < line.len() {
        format!("{cut}...")
    } else {
        cut
    })
}

/// Adds the skills in `folder`: the folder itself where it holds a
/// `SKILL.md`, else those in it, and with `with_files` its Markdown files.
fn skills(folder: &Path, with_files: bool, depth: usize, found: &mut Vec<SessionCommand>) {
    let own = folder.join("SKILL.md");
    if own.is_file() {
        found.extend(skill(&own, folder.file_name()));
        return;
    }
    for (name, path) in entries_in(folder) {
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            if depth < DEEPEST {
                skills(&path, false, depth + 1, found);
            }
        } else if with_files && name.ends_with(".md") {
            found.extend(skill(&path, path.file_stem()));
        }
    }
}

/// The skill in `file`, called `name` where it does not name itself. Pi loads
/// none without a description.
fn skill(file: &Path, name: Option<&std::ffi::OsStr>) -> Option<SessionCommand> {
    let head = read_head(file);
    let description = frontmatter_field(&head, "description")?;
    let name = frontmatter_field(&head, "name").or_else(|| Some(name?.to_str()?.to_owned()))?;
    Some(typed(format!("skill:{name}"), Some(description)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::commands::tests::{assert_well_formed, opening};
    use crate::testkit::{FakePi, TestDirs};

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn told(commands: &[SessionCommand]) -> Vec<(&str, Option<&str>)> {
        commands
            .iter()
            .map(|one| (one.name.as_str(), one.description.as_deref()))
            .collect()
    }

    #[test]
    fn the_built_in_commands_are_well_formed_and_those_that_act_are_known() {
        assert_well_formed(BUILT_IN);
        let opening = opening(BUILT_IN);
        let acting: Vec<&str> = BUILT_IN
            .iter()
            .map(|command| command.name)
            .filter(|name| !opening.contains(name))
            .collect();
        assert_eq!(
            acting,
            [
                "compact", "new", "clone", "name", "export", "copy", "reload", "quit"
            ]
        );
    }

    #[test]
    fn a_running_sessions_commands_are_those_pi_lists() {
        let dirs = TestDirs::new();
        let fake = FakePi::install(&dirs);
        let folder = dirs.folder("a launch");
        let launched = LaunchedWith {
            cwd: dirs.folder("my project"),
            argv: Vec::new(),
            folder: Some(folder.clone()),
        };
        put(&launched.cwd.join(".pi/prompts/draft.md"), "Write it.");
        let listed = || given(&fake.settings(), &launched);
        // Until Pi has said them, those on disk.
        assert_eq!(told(&listed()), [("draft", Some("Write it."))]);
        put(
            &note::file_in(&folder),
            r#"{"version":1,"sessionId":"x","contextTokens":null,"contextWindow":null,
                "commands":[{"name":"deploy","source":"extension"},
                {"name":"skill:ship","description":"Ships.","source":"skill"}]}"#,
        );
        assert_eq!(
            told(&listed()),
            [("deploy", None), ("skill:ship", Some("Ships."))]
        );
    }

    #[test]
    fn an_ended_sessions_commands_are_read_from_where_pi_finds_them() {
        let dirs = TestDirs::new();
        let fake = FakePi::install(&dirs);
        let repository = dirs.folder("repository");
        std::fs::create_dir_all(repository.join(".git")).unwrap();
        let cwd = repository.join("app");
        let given_folder = dirs.folder("given");
        let skill = |name: &str| format!("---\nname: {name}\ndescription: Does {name}.\n---\n");
        put(
            &cwd.join(".pi/prompts/review.md"),
            "---\ndescription: Reviews.\n---\nLook.",
        );
        put(
            &fake.agent_dir().join("prompts/long.md"),
            &format!("\n{}\nmore", "é".repeat(61)),
        );
        put(&cwd.join(".pi/skills/one/SKILL.md"), &skill("one"));
        put(
            &repository.join(".agents/skills/in/two/SKILL.md"),
            &skill("two"),
        );
        put(&repository.join(".agents/skills/readme.md"), &skill("no"));
        put(&fake.agent_dir().join("skills/three.md"), &skill("three"));
        put(
            &fake.agent_dir().join("skills/bare/SKILL.md"),
            "No description.",
        );
        put(
            &dirs.home.join(".agents/skills/four/SKILL.md"),
            &skill("four"),
        );
        put(&given_folder.join("five/SKILL.md"), &skill("five"));
        // Above the repository, which Pi does not look into.
        put(
            &dirs.root().join(".agents/skills/six/SKILL.md"),
            &skill("six"),
        );
        let launched = LaunchedWith {
            cwd,
            argv: ["pi", "--skill", given_folder.to_str().unwrap()]
                .map(str::to_owned)
                .into(),
            folder: None,
        };
        let listed = given(&fake.settings(), &launched);
        assert_eq!(
            told(&listed),
            [
                ("review", Some("Reviews.")),
                ("long", Some(format!("{}...", "é".repeat(60)).as_str())),
                ("skill:one", Some("Does one.")),
                ("skill:two", Some("Does two.")),
                ("skill:three", Some("Does three.")),
                ("skill:four", Some("Does four.")),
                ("skill:five", Some("Does five.")),
            ]
        );
    }
}
