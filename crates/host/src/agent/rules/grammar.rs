//! Floti's rule grammar, and Claude Code's spelling of the same rules.
//!
//! A rule is one of five kinds over its subject:
//!
//! - `read(<path pattern>)` and `write(<path pattern>)`: see
//!   [`PathPattern`](super::path) for how a pattern is placed;
//! - `command(<words>)`: one simple command by its leading words, `*` alone
//!   standing for any words, so `command(git status *)` is `git status` with
//!   any arguments;
//! - `web(*)` for anything on the web, `web(search)` for searches,
//!   `web(fetch)` for fetching any page and `web(<host>)` for fetching from
//!   that host, where `*` in a host is any run of characters;
//! - `tool(*)`, `tool(<name>)` for one of the agent's own tools and
//!   `tool(<server>/<tool>)` for a tool Floti or a plugin serves, `*`
//!   allowed in either half.
//!
//! A rule set is lines of `allow:`, `ask:` or `deny:` followed by rules
//! separated by commas. Blank lines and lines starting with `#` are skipped.
//! Rules in Claude Code's spelling (`Read`, `Bash(git status:*)`,
//! `mcp__server__tool`) are read as the Floti rule they mean, and a rule
//! always shows itself in Floti's grammar.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::command::CommandPattern;
use super::path::glob_match;

/// What a rule does to an action it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    Allow,
    Ask,
    Deny,
}

impl Effect {
    /// Every effect, in the order the matcher applies them: deny wins over
    /// ask, and ask over allow.
    pub const PRECEDENCE: [Effect; 3] = [Effect::Deny, Effect::Ask, Effect::Allow];

    pub fn name(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
}

/// The five kinds of action a rule is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Read,
    Write,
    Command,
    Web,
    Tool,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Command => "command",
            Self::Web => "web",
            Self::Tool => "tool",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "read" => Self::Read,
            "write" => Self::Write,
            "command" => Self::Command,
            "web" => Self::Web,
            "tool" => Self::Tool,
            _ => return None,
        })
    }
}

