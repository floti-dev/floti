//! Rules and modes in Floti's own terms: what becomes of an action an agent
//! is about to take.
//!
//! A rule allows, asks about or denies one of five kinds of action: reading
//! a path, writing a path, running a command, reaching the web and calling a
//! tool ([`grammar`] has the grammar, and reads Claude Code's spelling of the
//! same rules). Deny wins over ask, and ask over allow. An action no rule
//! names is left to the session's mode:
//!
//! | mode | read | write | command | web | tool |
//! |---|---|---|---|---|---|
//! | Plan | allow | deny | deny | ask | ask |
//! | Manual (Ask) | allow | ask | ask | ask | ask |
//! | AcceptEdits | allow | allow inside the session's folders, else ask | ask | ask | ask |
//! | DontAsk | deny | deny | deny | deny | deny |
//! | BypassPermissions | allow | allow | allow | allow | allow |
//! | Auto | defer | defer | defer | defer | defer |
//!
//! Defer gives the agent no answer, so its own judge decides.
//!
//! An action the matcher cannot read with confidence (a command line it
//! cannot split, a path it cannot place) is never allowed by a rule, and a
//! deny or ask rule that might name it does. A command line that cannot be
//! split at all is asked about, or denied where the mode refuses commands or
//! a rule denies every command, and never allowed or deferred.
//!
//! The matcher is a pure function of the rules, the mode, the session's
//! folders and the action: it opens no file, starts no process and reads no
//! clock, so the host that writes a launch's rules and `floti hook` that
//! applies them decide alike. [`LaunchRules`] is the form both keep them in,
//! the launch folder's `rules.json`.
//!
//! Which of an agent's tools is which kind of action is its adapter's to say;
//! a tool the adapter does not route here is not decided here.

mod command;
mod grammar;
mod json;
mod path;

use floti_protocol::channels::common::PermissionMode;

pub use grammar::{Effect, Kind, Rule, RuleError, RuleSet, RuleSetError};
pub use json::{LaunchRules, LaunchRulesError, RULES_FILE};
pub use path::{FoldersError, PathStyle, SessionFolders};

use command::{Redirect, SimpleCommand, Word};
use grammar::{Subject, WebSubject};
use path::{Absolute, glob_match};

/// An action an agent is about to take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Reading a path, as the agent gave it: absolute, relative to the
    /// working folder, or under `~`.
    Read {
        path: String,
    },
    /// Writing a path, given as for reading.
    Write {
        path: String,
    },
    /// Running a command line in the session's shell.
    Command {
        line: String,
    },
    Web(WebAction),
    /// Calling a tool: one a server serves (Floti's families, a plugin's or
    /// any MCP server's), or the agent's own (`server` is `None`).
    Tool {
        server: Option<String>,
        name: String,
    },
}

/// Reaching the web.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebAction {
    /// Fetching a page.
    Fetch { url: String },
    /// Searching.
    Search,
}

impl Action {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Read { .. } => Kind::Read,
            Self::Write { .. } => Kind::Write,
            Self::Command { .. } => Kind::Command,
            Self::Web(_) => Kind::Web,
            Self::Tool { .. } => Kind::Tool,
        }
    }
}

/// What becomes of an action. Ordered from least to most restrictive, so
/// the decision for several parts is the greatest of theirs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Decision {
    /// It proceeds without asking.
    Allow,
    /// No answer: the agent's own judge decides. Only Auto gives it, and
    /// only for an action no rule names.
    Defer,
    /// The agent asks the person, in its own prompt.
    Ask,
    /// It is refused.
    Deny,
}

impl From<Effect> for Decision {
    fn from(effect: Effect) -> Self {
        match effect {
            Effect::Allow => Self::Allow,
            Effect::Ask => Self::Ask,
            Effect::Deny => Self::Deny,
        }
    }
}

/// What becomes of `action` under `rules`, in `mode`, for a session with
/// `folders`.
pub fn decide(
    rules: &RuleSet,
    mode: PermissionMode,
    folders: &SessionFolders,
    action: &Action,
) -> Decision {
    match action {
        Action::Read { path } => {
            decide_path(rules, mode, Kind::Read, folders.resolve(path), folders)
        }
        Action::Write { path } => {
            decide_path(rules, mode, Kind::Write, folders.resolve(path), folders)
        }
        Action::Command { line } => decide_command(rules, mode, folders, line),
        Action::Web(web) => decide_web(rules, mode, web),
        Action::Tool { server, name } => {
            let named = first_effect(rules, Kind::Tool, |subject, _| match subject {
                Subject::Tool(tool) => tool.matches(server.as_deref(), name),
                _ => false,
            });
            named.map_or_else(|| mode_default(mode, Kind::Tool, None), Decision::from)
        }
    }
}

/// The first effect, in precedence order, with a rule of `kind` naming the
/// action. `names` is told whether to be lenient: deny and ask rules count
/// an action they might name, allow rules only one they surely name.
fn first_effect(
    rules: &RuleSet,
    kind: Kind,
    names: impl Fn(&Subject, bool) -> bool,
) -> Option<Effect> {
    Effect::PRECEDENCE.into_iter().find(|&effect| {
        let lenient = effect != Effect::Allow;
        rules
            .rules(effect)
            .iter()
            .any(|rule| rule.kind() == kind && names(rule.subject(), lenient))
    })
}

