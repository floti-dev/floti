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
//! | DontAsk | allow inside, else deny | deny | deny | deny | deny |
//! | BypassPermissions | allow | allow | allow | allow | allow |
//! | Auto | defer | defer | defer | defer | defer |
//!
//! Defer gives the agent no answer, so its own judge decides.
//!
//! [`judge`] answers the decision with its reason ([`Verdict`]): for a deny
//! or an ask, the first part of the action that reached it and what made it
//! (a rule, a path it cannot place under a rule, a line it cannot read, or
//! the mode), so a refusal can say why. [`decide`] is its decision alone.
//!
//! An action the matcher cannot read with confidence (a command line it
//! cannot split, a path it cannot place) is never allowed by a rule, and a
//! deny or ask rule that might name it does. A path with a Windows short name
//! in it is allowed only by a rule that spells that name alike. A command
//! line that cannot be split at all is never allowed: in Auto it is denied
//! when a deny rule might name it and deferred otherwise; in the other modes
//! it is asked about, or denied where the mode refuses commands or a rule
//! denies every command.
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
mod verdict;

use floti_protocol::channels::common::PermissionMode;

pub use command::Shell;
pub use grammar::{Effect, Kind, Rule, RuleError, RuleSet, RuleSetError};
pub use json::{LaunchRules, LaunchRulesError, RULES_FILE};
pub(crate) use path::glob_match;
pub use path::{FoldersError, PathStyle, SessionFolders};
pub use verdict::{Acted, Cause, QUOTE_LIMIT, Reason, Verdict};

use command::{CommandPattern, Redirect, SimpleCommand, Unsplittable, Word};
use grammar::{Subject, WebSubject};
use path::Absolute;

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
    judge(rules, mode, folders, action).decision
}

/// [`decide`]'s decision, with what a refusal or an ask is about and what
/// made it: the first part of the action that reaches the decision, and the
/// rule, unreadable line or mode behind it.
pub fn judge(
    rules: &RuleSet,
    mode: PermissionMode,
    folders: &SessionFolders,
    action: &Action,
) -> Verdict {
    match action {
        Action::Read { path } => decide_path(
            rules,
            mode,
            Kind::Read,
            Some(path),
            Some(folders.working_place()),
            folders,
            || Acted::Read(path.clone()),
        ),
        Action::Write { path } => decide_path(
            rules,
            mode,
            Kind::Write,
            Some(path),
            Some(folders.working_place()),
            folders,
            || Acted::Write(path.clone()),
        ),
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
            let named = first_rule(rules, Kind::Tool, |subject, _| match subject {
                Subject::Tool(tool) => tool.matches(server.as_deref(), name),
                _ => false,
            });
            let acted = || {
                Acted::Tool(match server {
                    Some(server) => format!("{server}/{name}"),
                    None => name.clone(),
                })
            };
            named_or_mode(named, mode, Kind::Tool, None, acted)
        }
    }
}

/// The verdict for an action `named` by a rule (with what that rule is to
/// the reason), or else what `mode` gives an action of `kind` no rule names.
fn named_or_mode(
    named: Option<(Effect, &Rule)>,
    mode: PermissionMode,
    kind: Kind,
    inside: Option<bool>,
    acted: impl FnOnce() -> Acted,
) -> Verdict {
    match named {
        Some((effect, rule)) => Verdict::new(effect.into(), || Reason {
            action: acted(),
            cause: Cause::Rule(rule.to_string()),
        }),
        None => Verdict::new(mode_default(mode, kind, inside), || Reason {
            action: acted(),
            cause: Cause::Mode { mode, kind },
        }),
    }
}

/// The first rule of `kind`, in precedence order, naming the action, with
/// its effect. `names` is told whether to be lenient: deny and ask rules
/// count an action they might name, allow rules only one they surely name.
fn first_rule(
    rules: &RuleSet,
    kind: Kind,
    names: impl Fn(&Subject, bool) -> bool,
) -> Option<(Effect, &Rule)> {
    Effect::PRECEDENCE.into_iter().find_map(|effect| {
        let lenient = effect != Effect::Allow;
        rules
            .rules(effect)
            .iter()
            .find(|rule| rule.kind() == kind && names(rule.subject(), lenient))
            .map(|rule| (effect, rule))
    })
}