/// One rule: a kind and the subject it names.
#[derive(Debug, Clone)]
pub struct Rule {
    kind: Kind,
    /// The subject as Floti's grammar writes it.
    text: String,
    subject: Subject,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Subject {
    /// A path pattern, placed against the session's folders when matched.
    Path(String),
    Command(CommandPattern),
    Web(WebSubject),
    Tool(ToolSubject),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WebSubject {
    Any,
    Search,
    /// Fetching any page.
    Fetch,
    /// Fetching from a host matching this pattern, lower case.
    Host(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ToolSubject {
    Any,
    /// One of the agent's own tools.
    Own(String),
    /// A served tool: server and tool patterns.
    Served {
        server: String,
        tool: String,
    },
}

impl PartialEq for Rule {
    /// Two rules are equal when they mean the same, however written.
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.subject == other.subject
    }
}

impl Eq for Rule {}

/// A rule that does not parse.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{text}` is not a rule: {reason}")]
pub struct RuleError {
    pub text: String,
    pub reason: String,
}

/// A rule set line that does not parse.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("line {line} `{text}`: {reason}")]
pub struct RuleSetError {
    /// Counted from 1.
    pub line: usize,
    pub text: String,
    pub reason: String,
}

impl Rule {
    /// A rule in Floti's grammar or Claude Code's spelling.
    pub fn parse(text: &str) -> Result<Self, RuleError> {
        let text = text.trim();
        let refuse = |reason: String| RuleError {
            text: text.to_owned(),
            reason,
        };
        if text.is_empty() {
            return Err(refuse("it is empty".into()));
        }
        let (name, argument) = split_call(text).map_err(refuse)?;
        if let Some(kind) = Kind::from_name(name) {
            let Some(subject) = argument else {
                return Err(refuse(format!(
                    "a {name} rule names its subject: {name}(...)"
                )));
            };
            return Self::floti(kind, subject).map_err(refuse);
        }
        let (kind, subject) = claude_code(name, argument).map_err(refuse)?;
        Self::floti(kind, &subject).map_err(refuse)
    }

    fn floti(kind: Kind, subject: &str) -> Result<Self, String> {
        let subject = subject.trim();
        if subject.is_empty() {
            return Err(format!("a {} rule names its subject", kind.name()));
        }
        let (text, parsed) = match kind {
            Kind::Read | Kind::Write => {
                if subject.contains('\0') {
                    return Err("a path holds a NUL".into());
                }
                (subject.to_owned(), Subject::Path(subject.to_owned()))
            }
            Kind::Command => (
                subject.to_owned(),
                Subject::Command(CommandPattern::parse(subject)?),
            ),
            Kind::Web => {
                let web = web_subject(subject)?;
                let text = match &web {
                    WebSubject::Any => "*".to_owned(),
                    WebSubject::Search => "search".to_owned(),
                    WebSubject::Fetch => "fetch".to_owned(),
                    WebSubject::Host(host) => host.clone(),
                };
                (text, Subject::Web(web))
            }
            Kind::Tool => (subject.to_owned(), Subject::Tool(tool_subject(subject)?)),
        };
        Ok(Self {
            kind,
            text,
            subject: parsed,
        })
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub(super) fn subject(&self) -> &Subject {
        &self.subject
    }

    /// Whether this rule names tool `name` of server `server`, by name or by
    /// a pattern: a rule of another kind names no tool.
    pub fn names_served_tool(&self, server: &str, name: &str) -> bool {
        matches!(&self.subject, Subject::Tool(tool) if tool.matches(Some(server), name))
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({})", self.kind.name(), self.text)
    }
}

impl Serialize for Rule {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rule {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Rule::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// `name(argument)` or a bare `name`. The argument runs to the closing
/// parenthesis that ends the text, so it may hold parentheses of its own.
fn split_call(text: &str) -> Result<(&str, Option<&str>), String> {
    match text.find('(') {
        None => {
            if text.contains(')') {
                return Err("a `)` has no `(`".into());
            }
            Ok((text, None))
        }
        Some(open) => {
            let Some(argument) = text[open + 1..].strip_suffix(')') else {
                return Err("it does not end with the `)` its `(` opens".into());
            };
            Ok((text[..open].trim_end(), Some(argument)))
        }
    }
}

fn web_subject(subject: &str) -> Result<WebSubject, String> {
    Ok(match subject {
        "*" => WebSubject::Any,
        "search" => WebSubject::Search,
        "fetch" => WebSubject::Fetch,
        host => {
            let host = host.strip_prefix("domain:").unwrap_or(host);
            let host = host.strip_suffix('.').unwrap_or(host).to_lowercase();
            let fine = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '*' | '_');
            if host.is_empty() || !host.chars().all(fine) {
                return Err(format!(
                    "`{subject}` is not `*`, `search`, `fetch` or a host name such as `*.example.com`"
                ));
            }
            WebSubject::Host(host)
        }
    })
}

fn tool_subject(subject: &str) -> Result<ToolSubject, String> {
    let fine =
        |part: &str| !part.is_empty() && !part.contains(|c: char| c.is_whitespace() || c == '/');
    if subject == "*" {
        return Ok(ToolSubject::Any);
    }
    match subject.split_once('/') {
        Some((server, tool)) if fine(server) && fine(tool) => Ok(ToolSubject::Served {
            server: server.to_owned(),
            tool: tool.to_owned(),
        }),
        None if fine(subject) => Ok(ToolSubject::Own(subject.to_owned())),
        _ => Err(format!(
            "`{subject}` is not `*`, a tool's name or `server/tool`"
        )),
    }
}

/// A rule in Claude Code's spelling as the kind and subject it means.
fn claude_code(name: &str, argument: Option<&str>) -> Result<(Kind, String), String> {
    let argument = argument.map(str::trim);
    if let Some(rest) = name.strip_prefix("mcp__") {
        if argument.is_some() {
            return Err("an MCP tool rule takes no `(...)`".into());
        }
        let (server, tool) = rest.split_once("__").unwrap_or((rest, "*"));
        if server.is_empty() || tool.is_empty() {
            return Err("an MCP rule is `mcp__server` or `mcp__server__tool`".into());
        }
        return Ok((Kind::Tool, format!("{server}/{tool}")));
    }
    let path = |kind: Kind| -> Result<(Kind, String), String> {
        Ok((
            kind,
            argument.map_or_else(|| "**".to_owned(), claude_code_path),
        ))
    };
    match name {
        "Read" | "Glob" | "Grep" | "LS" => path(Kind::Read),
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => path(Kind::Write),
        "Bash" | "PowerShell" => Ok((
            Kind::Command,
            match argument {
                None => "*".to_owned(),
                Some(words) => match words.strip_suffix(":*") {
                    Some(prefix) => format!("{} *", prefix.trim_end()),
                    None => words.to_owned(),
                },
            },
        )),
        "WebFetch" => Ok((Kind::Web, argument.unwrap_or("fetch").to_owned())),
        "WebSearch" if argument.is_none() => Ok((Kind::Web, "search".to_owned())),
        name if is_tool_name(name) => match argument {
            None => Ok((Kind::Tool, name.to_owned())),
            Some(_) => Err(format!("Floti has no rule for Claude Code's `{name}(...)`")),
        },
        _ => Err(
            "it is not read, write, command, web or tool(...), nor a rule in Claude Code's spelling"
                .into(),
        ),
    }
}

/// A Claude Code tool's name: a capital letter, then letters and digits.
fn is_tool_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase()) && chars.all(|c| c.is_ascii_alphanumeric())
}

/// Claude Code's `//abs` is an absolute path and `/rel` is relative to the
/// project; anything else reads the same in Floti's grammar.
fn claude_code_path(path: &str) -> String {
    if let Some(absolute) = path.strip_prefix("//") {
        format!("/{absolute}")
    } else if let Some(relative) = path.strip_prefix('/') {
        format!("./{relative}")
    } else {
        path.to_owned()
    }
}

impl ToolSubject {
    pub(super) fn matches(&self, server: Option<&str>, name: &str) -> bool {
        match (self, server) {
            (Self::Any, _) => true,
            (Self::Own(pattern), None) => glob_match(pattern, name, false),
            (Self::Served { server: s, tool }, Some(server)) => {
                same_name(s, server) && same_name(tool, name)
            }
            _ => false,
        }
    }
}

/// Whether `pattern` matches `name`, a server's or a served tool's, however
/// the agent spells it. Some agents name a tool with every character but
/// letters, digits and `_` turned into `_` (Pi's `mcp__floti_agents__x` is
/// `floti-agents/x`), so both are compared spelled so.
fn same_name(pattern: &str, name: &str) -> bool {
    let plain = |text: &str, kept: fn(char) -> bool| -> String {
        text.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || kept(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    };
    glob_match(
        &plain(pattern, |c| c == '*'),
        &plain(name, |_| false),
        false,
    )
}

/// Allow, ask and deny rules. Deny wins over ask, and ask over allow, in
/// whatever order they were written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleSet {
    allow: Vec<Rule>,
    ask: Vec<Rule>,
    deny: Vec<Rule>,
}

impl RuleSet {
    /// A rule set in Floti's grammar: see the module's documentation.
    pub fn parse(text: &str) -> Result<Self, RuleSetError> {
        let mut set = Self::default();
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let refuse = |reason: String| RuleSetError {
                line: index + 1,
                text: trimmed.to_owned(),
                reason,
            };
            let (effect, list) = trimmed
                .split_once(':')
                .and_then(|(effect, list)| Some((effect_named(effect.trim())?, list)))
                .ok_or_else(|| {
                    refuse("a line is `allow:`, `ask:` or `deny:` and its rules".into())
                })?;
            for entry in split_list(list) {
                let rule = Rule::parse(entry).map_err(|error| refuse(error.to_string()))?;
                set.add(effect, rule);
            }
        }
        Ok(set)
    }

    pub fn add(&mut self, effect: Effect, rule: Rule) {
        self.list_mut(effect).push(rule);
    }

    pub fn rules(&self, effect: Effect) -> &[Rule] {
        match effect {
            Effect::Allow => &self.allow,
            Effect::Ask => &self.ask,
            Effect::Deny => &self.deny,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.allow.is_empty() && self.ask.is_empty() && self.deny.is_empty()
    }

    fn list_mut(&mut self, effect: Effect) -> &mut Vec<Rule> {
        match effect {
            Effect::Allow => &mut self.allow,
            Effect::Ask => &mut self.ask,
            Effect::Deny => &mut self.deny,
        }
    }
}

fn effect_named(name: &str) -> Option<Effect> {
    [Effect::Allow, Effect::Ask, Effect::Deny]
        .into_iter()
        .find(|effect| effect.name() == name)
}

/// A list's rules: split at commas outside parentheses and quotes.
fn split_list(list: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut quote, mut escaped) = (0usize, None, false);
    let mut start = 0;
    for (at, c) in list.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, c) {
            (Some('"'), '\\') => escaped = true,
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') if depth > 0 => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            (None, ',') if depth == 0 => {
                out.push(&list[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    let last = &list[start..];
    if !(out.is_empty() && last.trim().is_empty()) {
        out.push(last);
    }
    out
}

impl fmt::Display for RuleSet {
    /// The rule set in Floti's grammar, a line per effect that has rules.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for effect in [Effect::Allow, Effect::Ask, Effect::Deny] {
            let rules = self.rules(effect);
            if rules.is_empty() {
                continue;
            }
            write!(f, "{}: ", effect.name())?;
            for (index, rule) in rules.iter().enumerate() {
                if index > 0 {
                    f.write_str(", ")?;
                }
                write!(f, "{rule}")?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

/// The JSON form of a rule set: a list of rules per effect.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleSetForm {
    #[serde(default)]
    allow: Vec<String>,
    #[serde(default)]
    ask: Vec<String>,
    #[serde(default)]
    deny: Vec<String>,
}

impl Serialize for RuleSet {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let texts = |effect| self.rules(effect).iter().map(Rule::to_string).collect();
        RuleSetForm {
            allow: texts(Effect::Allow),
            ask: texts(Effect::Ask),
            deny: texts(Effect::Deny),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for RuleSet {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let form = RuleSetForm::deserialize(deserializer)?;
        let mut set = Self::default();
        for (effect, texts) in [
            (Effect::Allow, form.allow),
            (Effect::Ask, form.ask),
            (Effect::Deny, form.deny),
        ] {
            for (index, text) in texts.iter().enumerate() {
                let rule = Rule::parse(text).map_err(|error| {
                    serde::de::Error::custom(format!("{}[{index}]: {error}", effect.name()))
                })?;
                set.add(effect, rule);
            }
        }
        Ok(set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(text: &str) -> Rule {
        Rule::parse(text).unwrap_or_else(|e| panic!("{e}"))
    }

    fn shown(text: &str) -> String {
        rule(text).to_string()
    }

    #[test]
    fn floti_rules_parse_and_show_themselves() {
        for text in [
            "read(**)",
            "write(.env*)",
            "read(~/.ssh/**)",
            r"write(C:\Users\Some One\My Project\**)",
            "command(git status)",
            "command(pnpm test *)",
            "command(rm *)",
            "command(echo \"a, (b)\")",
            "web(*)",
            "web(search)",
            "web(fetch)",
            "web(*.example.com)",
            "tool(*)",
            "tool(floti-plugin-trackr/get)",
            "tool(floti-agents/*)",
            "tool(TodoWrite)",
        ] {
            assert_eq!(shown(text), text);
            assert_eq!(rule(&shown(text)), rule(text), "{text} round-trips");
        }
        assert_eq!(
            shown("  command( git status * )  "),
            "command(git status *)"
        );
        assert_eq!(shown("web(domain:Example.COM)"), "web(example.com)");
        assert_eq!(shown("web(example.com.)"), "web(example.com)");
    }

    #[test]
    fn claude_code_spelling_means_the_floti_rule() {
        for (claude, floti) in [
            ("Read", "read(**)"),
            ("Read(./src/**)", "read(./src/**)"),
            ("Read(//etc/passwd)", "read(/etc/passwd)"),
            ("Read(/docs/**)", "read(./docs/**)"),
            ("Read(~/.ssh/**)", "read(~/.ssh/**)"),
            ("Glob", "read(**)"),
            ("Grep", "read(**)"),
            ("LS", "read(**)"),
            ("Edit", "write(**)"),
            ("Edit(*.ts)", "write(*.ts)"),
            ("MultiEdit", "write(**)"),
            ("Write", "write(**)"),
            ("NotebookEdit", "write(**)"),
            ("Bash", "command(*)"),
            ("Bash(git status:*)", "command(git status *)"),
            ("Bash(git status)", "command(git status)"),
            ("Bash(npm run *)", "command(npm run *)"),
            ("Bash(npm run test:*)", "command(npm run test *)"),
            (
                "Bash(git log --format=a,b:*)",
                "command(git log --format=a,b *)",
            ),
            ("Bash(floti agent start:*)", "command(floti agent start *)"),
            (
                "Bash(floti desktop open:*)",
                "command(floti desktop open *)",
            ),
            ("PowerShell(Get-ChildItem:*)", "command(Get-ChildItem *)"),
            ("WebFetch", "web(fetch)"),
            ("WebFetch(domain:docs.rs)", "web(docs.rs)"),
            ("WebSearch", "web(search)"),
            (
                "mcp__floti-agents__agents_start",
                "tool(floti-agents/agents_start)",
            ),
            (
                "mcp__floti-plugin-trackr__get",
                "tool(floti-plugin-trackr/get)",
            ),
            ("mcp__floti-browser", "tool(floti-browser/*)"),
            ("mcp__floti-browser__*", "tool(floti-browser/*)"),
            ("Task", "tool(Task)"),
        ] {
            assert_eq!(shown(claude), floti, "{claude}");
            assert_eq!(rule(claude), rule(floti), "{claude}");
        }
    }

    #[test]
    fn what_is_not_a_rule_is_refused_by_name() {
        let refused = |text: &str| Rule::parse(text).unwrap_err();
        let error = refused("frobnicate(x)");
        assert_eq!(error.text, "frobnicate(x)");
        assert_eq!(
            error.to_string(),
            "`frobnicate(x)` is not a rule: it is not read, write, command, web or tool(...), \
             nor a rule in Claude Code's spelling"
        );
        refused("");
        refused("read");
        refused("read()");
        refused("read(x");
        refused("Bash(");
        refused("Bash()");
        refused("Bash(ls; rm x)");
        refused("command(ls > f)");
        refused("web(http://x/y)");
        refused("web()");
        refused("tool(a b)");
        refused("tool(/x)");
        refused("tool(a/)");
        refused("WebSearch(x)");
        refused("Task(x)");
        refused("mcp__");
        refused("mcp__a__b(x)");
        refused("lower");
        refused("x)");
    }

    #[test]
    fn a_rule_set_parses_from_the_grammar() {
        let set = RuleSet::parse(
            "# the design's example\n\
             allow: read(**), command(git status), command(pnpm test *), tool(floti-plugin-trackr/get)\n\
             \n\
             ask:   write(**), web(*)\n\
             deny:  command(rm *), write(.env*), read(~/.ssh/**)\n\
             allow: Bash(git log --format=a,b:*), mcp__floti-agents__agents_list\n\
             deny:\n",
        )
        .unwrap();
        let texts = |effect| {
            set.rules(effect)
                .iter()
                .map(Rule::to_string)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            texts(Effect::Allow),
            [
                "read(**)",
                "command(git status)",
                "command(pnpm test *)",
                "tool(floti-plugin-trackr/get)",
                "command(git log --format=a,b *)",
                "tool(floti-agents/agents_list)",
            ]
        );
        assert_eq!(texts(Effect::Ask), ["write(**)", "web(*)"]);
        assert_eq!(
            texts(Effect::Deny),
            ["command(rm *)", "write(.env*)", "read(~/.ssh/**)"]
        );
        assert_eq!(RuleSet::parse(&set.to_string()).unwrap(), set);
    }

    #[test]
    fn a_line_that_is_none_of_these_is_refused_naming_it() {
        let error = RuleSet::parse("allow: read(**)\npermit: read(**)").unwrap_err();
        assert_eq!(error.line, 2);
        assert_eq!(error.text, "permit: read(**)");
        assert_eq!(
            error.to_string(),
            "line 2 `permit: read(**)`: a line is `allow:`, `ask:` or `deny:` and its rules"
        );
        let error = RuleSet::parse("\n\ndeny: read(**), nonsense").unwrap_err();
        assert_eq!(error.line, 3);
        assert!(error.reason.contains("`nonsense` is not a rule"), "{error}");
        assert!(RuleSet::parse("just words").is_err());
        assert!(RuleSet::parse("allow: read(**),, write(**)").is_err());
        assert!(RuleSet::parse("Allow: read(**)").is_err());
    }

    #[test]
    fn rules_with_commas_and_quotes_split_as_written() {
        assert_eq!(
            split_list(" a(x, y), b , c(')', \",\")"),
            [" a(x, y)", " b ", " c(')', \",\")"]
        );
        assert_eq!(split_list("  "), Vec::<&str>::new());
        assert_eq!(split_list("a,"), ["a", ""]);
        assert_eq!(
            split_list(r"write(C:\x\), read(\\s\h\**)"),
            [r"write(C:\x\)", r" read(\\s\h\**)"]
        );
    }

    #[test]
    fn tool_subjects_match_names() {
        let tool = |text: &str| match rule(text).subject().clone() {
            Subject::Tool(tool) => tool,
            other => panic!("{other:?}"),
        };
        assert!(tool("tool(*)").matches(None, "Task"));
        assert!(tool("tool(*)").matches(Some("a"), "b"));
        assert!(tool("tool(Task)").matches(None, "Task"));
        assert!(!tool("tool(Task)").matches(Some("Task"), "x"));
        assert!(tool("tool(floti-agents/*)").matches(Some("floti-agents"), "agents_start"));
        assert!(!tool("tool(floti-agents/*)").matches(Some("floti-browser"), "browser_open"));
        assert!(!tool("tool(floti-agents/agents_start)").matches(None, "agents_start"));
        assert!(tool("tool(floti-plugin-*/get)").matches(Some("floti-plugin-trackr"), "get"));
    }
}
