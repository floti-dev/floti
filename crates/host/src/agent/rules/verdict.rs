//! What the matcher answers with its decision: for a refusal or an ask, the
//! action it is about and what made the answer, so a refusal can say why.

use std::fmt;

use floti_protocol::channels::common::PermissionMode;

use super::{Decision, Kind};

/// How many characters of a command part, path, address or tool name a
/// reason quotes before it cuts the rest to an ellipsis.
pub const QUOTE_LIMIT: usize = 160;

/// The matcher's decision, with its reason where there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub decision: Decision,
    /// Present exactly when the decision is [`Decision::Deny`] or
    /// [`Decision::Ask`]: what was refused or asked about, and why.
    pub reason: Option<Reason>,
}

impl Verdict {
    /// `decision`, with `reason` made only when the decision needs one.
    pub(super) fn new(decision: Decision, reason: impl FnOnce() -> Reason) -> Self {
        let reason = matches!(decision, Decision::Deny | Decision::Ask).then(reason);
        Self { decision, reason }
    }

    /// The more restrictive of `self` and `other`, `self` on a tie, so the
    /// first of several parts that reach the decision is the one named. Of two
    /// asks, one a rule makes goes before the mode's.
    #[must_use]
    pub fn or_worse(self, other: Self) -> Self {
        let is_by_mode = |verdict: &Self| verdict.reason.as_ref().is_some_and(Reason::is_by_mode);
        let is_ruled = self.decision == Decision::Ask
            && other.decision == Decision::Ask
            && is_by_mode(&self)
            && !is_by_mode(&other);
        if other.decision > self.decision || is_ruled {
            other
        } else {
            self
        }
    }
}

/// What a refusal or an ask is about, and what made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    pub action: Acted,
    pub cause: Cause,
}

impl Reason {
    /// Whether the mode alone made it, and no rule.
    pub fn is_by_mode(&self) -> bool {
        matches!(self.cause, Cause::Mode { .. })
    }
}

/// The part of an action a reason names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Acted {
    /// One command of a line, as written; the whole line when it could not
    /// be split.
    Command(String),
    /// A path read, as the agent or the line wrote it.
    Read(String),
    /// A path written, as the agent or the line wrote it.
    Write(String),
    /// A tool, as `server/name`, or its name alone for the agent's own.
    Tool(String),
    /// A page fetched, by its address.
    Fetch(String),
    Search,
}

impl Acted {
    /// The kind of action this part is.
    pub fn kind(&self) -> Kind {
        match self {
            Self::Command(_) => Kind::Command,
            Self::Read(_) => Kind::Read,
            Self::Write(_) => Kind::Write,
            Self::Tool(_) => Kind::Tool,
            Self::Fetch(_) | Self::Search => Kind::Web,
        }
    }
}

/// What made a refusal or an ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    /// A rule naming the action, as the launch's rules spell it.
    Rule(String),
    /// A rule that might cover a path Floti cannot place (a variable, a
    /// glob, a relative path after a `cd`), as the launch's rules spell it.
    Unplaced(String),
    /// A command line Floti cannot read, with the splitter's reason, and the
    /// deny rule that might name a command in it.
    Unreadable { why: &'static str, rule: String },
    /// The session's mode, for an action of `kind` no rule allows.
    Mode { mode: PermissionMode, kind: Kind },
}

impl fmt::Display for Reason {
    /// One sentence, "Floti refused it: <action> <cause>.", followed where
    /// there is one by what to do instead.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Floti refused it: ")?;
        match &self.cause {
            Cause::Rule(rule) => write!(
                f,
                "{} matches this session's rule {rule}.",
                Phrase(&self.action)
            ),
            Cause::Unplaced(rule) => {
                let (verb, noun, instead, path) = match &self.action {
                    Acted::Read(path) => ("reads", "reads", "Read", path),
                    Acted::Write(path) => ("writes to", "writes", "Write to", path),
                    _ => {
                        return write!(
                            f,
                            "{} might fall under this session's rule {rule}.",
                            Phrase(&self.action)
                        );
                    }
                };
                write!(
                    f,
                    "it {verb} {}, a path Floti cannot resolve, and this session's rule \
                     {rule} refuses {noun} it might reach. {instead} a literal path instead.",
                    Quoted(path)
                )
            }
            Cause::Unreadable { why, rule } => write!(
                f,
                "Floti cannot read {} ({why}), and this session's rule {rule} might name a \
                 command in it. Run its commands as plain separate commands instead.",
                Phrase(&self.action)
            ),
            Cause::Mode { mode, kind } => match mode {
                PermissionMode::DontAsk if *kind == Kind::Read => write!(
                    f,
                    "Don't ask mode allows no read outside the session's folders that no rule \
                     allows: {}.",
                    Phrase(&self.action)
                ),
                PermissionMode::DontAsk => write!(
                    f,
                    "Don't ask mode allows only what a rule allows: {}.",
                    Phrase(&self.action)
                ),
                _ => write!(
                    f,
                    "{} mode allows no {} that no rule allows: {}.",
                    mode_name(*mode),
                    kind_noun(*kind),
                    Phrase(&self.action)
                ),
            },
        }
    }
}

/// A mode by the name the UI gives it.
pub(super) fn mode_name(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Plan => "Plan",
        PermissionMode::Manual => "Ask",
        PermissionMode::AcceptEdits => "Accept edits",
        PermissionMode::DontAsk => "Don't ask",
        PermissionMode::BypassPermissions => "Bypass",
        PermissionMode::Auto => "Auto",
    }
}

fn kind_noun(kind: Kind) -> &'static str {
    match kind {
        Kind::Read => "read",
        Kind::Write => "write",
        Kind::Command => "command",
        Kind::Web => "web access",
        Kind::Tool => "tool",
    }
}

/// An action as a reason names it.
struct Phrase<'a>(&'a Acted);

impl fmt::Display for Phrase<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Acted::Command(text) => write!(f, "{}", Quoted(text)),
            Acted::Read(path) => write!(f, "reading {}", Quoted(path)),
            Acted::Write(path) => write!(f, "writing to {}", Quoted(path)),
            Acted::Tool(name) => write!(f, "the tool {}", Quoted(name)),
            Acted::Fetch(url) => write!(f, "fetching {}", Quoted(url)),
            Acted::Search => f.write_str("a web search"),
        }
    }
}

/// Text a reason quotes, cut to [`QUOTE_LIMIT`] characters with an ellipsis.
struct Quoted<'a>(&'a str);

impl fmt::Display for Quoted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.char_indices().nth(QUOTE_LIMIT) {
            Some((cut, _)) => write!(f, "{}\u{2026}", &self.0[..cut]),
            None => f.write_str(self.0),
        }
    }
}