/// What `mode` gives an action of `kind` no rule names. `inside` is whether
/// a path lands inside the session's folders, `None` when unknown.
fn mode_default(mode: PermissionMode, kind: Kind, inside: Option<bool>) -> Decision {
    use Decision::{Allow, Ask, Defer, Deny};
    match (mode, kind) {
        (PermissionMode::Auto, _) => Defer,
        (PermissionMode::BypassPermissions, _) => Allow,
        // No mode asks before a read in the session's own folders, so Don't
        // ask, which refuses what would be asked, does not refuse it either.
        (_, Kind::Read) if inside == Some(true) => Allow,
        (PermissionMode::DontAsk, _) => Deny,
        (PermissionMode::Plan, Kind::Write | Kind::Command) => Deny,
        (PermissionMode::AcceptEdits, Kind::Write) if inside == Some(true) => Allow,
        _ => Ask,
    }
}

/// A read or write of `path`, taken from the folder `from` when relative.
/// `None` for a path the action does not spell out.
fn decide_path(
    rules: &RuleSet,
    mode: PermissionMode,
    kind: Kind,
    path: Option<&str>,
    from: Option<&Absolute>,
    folders: &SessionFolders,
    acted: impl FnOnce() -> Acted,
) -> Verdict {
    let spelled = path.and_then(|path| folders.spelled_from(path, from));
    let path = path.and_then(|path| folders.resolve_from(path, from));
    let named = first_rule(rules, kind, |subject, lenient| {
        let Subject::Path(pattern) = subject else {
            return false;
        };
        match &path {
            Some(path) => folders
                .pattern(pattern)
                .map_or(lenient, |pattern| folders.names(&pattern, path, lenient)),
            None if pattern == "**" || lenient => true,
            None => spelled.as_ref().is_some_and(|path| {
                folders
                    .pattern(pattern)
                    .is_some_and(|pattern| folders.names_as_spelled(&pattern, path))
            }),
        }
    });
    // A rule covering every path names an unplaced one surely, as an allow
    // rule that spells it alike does; a deny or ask rule only might.
    if let (None, Some((effect, rule))) = (&path, named)
        && effect != Effect::Allow
        && !matches!(rule.subject(), Subject::Path(pattern) if pattern == "**")
    {
        return Verdict::new(effect.into(), || Reason {
            action: acted(),
            cause: Cause::Unplaced(rule.to_string()),
        });
    }
    let inside = path.as_ref().map(|path| folders.holds(path));
    named_or_mode(named, mode, kind, inside, acted)
}