/// What `mode` gives an action of `kind` no rule names. `inside` is whether
/// a write lands inside the session's folders, `None` when unknown.
fn mode_default(mode: PermissionMode, kind: Kind, inside: Option<bool>) -> Decision {
    use Decision::{Allow, Ask, Defer, Deny};
    match (mode, kind) {
        (PermissionMode::Auto, _) => Defer,
        (PermissionMode::BypassPermissions, _) => Allow,
        (PermissionMode::DontAsk, _) => Deny,
        (_, Kind::Read) => Allow,
        (PermissionMode::Plan, Kind::Write | Kind::Command) => Deny,
        (PermissionMode::AcceptEdits, Kind::Write) if inside == Some(true) => Allow,
        _ => Ask,
    }
}

/// A read or write of `path`, `None` when it could not be placed.
fn decide_path(
    rules: &RuleSet,
    mode: PermissionMode,
    kind: Kind,
    path: Option<Absolute>,
    folders: &SessionFolders,
) -> Decision {
    let named = first_effect(rules, kind, |subject, lenient| {
        let Subject::Path(pattern) = subject else {
            return false;
        };
        match &path {
            Some(path) => folders
                .pattern(pattern)
                .map_or(lenient, |pattern| pattern.matches(path)),
            None => pattern == "**" || lenient,
        }
    });
    let inside = path.as_ref().map(|path| folders.holds(path));
    named.map_or_else(|| mode_default(mode, kind, inside), Decision::from)
}

fn decide_web(rules: &RuleSet, mode: PermissionMode, web: &WebAction) -> Decision {
    let host = match web {
        WebAction::Fetch { url } => url::Url::parse(url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_lowercase)),
        WebAction::Search => None,
    };
    let named = first_effect(rules, Kind::Web, |subject, lenient| {
        let Subject::Web(rule) = subject else {
            return false;
        };
        match (rule, web) {
            (WebSubject::Any, _) => true,
            (WebSubject::Search, WebAction::Search) => true,
            (WebSubject::Fetch, WebAction::Fetch { .. }) => true,
            (WebSubject::Host(pattern), WebAction::Fetch { .. }) => match &host {
                Some(host) => glob_match(pattern, host, false),
                None => lenient,
            },
            _ => false,
        }
    });
    named.map_or_else(|| mode_default(mode, Kind::Web, None), Decision::from)
}

/// A command line: each part it runs decided on its own, files it
/// redirects as reads and writes, and the line given the most restrictive
/// of their decisions.
fn decide_command(
    rules: &RuleSet,
    mode: PermissionMode,
    folders: &SessionFolders,
    line: &str,
) -> Decision {
    let Ok(parts) = command::split(line) else {
        return unsplittable(rules, mode);
    };
    // After a `cd`, a relative path is relative to a folder the line chose.
    let moves = parts.iter().any(changes_folder);
    parts
        .iter()
        .map(|part| {
            let command = decide_part(rules, mode, part);
            part.redirects
                .iter()
                .filter_map(|redirect| match redirect {
                    Redirect::Read(word) => Some((Kind::Read, word)),
                    Redirect::Write(word) => (!is_sink(word)).then_some((Kind::Write, word)),
                })
                .map(|(kind, word)| {
                    let path = (word.exact && !(moves && !folders.is_anchored(&word.text)))
                        .then(|| folders.resolve(&word.text))
                        .flatten();
                    decide_path(rules, mode, kind, path, folders)
                })
                .fold(command, Decision::max)
        })
        .max()
        .expect("a split line has a part")
}

fn decide_part(rules: &RuleSet, mode: PermissionMode, part: &SimpleCommand) -> Decision {
    let named = first_effect(rules, Kind::Command, |subject, lenient| {
        let Subject::Command(pattern) = subject else {
            return false;
        };
        if lenient {
            pattern.matches(&part.words, true) || pattern.matches(part.command_words(), true)
        } else {
            pattern.matches(&part.words, false)
        }
    });
    named.map_or_else(|| mode_default(mode, Kind::Command, None), Decision::from)
}

/// A line that cannot be split: denied where every command is denied or
/// the mode refuses commands, and asked about otherwise.
fn unsplittable(rules: &RuleSet, mode: PermissionMode) -> Decision {
    let every_command_denied = rules.rules(Effect::Deny).iter().any(
        |rule| matches!(rule.subject(), Subject::Command(pattern) if pattern.names_every_command()),
    );
    if every_command_denied {
        return Decision::Deny;
    }
    mode_default(mode, Kind::Command, None).max(Decision::Ask)
}

/// Whether a part changes the folder later parts run in, or might.
fn changes_folder(part: &SimpleCommand) -> bool {
    const MOVES: &[&str] = &[
        "cd",
        "chdir",
        "pushd",
        "popd",
        "set-location",
        "push-location",
        "pop-location",
        "sl",
    ];
    part.command_words().first().is_some_and(|word: &Word| {
        !word.exact || MOVES.contains(&word.text.to_lowercase().as_str())
    })
}

/// A redirection that writes nowhere.
fn is_sink(word: &Word) -> bool {
    matches!(word.raw.as_str(), "/dev/null" | "$null" | "NUL" | "nul")
}

#[cfg(test)]
mod tests;
