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
//! | Plan | allow inside the session's folders, else ask | deny | deny | ask | ask |
//! | Manual (Ask) | allow inside, else ask | ask | ask | ask | ask |
//! | AcceptEdits | allow inside, else ask | allow inside, else ask | ask | ask | ask |
//! | DontAsk | deny | deny | deny | deny | deny |
//! | BypassPermissions | allow | allow | allow | allow | allow |
//! | Auto | defer | defer | defer | defer | defer |
//!
//! Defer gives the agent no answer, so its own judge decides.
//!
//! An action the matcher cannot read with confidence (a command line it
//! cannot split, a path it cannot place) is never allowed by a rule, and a
//! deny or ask rule that might name it does. A command line that cannot be
//! split at all is never allowed: in Auto it is denied when a deny rule
//! might name it and deferred otherwise; in the other modes it is asked
//! about, or denied where the mode refuses commands or a rule denies every
//! command.
//!
//! Deny and ask rules also see through a wrapper (`env rm`, `sudo rm`,
//! `xargs rm`) and into a literal script handed to a shell (`bash -c`,
//! `pwsh -Command`, `cmd /c`); a script that is not a literal cannot be
//! read. Allow rules name only the command as written.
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

pub use command::Shell;
pub use grammar::{Effect, Kind, Rule, RuleError, RuleSet, RuleSetError};
pub use json::{LaunchRules, LaunchRulesError, RULES_FILE};
pub use path::{FoldersError, PathStyle, SessionFolders};

use command::{CommandPattern, Redirect, SimpleCommand, Unsplittable, Word};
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
    /// Running a command line.
    Command {
        line: String,
        /// The shell that runs it, which decides how it is read.
        shell: Shell,
        /// The folder it runs in, as the agent gave it (absolute, or
        /// relative to the working folder), or `None` when the agent does
        /// not say. A relative path the line redirects to or from is placed
        /// from it, and cannot be placed without it.
        cwd: Option<String>,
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
    /// No answer: the agent's own judge decides. Only Auto gives it.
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
        Action::Command { line, shell, cwd } => {
            let cwd = cwd.as_deref().and_then(|cwd| folders.resolve(cwd));
            Line {
                rules,
                mode,
                folders,
                cwd: cwd.as_ref(),
            }
            .decide(line, *shell)
        }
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
/// a path lands inside the session's folders, `None` when unknown.
fn mode_default(mode: PermissionMode, kind: Kind, inside: Option<bool>) -> Decision {
    use Decision::{Allow, Ask, Defer, Deny};
    match (mode, kind) {
        (PermissionMode::Auto, _) => Defer,
        (PermissionMode::BypassPermissions, _) => Allow,
        (PermissionMode::DontAsk, _) => Deny,
        (_, Kind::Read) if inside == Some(true) => Allow,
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
    // `host.` is the same host as `host`.
    let host = match web {
        WebAction::Fetch { url } => url::Url::parse(url).ok().and_then(|url| {
            url.host_str()
                .map(|host| host.strip_suffix('.').unwrap_or(host).to_lowercase())
        }),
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

/// How deep scripts handed to shells may nest before a line is unreadable.
const MAX_SCRIPT_DEPTH: usize = 4;

/// A command line's context.
struct Line<'a> {
    rules: &'a RuleSet,
    mode: PermissionMode,
    folders: &'a SessionFolders,
    cwd: Option<&'a Absolute>,
}

impl Line<'_> {
    /// Each part the line runs decided on its own, the files it redirects
    /// as reads and writes, the scripts it hands to shells for deny and ask
    /// rules, and the line given the most restrictive of their decisions.
    fn decide(&self, line: &str, shell: Shell) -> Decision {
        let parts = match command::split(line, shell) {
            Ok(parts) => parts,
            Err(_) => return self.unsplittable(line),
        };
        let inner = match self.scripts(&parts, 0) {
            Ok(inner) => inner,
            Err(_) => return self.unsplittable(line),
        };
        // After a `cd`, a relative path is relative to a folder the line chose.
        let from = if parts.iter().any(changes_folder) {
            None
        } else {
            self.cwd
        };
        let named_inside = inner
            .iter()
            .filter_map(|part| lenient_effect(self.rules, part))
            .map(Decision::from)
            .max();
        parts
            .iter()
            .map(|part| {
                let command = self.decide_part(part);
                part.redirects
                    .iter()
                    .filter_map(|redirect| match redirect {
                        Redirect::Read(word) => Some((Kind::Read, word)),
                        Redirect::Write(word) => (!is_sink(word)).then_some((Kind::Write, word)),
                    })
                    .map(|(kind, word)| {
                        let path = word
                            .exact
                            .then(|| self.folders.resolve_from(&word.text, from))
                            .flatten();
                        decide_path(self.rules, self.mode, kind, path, self.folders)
                    })
                    .fold(command, Decision::max)
            })
            .chain(named_inside)
            .max()
            .expect("a split line has a part")
    }

    fn decide_part(&self, part: &SimpleCommand) -> Decision {
        let named = lenient_effect(self.rules, part).or_else(|| {
            let allowed = self.rules.rules(Effect::Allow).iter().any(|rule| {
                matches!(rule.subject(), Subject::Command(pattern) if pattern.matches(&part.words, false))
            });
            allowed.then_some(Effect::Allow)
        });
        named.map_or_else(
            || mode_default(self.mode, Kind::Command, None),
            Decision::from,
        )
    }

    /// The parts of every literal script the line's parts hand to a shell,
    /// read in that shell, scripts within them included.
    fn scripts(
        &self,
        parts: &[SimpleCommand],
        depth: usize,
    ) -> Result<Vec<SimpleCommand>, Unsplittable> {
        let mut out = Vec::new();
        for part in parts {
            for (shell, script) in part.scripts()? {
                if depth >= MAX_SCRIPT_DEPTH {
                    return Err(Unsplittable("scripts nest too deep"));
                }
                let inner = command::split(&script, shell)?;
                out.extend(self.scripts(&inner, depth + 1)?);
                out.extend(inner);
            }
        }
        Ok(out)
    }

    /// A line that cannot be split. In Auto it is denied when a deny rule
    /// might name something in it and left to the agent's judge otherwise;
    /// elsewhere it is denied where every command is denied or the mode
    /// refuses commands, and asked about otherwise.
    fn unsplittable(&self, line: &str) -> Decision {
        let deny_patterns = || {
            self.rules
                .rules(Effect::Deny)
                .iter()
                .filter_map(|rule| match rule.subject() {
                    Subject::Command(pattern) => Some(pattern),
                    _ => None,
                })
        };
        if self.mode == PermissionMode::Auto {
            return if deny_patterns().any(|pattern| pattern.might_name(line)) {
                Decision::Deny
            } else {
                Decision::Defer
            };
        }
        if deny_patterns().any(CommandPattern::names_every_command) {
            return Decision::Deny;
        }
        mode_default(self.mode, Kind::Command, None).max(Decision::Ask)
    }
}

/// The deny or ask rule naming a part, matched leniently: by the command,
/// and by what any wrapper in front of it runs.
fn lenient_effect(rules: &RuleSet, part: &SimpleCommand) -> Option<Effect> {
    let views = part.lenient_views();
    [Effect::Deny, Effect::Ask].into_iter().find(|&effect| {
        rules.rules(effect).iter().any(|rule| match rule.subject() {
            Subject::Command(pattern) => views.iter().any(|view| pattern.matches(view, true)),
            _ => false,
        })
    })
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
