//! The commands an agent takes behind a `/`: those built into its CLI, which
//! its adapter declares, and those of its command and skill files, as a launch
//! would be given them. [`listed`] puts the two together and [`best_first`]
//! orders them for a person who begins to type one.

use std::collections::HashMap;
use std::path::PathBuf;

use floti_protocol::channels::sessions::SessionCommand;
use floti_protocol::channels::workspace::{EffectiveEntry, EffectiveView};

use super::config_listing::frontmatter_field;
use super::live::LaunchedWith;
use crate::agent_config::{EffectiveInput, compare_names};

/// A command built into an agent's CLI, in every version its adapter was
/// built against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltIn {
    /// What is typed for it, without the slash.
    pub name: &'static str,
    /// Other names it is typed by, counted as its use.
    pub aliases: &'static [&'static str],
    pub description: &'static str,
    /// Whether it can stop on something seen or answered only in the agent's
    /// terminal: a picker, a dialog or a page it draws there. One that does
    /// so only at times, or only without an argument, counts.
    pub opens_screen: bool,
}

impl BuiltIn {
    /// One that acts on the session, as its conversation goes on to show.
    pub const fn acts(name: &'static str, description: &'static str) -> Self {
        Self {
            name,
            aliases: &[],
            description,
            opens_screen: false,
        }
    }

    /// One that opens a screen in the terminal.
    pub const fn opens(name: &'static str, description: &'static str) -> Self {
        Self {
            opens_screen: true,
            ..Self::acts(name, description)
        }
    }

    pub const fn or(self, aliases: &'static [&'static str]) -> Self {
        Self { aliases, ..self }
    }
}

/// Which kind of file a command comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FromFile {
    Command,
    Skill,
}

/// The commands the agent itself remembers were used, latest last, with no
/// time of their own: `at_ms` is when the last of them was.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remembered {
    pub names: Vec<String>,
    pub at_ms: u64,
}

/// An agent's commands.
pub trait AgentCommands: Send + Sync {
    /// Those its CLI has by itself.
    fn built_in(&self) -> &'static [BuiltIn];

    /// What a person types after the slash for `entry`, or `None` for one
    /// they cannot call that way.
    fn typed(&self, from: FromFile, entry: &EffectiveEntry) -> Option<String>;

    /// The folders whose files decide what a launch for `input` has beside
    /// the built-in ones, there or not.
    fn folders(&self, input: &EffectiveInput) -> Vec<PathBuf>;

    /// The commands beside the built-in ones in the session `launched`, for
    /// an agent that lists them itself or whose files Floti does not list:
    /// `typed` and `folders` are then not asked. `None`, the default, has
    /// them read from its config files.
    fn given(&self, _launched: &LaunchedWith) -> Option<Vec<SessionCommand>> {
        None
    }

    /// The agent's own memory of the commands used, for an agent whose
    /// prompts do not hold them. Read only.
    fn remembered(&self) -> Option<Remembered> {
        None
    }
}

/// A command as it is listed, before it is in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub command: SessionCommand,
    pub built_in: bool,
}