fn decide_web(rules: &RuleSet, mode: PermissionMode, web: &WebAction) -> Verdict {
    // `host.` is the same host as `host`.
    let host = match web {
        WebAction::Fetch { url } => url::Url::parse(url).ok().and_then(|url| {
            url.host_str()
                .map(|host| host.strip_suffix('.').unwrap_or(host).to_lowercase())
        }),
        WebAction::Search => None,
    };
    let named = first_rule(rules, Kind::Web, |subject, lenient| {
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
    let acted = || match web {
        WebAction::Fetch { url } => Acted::Fetch(url.clone()),
        WebAction::Search => Acted::Search,
    };
    named_or_mode(named, mode, Kind::Web, None, acted)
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
    /// rules, and the line given the most restrictive of their verdicts, the
    /// first in that order on a tie.
    fn decide(&self, line: &str, shell: Shell) -> Verdict {
        let parts = match command::split(line, shell) {
            Ok(parts) => parts,
            Err(why) => return self.unsplittable(line, why),
        };
        let inner = match self.scripts(&parts, 0) {
            Ok(inner) => inner,
            Err(why) => return self.unsplittable(line, why),
        };
        // After a `cd`, a relative path is relative to a folder the line chose.
        let from = if parts.iter().any(changes_folder) {
            None
        } else {
            self.cwd
        };
        let named_inside = inner.iter().filter_map(|part| {
            lenient_rule(self.rules, part).map(|(effect, rule)| {
                Verdict::new(effect.into(), || Reason {
                    action: Acted::Command(part.text()),
                    cause: Cause::Rule(rule.to_string()),
                })
            })
        });
        parts
            .iter()
            .flat_map(|part| {
                let redirects = part.redirects.iter().filter_map(move |redirect| {
                    let (kind, word) = match redirect {
                        Redirect::Read(word) => (Kind::Read, word),
                        Redirect::Write(word) if !is_sink(word) => (Kind::Write, word),
                        Redirect::Write(_) => return None,
                    };
                    let path = word.exact.then_some(word.text.as_str());
                    let acted = || match kind {
                        Kind::Read => Acted::Read(word.raw.clone()),
                        _ => Acted::Write(word.raw.clone()),
                    };
                    Some(decide_path(
                        self.rules,
                        self.mode,
                        kind,
                        path,
                        from,
                        self.folders,
                        acted,
                    ))
                });
                std::iter::once(self.decide_part(part)).chain(redirects)
            })
            .chain(named_inside)
            .reduce(Verdict::or_worse)
            .expect("a split line has a part")
    }

    fn decide_part(&self, part: &SimpleCommand) -> Verdict {
        let named = lenient_rule(self.rules, part).or_else(|| {
            self.rules
                .rules(Effect::Allow)
                .iter()
                .find(|rule| {
                    matches!(rule.subject(), Subject::Command(pattern) if pattern.matches(&part.words, false))
                })
                .map(|rule| (Effect::Allow, rule))
        });
        named_or_mode(named, self.mode, Kind::Command, None, || {
            Acted::Command(part.text())
        })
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

    /// A line that cannot be split, for `why`. In Auto it is denied when a
    /// deny rule might name something in it and left to the agent's judge
    /// otherwise; elsewhere it is denied where every command is denied or the
    /// mode refuses commands, and asked about otherwise.
    fn unsplittable(&self, line: &str, Unsplittable(why): Unsplittable) -> Verdict {
        let deny_rule = |names: &dyn Fn(&CommandPattern) -> bool| {
            self.rules
                .rules(Effect::Deny)
                .iter()
                .find(|rule| matches!(rule.subject(), Subject::Command(pattern) if names(pattern)))
        };
        let refused = |rule: &Rule| Verdict {
            decision: Decision::Deny,
            reason: Some(Reason {
                action: Acted::Command(line.to_owned()),
                cause: Cause::Unreadable {
                    why,
                    rule: rule.to_string(),
                },
            }),
        };
        if self.mode == PermissionMode::Auto {
            return deny_rule(&|pattern| pattern.might_name(line)).map_or(
                Verdict {
                    decision: Decision::Defer,
                    reason: None,
                },
                refused,
            );
        }
        if let Some(rule) = deny_rule(&CommandPattern::names_every_command) {
            return refused(rule);
        }
        let decision = mode_default(self.mode, Kind::Command, None).max(Decision::Ask);
        Verdict::new(decision, || Reason {
            action: Acted::Command(line.to_owned()),
            cause: Cause::Mode {
                mode: self.mode,
                kind: Kind::Command,
            },
        })
    }
}

/// The deny or ask rule naming a part, matched leniently: by the command,
/// and by what any wrapper in front of it runs.
fn lenient_rule<'r>(rules: &'r RuleSet, part: &SimpleCommand) -> Option<(Effect, &'r Rule)> {
    let views = part.lenient_views();
    [Effect::Deny, Effect::Ask].into_iter().find_map(|effect| {
        rules
            .rules(effect)
            .iter()
            .find(|rule| match rule.subject() {
                Subject::Command(pattern) => views.iter().any(|view| pattern.matches(view, true)),
                _ => false,
            })
            .map(|rule| (effect, rule))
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