/// A file's frontmatter field `key` as the yes or no it says, or `None` where
/// it says neither.
pub(crate) fn flag(head: &str, key: &str) -> Option<bool> {
    let value = frontmatter_field(head, key)?;
    let value = value.split(" #").next().unwrap_or_default().trim();
    match value.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

/// Every command `commands` has with the files `view` lists, each name once.
/// A file takes the place of a built-in command of its name, as it does in
/// the agent, and of another's alias.
pub fn listed(commands: &dyn AgentCommands, view: &EffectiveView) -> Vec<Listed> {
    let files = view
        .commands
        .iter()
        .map(|entry| (FromFile::Command, entry))
        .chain(view.skills.iter().map(|entry| (FromFile::Skill, entry)))
        .filter_map(|(from, entry)| {
            let name = commands.typed(from, entry)?;
            // A space ends a command's name, so such a one cannot be typed.
            (!name.is_empty() && !name.contains(char::is_whitespace)).then(|| Listed {
                command: SessionCommand {
                    name,
                    aliases: Vec::new(),
                    description: entry.description.clone(),
                    opens_screen: false,
                },
                built_in: false,
            })
        });
    once_each(files.chain(built_in_of(commands)))
}

/// Every command `commands` has with those it was `given`, each name once. A
/// built-in command is the one that runs by its name.
pub fn listed_with(commands: &dyn AgentCommands, given: Vec<SessionCommand>) -> Vec<Listed> {
    let given = given
        .into_iter()
        .filter(|command| !command.name.is_empty() && !command.name.contains(char::is_whitespace))
        .map(|command| Listed {
            command,
            built_in: false,
        });
    once_each(built_in_of(commands).chain(given))
}

fn built_in_of(commands: &dyn AgentCommands) -> impl Iterator<Item = Listed> {
    commands.built_in().iter().map(|command| Listed {
        command: SessionCommand {
            name: command.name.to_owned(),
            aliases: command
                .aliases
                .iter()
                .map(|&alias| alias.to_owned())
                .collect(),
            description: Some(command.description.to_owned()),
            opens_screen: command.opens_screen,
        },
        built_in: true,
    })
}

/// The first of `all` by each name, without the aliases another has as its
/// name.
fn once_each(all: impl Iterator<Item = Listed>) -> Vec<Listed> {
    let mut seen = std::collections::HashSet::new();
    let mut all: Vec<Listed> = all
        .filter(|one| seen.insert(one.command.name.clone()))
        .collect();
    for one in &mut all {
        one.command.aliases.retain(|alias| !seen.contains(alias));
    }
    all
}

/// Each name and alias `listed` is typed by, with its place in the list.
pub fn names(listed: &[Listed]) -> HashMap<&str, usize> {
    listed
        .iter()
        .enumerate()
        .flat_map(|(at, Listed { command, .. })| {
            std::iter::once(&command.name)
                .chain(&command.aliases)
                .map(move |name| (name.as_str(), at))
        })
        .collect()
}

/// `listed` as a person wants it: the most used first, by `used`, which gives
/// a place in the list its use; then the built-in ones; then the rest. Those
/// that are level go A to Z.
pub fn best_first(listed: &[Listed], used: &HashMap<usize, f64>) -> Vec<SessionCommand> {
    let mut order: Vec<(f64, &Listed)> = listed
        .iter()
        .enumerate()
        .map(|(at, one)| (used.get(&at).copied().unwrap_or(0.0), one))
        .collect();
    order.sort_by(|(a_used, a), (b_used, b)| {
        b_used
            .total_cmp(a_used)
            .then_with(|| b.built_in.cmp(&a.built_in))
            .then_with(|| compare_names(&a.command.name, &b.command.name))
    });
    order
        .into_iter()
        .map(|(_, one)| one.command.clone())
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashSet;

    use super::*;

    const BUILT_IN: &[BuiltIn] = &[
        BuiltIn::opens("model", "Choose the model"),
        BuiltIn::acts("clear", "Start again").or(&["new", "ship"]),
        BuiltIn::acts("review", "Review the changes"),
    ];

    struct Agent;

    impl AgentCommands for Agent {
        fn built_in(&self) -> &'static [BuiltIn] {
            BUILT_IN
        }

        fn typed(&self, from: FromFile, entry: &EffectiveEntry) -> Option<String> {
            (from == FromFile::Command || entry.name != "hidden").then(|| entry.invocation.clone())
        }

        fn folders(&self, _: &EffectiveInput) -> Vec<PathBuf> {
            Vec::new()
        }
    }

    /// An entry typed as `name`, its file at `path`.
    pub(crate) fn entry(name: &str, path: &std::path::Path) -> EffectiveEntry {
        EffectiveEntry {
            invocation: name.to_owned(),
            name: name.to_owned(),
            source: floti_protocol::channels::workspace::EffectiveSource::User,
            namespace: None,
            origin: String::new(),
            path: path.display().to_string(),
            description: Some(format!("The file {name}")),
        }
    }

    fn view(commands: &[&str], skills: &[&str]) -> EffectiveView {
        let entries = |names: &[&str]| {
            names
                .iter()
                .map(|name| entry(name, std::path::Path::new("x")))
                .collect()
        };
        EffectiveView {
            cwd: String::new(),
            profile_id: None,
            profile_name: None,
            overlays: Vec::new(),
            skills: entries(skills),
            commands: entries(commands),
            agents: Vec::new(),
            workflows: Vec::new(),
            shared_names: Vec::new(),
            settings_layers: Vec::new(),
            settings: Vec::new(),
            instructions: Vec::new(),
            mcp_servers: Vec::new(),
            warnings: Vec::new(),
            computed_at: String::new(),
        }
    }

    fn in_order(commands: &[SessionCommand]) -> Vec<&str> {
        commands
            .iter()
            .map(|command| command.name.as_str())
            .collect()
    }

    /// What every backend's own list is held to.
    pub(crate) fn assert_well_formed(built_in: &[BuiltIn]) {
        let mut seen = HashSet::new();
        for command in built_in {
            for name in command.aliases.iter().chain([&command.name]) {
                assert!(seen.insert(*name), "{name} is there twice");
                assert!(
                    name.bytes().all(|b| b.is_ascii_lowercase()
                        || b.is_ascii_digit()
                        || b"-:".contains(&b)),
                    "{name}"
                );
            }
            let said = command.description;
            assert!((5..=70).contains(&said.len()), "{}: {said}", command.name);
        }
    }

    /// The names of those that open a screen, in the order they are declared.
    pub(crate) fn opening(built_in: &[BuiltIn]) -> Vec<&'static str> {
        built_in
            .iter()
            .filter(|command| command.opens_screen)
            .map(|command| command.name)
            .collect()
    }

    #[test]
    fn files_and_built_in_commands_are_listed_once_each_without_those_nobody_can_type() {
        let all = listed(
            &Agent,
            &view(&["ship", "two words"], &["ship", "hidden", "review"]),
        );
        let commands: Vec<_> = all.iter().map(|one| one.command.clone()).collect();
        assert_eq!(in_order(&commands), ["ship", "review", "model", "clear"]);
        // The file named as a built-in command is the one that runs.
        assert!(!all[1].built_in);
        assert_eq!(commands[1].description.as_deref(), Some("The file review"));
        assert!(commands[2].opens_screen && !commands[3].opens_screen);
        assert_eq!(commands[3].aliases, ["new"], "a file has the other's name");

        let names = names(&all);
        assert_eq!((names["new"], names["clear"]), (3, 3));
        assert_eq!(names["ship"], 0, "its own name, not another's alias");
    }

    #[test]
    fn a_built_in_command_comes_before_one_the_agent_was_given_by_its_name() {
        let given = ["review", "ship", "two words", "ship"].map(|name| SessionCommand {
            name: name.to_owned(),
            aliases: Vec::new(),
            description: None,
            opens_screen: false,
        });
        let all = listed_with(&Agent, given.into());
        let commands: Vec<_> = all.iter().map(|one| one.command.clone()).collect();
        assert_eq!(in_order(&commands), ["model", "clear", "review", "ship"]);
        assert!(all[2].built_in && !all[3].built_in);
        assert_eq!(commands[1].aliases, ["new"]);
    }

    #[test]
    fn the_most_used_come_first_then_the_built_in_then_the_rest_a_to_z() {
        let all = listed(&Agent, &view(&["zeta", "Beta"], &["alpha", "plan"]));
        let at = names(&all);
        let used = HashMap::from([(at["plan"], 1.5), (at["clear"], 4.0)]);
        assert_eq!(
            in_order(&best_first(&all, &used)),
            ["clear", "plan", "model", "review", "alpha", "Beta", "zeta"]
        );
    }

    #[test]
    fn a_flag_is_read_in_every_way_it_is_written() {
        let head = |value: &str| format!("---\nname: x\nshown: {value}\n---\n");
        for no in ["false", "No", "'off'", "0", "false # for the agent"] {
            assert_eq!(flag(&head(no), "shown"), Some(false), "{no}");
        }
        for yes in ["true", "YES", "on", "1"] {
            assert_eq!(flag(&head(yes), "shown"), Some(true), "{yes}");
        }
        assert_eq!(flag(&head("perhaps"), "shown"), None);
        assert_eq!(flag("no frontmatter", "shown"), None);
    }
}
