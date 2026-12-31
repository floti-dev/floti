//! `floti hook`: the one program that applies a launch's rules inside an
//! agent and reports what the session is doing.
//!
//! The agent runs `floti hook <format>` at the points of a session its hooks
//! offer: when it starts, before a tool runs, when it is blocked on a person
//! and when a turn ends. The event comes on standard input in the agent's own
//! format, which `<format>` names ([`format`]); the hook reads it into
//! Floti's terms ([`Event`]), and:
//!
//! - before a tool, and at a permission request where the format answers
//!   one, reads the launch's rules and mode from `rules.json` in the launch
//!   folder `FLOTI_LAUNCH_DIR` names, decides with the matcher
//!   ([`super::rules`]) and answers allow, ask or deny in the agent's format
//!   for that point, or nothing for Defer, which leaves the action to the
//!   agent's own judge.
//!   A tool the format calls the agent's own bookkeeping (a to-do list, a
//!   plan, a question to the person) acts on nothing outside the session: it
//!   is given no answer and never reaches the matcher;
//! - at every point that says what the session is doing, writes the status,
//!   the conversation id, the agent's process and the time into
//!   `status.json` in the same folder, whole or not at all, where the host
//!   reads them for a backend whose status comes from the hook;
//! - keeps in the same folder what a permission request it leaves to the
//!   agent's own prompt asks for ([`request`]), and takes it away once the
//!   tool has finished. Its answer is the same whether or not it could.
//!
//! It fails closed: rules it cannot read, an event it does not understand,
//! or a fault of its own (a panic) are answered ask, or deny in Don't ask,
//! and never allow. Don't ask is the mode the rules name, or, when they
//! cannot be read, the mode the agent's event says it runs in. In Don't ask
//! nothing prompts, so every ask, an ask rule's included, is answered deny.
//! An answer it cannot write whole, an allow too, becomes the exit code the
//! agent takes as a refusal, where it has one
//! ([`EventFormat::refusal_code`]): printing nothing would be no answer.
//!
//! An input that stays open after the process the hook answers to has ended,
//! the agent or else what started the hook, is given up on ([`input`]), and
//! fails closed like any other event it cannot read.
//!
//! It runs once per tool call, so it starts nothing: no runtime, no log, no
//! configuration beyond the launch folder, no process and no network. It
//! shows no window: it is a console program the agent starts, and it uses the
//! agent's own console.

mod floti;
mod input;
mod launch;
pub mod request;

use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use floti_protocol::channels::common::PermissionMode;

use super::launch_folder::{ContextTold, HookState, HookStatus, write_context, write_status};
use super::rules::{Action, Cause, Decision, LaunchRules, RULES_FILE, Reason, Rule, Verdict};
use super::{ToolRule, antigravity, claude_code, codex, opencode, pi};
use crate::session::{BlockedKind, LAUNCH_DIR_ENV};

pub use floti::FlotiFormat;
pub use launch::{HookCommand, launch_rules};
use request::PromptPoint;

/// How `floti hook` is run, for its usage line.
pub const USAGE: &str = "usage: floti hook <format>";

/// One event an agent ran the hook for, in Floti's terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// The conversation the agent says it is in.
    pub conversation_id: Option<String>,
    /// The agent's own process, when the event or its environment says.
    pub agent_pid: Option<u32>,
    pub point: Point,
}

/// Where in a session an event comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Point {
    /// The session started, or began a new conversation: idle until its
    /// first turn.
    Start,
    /// A turn began: the person submitted a prompt.
    Prompt,
    /// A tool is about to run.
    BeforeTool(ToolCall),
    /// A tool finished or failed, and the turn goes on. It also ends a
    /// blocked state: the person answered.
    AfterTool,
    /// The agent waits on a person.
    Blocked(BlockedKind),
    /// The agent is about to ask a person whether a tool may run, and asks
    /// the hook first: a decided point, answered allow or deny, for a format
    /// whose agent takes an answer there. Unanswered, its prompt shows.
    PermissionRequest(ToolCall),
    /// The turn ended.
    TurnEnd,
    /// The turn failed, with what the agent said.
    Failed(Option<String>),
    /// An event that says nothing about what the session is doing.
    Other,
}

/// A tool about to run, as the format's tool map reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCall {
    /// An action the matcher decides.
    Action(Action),
    /// Several actions one call takes together, such as a patch that writes
    /// more than one file: each is decided, and the call is answered by the
    /// most restrictive decision.
    Actions(Vec<Action>),
    /// One of the agent's own bookkeeping tools, which acts on nothing
    /// outside the session.
    Bookkeeping,
}

/// An event the hook does not understand, saying why.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NotUnderstood(pub String);

impl NotUnderstood {
    pub fn new(why: impl Into<String>) -> Self {
        Self(why.into())
    }
}

/// What the hook tells the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Allow,
    /// A person is asked, as the session's mode asks about what no rule names.
    Ask,
    /// A person is asked, as a rule says so.
    AskByRule,
    /// A refusal, with the one sentence that says why ([`Reason`]'s, or the
    /// hook's own when it could not decide). It goes only to the agent that
    /// tried the action, and is never logged.
    Deny(String),
    /// No answer: the agent goes on as it would without the hook.
    None,
}

/// An answer as the agent reads it: what the hook prints and its exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub stdout: Vec<u8>,
    pub code: u8,
}

impl Reply {
    /// Nothing printed, exit 0.
    pub fn silent() -> Self {
        Self {
            stdout: Vec::new(),
            code: 0,
        }
    }

    /// Nothing printed, exit 2: the hook's last word when even its format
    /// failed to spell an answer. An agent reads a failed hook as no allow,
    /// and Claude Code reads exit 2 before a tool as a refusal of it.
    pub fn failed() -> Self {
        Self {
            stdout: Vec::new(),
            code: 2,
        }
    }
}

/// One agent's hook events and answers: how its events read in Floti's
/// terms, its tool map (which of its tools is which kind of action, or
/// bookkeeping) and how it spells each answer.
pub trait EventFormat: Send + Sync {
    /// The name `floti hook <format>` is given.
    fn name(&self) -> &'static str;

    /// The event on the hook's input. `env` reads a variable of the hook's
    /// own environment, which the agent passed on.
    ///
    /// # Errors
    ///
    /// [`NotUnderstood`] for input that is not an event of this format, or a
    /// tool call whose input it cannot read.
    fn read(
        &self,
        input: &[u8],
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Event, NotUnderstood>;

    /// `answer` as the agent reads it at `point`, the point it answers:
    /// before a tool, at a permission request, or `None` for an event that
    /// could not be read. An agent may take only some answers at a point, so
    /// one it does not take there is spelled as the nearest it does, never
    /// looser.
    fn reply(&self, answer: Answer, point: Option<&Point>) -> Reply;

    /// The exit code the agent takes as a refusal of the action it asked
    /// about, whatever was printed, or `None` for an agent that takes none:
    /// what the hook ends with when its answer cannot be written.
    fn refusal_code(&self) -> Option<u8>;

    /// What the event on `input` says of the agent's own permission prompts:
    /// that it is about to ask a person, or that a tool it may have asked
    /// about finished. Every request is told, one that cannot be shown whole
    /// too, since a prompt nobody counted would be taken for another.
    fn prompt(&self, _input: &[u8]) -> Option<PromptPoint> {
        None
    }

    /// What the event and the environment the agent runs the hook in say of
    /// the session's context. `None`, the default, for an agent whose records
    /// say it all.
    fn context(&self, _input: &[u8], _env: &dyn Fn(&str) -> Option<String>) -> Option<ContextTold> {
        None
    }

    /// The agent's own process, for an agent whose environment names it: the
    /// hook gives up on its input once that process has ended.
    fn agent_pid(&self, _env: &dyn Fn(&str) -> Option<String>) -> Option<u32> {
        None
    }

    /// Whether the agent's own modes stand for Floti's: launched in the same
    /// mode, it decides every action no rule of the launch names, so the
    /// hook answers only the rules and gives no answer to the rest. A format
    /// whose agent has no modes of its own leaves the rest to the mode table
    /// of [`crate::agent::rules`].
    fn modes_are_its_own(&self) -> bool {
        false
    }

    /// The mode the agent says it runs in, read from `input` alone, or
    /// `None` when its events do not say or this one does not read. The hook
    /// fails closed by it when the launch's rules cannot be read.
    fn mode_named(&self, _input: &[u8]) -> Option<PermissionMode> {
        None
    }

    /// The file the agent keeps its conversation in, for an agent whose
    /// events name it.
    fn conversation_file(&self, _input: &[u8]) -> Option<String> {
        None
    }

    /// Whether the agent goes ahead on every answer short of a refusal, so
    /// that when the hook cannot decide (an event it cannot read, rules it
    /// cannot read, a fault of its own) it must refuse rather than ask. A
    /// rule's own ask is still answered as an ask.
    fn refuses_when_undecided(&self) -> bool {
        false
    }
}

/// The format `floti hook <name>` reads, or `None` for a name no format has.
pub fn format(name: &str) -> Option<&'static dyn EventFormat> {
    let formats: [&'static dyn EventFormat; 6] = [
        &FlotiFormat,
        &claude_code::hook::ClaudeCodeFormat,
        &codex::hook::CodexFormat,
        &antigravity::hook::AntigravityFormat,
        &pi::hook::PiFormat,
        &opencode::hook::OpenCodeFormat,
    ];
    formats.into_iter().find(|format| format.name() == name)
}

/// A launch's rules, as the hook could read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rules {
    Read(Box<LaunchRules>),
    /// `rules.json` could not be read or does not parse, or no launch folder
    /// was named. `mode` is the mode it names when that much reads.
    Unreadable {
        mode: Option<PermissionMode>,
    },
}

impl Rules {
    /// The launch's rules from the launch folder `folder`.
    pub fn read(folder: Option<&Path>) -> Self {
        let text = folder.and_then(|folder| std::fs::read_to_string(folder.join(RULES_FILE)).ok());
        let Some(text) = text else {
            return Self::Unreadable { mode: None };
        };
        match LaunchRules::from_json(&text) {
            Ok(rules) => Self::Read(Box::new(rules)),
            Err(_) => Self::Unreadable {
                mode: mode_named_in(&text),
            },
        }
    }

    fn mode(&self) -> Option<PermissionMode> {
        match self {
            Self::Read(rules) => Some(rules.mode),
            Self::Unreadable { mode } => *mode,
        }
    }
}

/// The mode a `rules.json` that does not parse names, when that much reads:
/// it only chooses between ask and deny.
fn mode_named_in(text: &str) -> Option<PermissionMode> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    serde_json::from_value(value.get("mode")?.clone()).ok()
}

/// What one run of the hook does: the reply it gives and the status it
/// writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub reply: Reply,
    pub status: Option<HookStatus>,
    /// Why the event was not understood, for standard error.
    pub problem: Option<NotUnderstood>,
}

/// What the hook does with `input` in `format`, with the launch's rules read
/// by `rules` (only when an answer needs them) at `now_ms`.
pub fn handle(
    format: &dyn EventFormat,
    input: &[u8],
    rules: impl FnOnce() -> Rules,
    env: &dyn Fn(&str) -> Option<String>,
    now_ms: u64,
) -> Outcome {
    let event = match format.read(input, env) {
        Ok(event) => event,
        Err(problem) => {
            return Outcome {
                reply: format.reply(
                    fail_closed(format, rules().mode(), input, UNREAD_EVENT),
                    None,
                ),
                status: None,
                problem: Some(problem),
            };
        }
    };
    let answer = match &event.point {
        Point::BeforeTool(call) | Point::PermissionRequest(call) => {
            let actions = match call {
                ToolCall::Action(action) => std::slice::from_ref(action),
                ToolCall::Actions(actions) => actions.as_slice(),
                ToolCall::Bookkeeping => &[],
            };
            if actions.is_empty() {
                Answer::None
            } else {
                match rules() {
                    Rules::Read(rules) => {
                        let verdict = actions
                            .iter()
                            .map(|action| {
                                if format.modes_are_its_own() {
                                    rules.judge_by_rules(action)
                                } else {
                                    rules.judge(action)
                                }
                            })
                            .reduce(Verdict::or_worse)
                            .expect("at least one action");
                        answer_for(rules.mode, verdict)
                    }
                    Rules::Unreadable { mode } => fail_closed(format, mode, input, UNREAD_RULES),
                }
            }
        }
        _ => Answer::None,
    };
    let state = match &event.point {
        Point::Start | Point::TurnEnd => Some(HookState::Idle),
        Point::Prompt | Point::BeforeTool(_) | Point::AfterTool => Some(HookState::Working),
        Point::Blocked(kind) => Some(HookState::Blocked(*kind)),
        // Answered, the request is settled and the turn goes on; otherwise
        // the agent's own prompt shows.
        Point::PermissionRequest(_) => Some(match answer {
            Answer::Allow | Answer::Deny(_) => HookState::Working,
            Answer::Ask | Answer::AskByRule | Answer::None => {
                HookState::Blocked(BlockedKind::Permission)
            }
        }),
        Point::Failed(message) => Some(HookState::Error(message.clone())),
        Point::Other => None,
    };
    Outcome {
        reply: format.reply(answer, Some(&event.point)),
        status: state.map(|state| HookStatus {
            state,
            conversation_id: event.conversation_id,
            conversation_file: format.conversation_file(input),
            agent_pid: event.agent_pid,
            mode: format.mode_named(input),
            at_ms: now_ms,
        }),
        problem: None,
    }
}

/// The hook's refusal when an event cannot be read, a rules file cannot be
/// read, or the hook itself failed: it decided nothing, so it names no rule.
const UNREAD_EVENT: &str = "Floti refused it: Floti could not read the agent's event for it.";
const UNREAD_RULES: &str = "Floti refused it: Floti could not read this session's rules.";
const HOOK_FAILED: &str = "Floti refused it: Floti's hook failed while deciding it.";

/// Said on standard error with an answer that could not be written. An agent
/// may show it to its model as the refusal's reason.
const UNWRITTEN: &str = "Floti's hook could not write its answer, so the action is not allowed";

/// The hook's exit code when its answer could not be written and the agent
/// takes no code as a refusal: a failed hook, for the agent to note.
const UNWRITTEN_CODE: u8 = 1;

/// The matcher's verdict as the hook answers it in `mode`.
fn answer_for(mode: PermissionMode, verdict: Verdict) -> Answer {
    // The matcher gives every Deny and Ask a reason; the fallback is never
    // expected to be read.
    let refusal = |reason: Option<Reason>| {
        Answer::Deny(reason.map_or_else(
            || "Floti refused it: this session's rules or its mode do not allow it.".to_owned(),
            |reason| reason.to_string(),
        ))
    };
    match verdict.decision {
        Decision::Allow => Answer::Allow,
        Decision::Defer => Answer::None,
        // An agent's prompt shows even in its own don't-ask mode, so in
        // Don't ask an ask is refused instead, by the mode.
        Decision::Ask if mode == PermissionMode::DontAsk => {
            refusal(verdict.reason.map(|reason| Reason {
                cause: Cause::Mode {
                    mode,
                    kind: reason.action.kind(),
                },
                action: reason.action,
            }))
        }
        Decision::Ask => match verdict.reason {
            Some(reason) if !reason.is_by_mode() => Answer::AskByRule,
            _ => Answer::Ask,
        },
        Decision::Deny => refusal(verdict.reason),
    }
}

/// [`handle`], failing closed should it panic: the answer is then
/// [`fail_closed`]'s, and no status is written. A panic is a fault in the
/// hook, and a hook that dies is no answer to an agent, which then goes on
/// under its own mode without the launch's rules. What the fallback reads
/// (the rules' mode, the event's) is guarded the same way, so a second fault
/// gives [`Reply::failed`] rather than nothing.
pub fn handle_guarded(
    format: &dyn EventFormat,
    input: &[u8],
    rules: impl Fn() -> Rules,
    env: &dyn Fn(&str) -> Option<String>,
    now_ms: u64,
) -> Outcome {
    if let Ok(outcome) = catch_unwind(AssertUnwindSafe(|| {
        handle(format, input, &rules, env, now_ms)
    })) {
        return outcome;
    }
    let reply = catch_unwind(AssertUnwindSafe(|| {
        let mode = catch_unwind(AssertUnwindSafe(|| rules().mode()))
            .ok()
            .flatten();
        format.reply(fail_closed(format, mode, input, HOOK_FAILED), None)
    }))
    .unwrap_or_else(|_| Reply::failed());
    Outcome {
        reply,
        status: None,
        problem: None,
    }
}

/// The answer when the hook cannot decide: deny for a format whose agent
/// goes ahead on anything else ([`EventFormat::refuses_when_undecided`]);
/// otherwise ask, or deny in Don't ask, which either the launch's rules
/// (`rules`) or the agent's event `input` may say it is in. A refusal says
/// `why`, one of the hook's own sentences.
fn fail_closed(
    format: &dyn EventFormat,
    rules: Option<PermissionMode>,
    input: &[u8],
    why: &str,
) -> Answer {
    let named = format.mode_named(input);
    if format.refuses_when_undecided() || [rules, named].contains(&Some(PermissionMode::DontAsk)) {
        Answer::Deny(why.to_owned())
    } else {
        Answer::Ask
    }
}

/// Whether a launch whose rules `floti hook` decides enforces `rule`: every
/// rule Floti's grammar reads, and every mode but Auto, which is the agent's
/// own judge.
pub fn enforces(rule: &ToolRule) -> bool {
    match rule {
        ToolRule::PermissionMode(mode) => *mode != PermissionMode::Auto,
        ToolRule::AllowedTool(text) | ToolRule::DisallowedTool(text) => Rule::parse(text).is_ok(),
    }
}

/// `floti hook <format>`: reads the event on standard input, writes the
/// status into the launch folder, prints the answer and answers the exit
/// code.
pub fn run(args: &[String]) -> u8 {
    let [name] = args else {
        eprintln!("{USAGE}");
        return 1;
    };
    let Some(format) = format(name) else {
        eprintln!("floti hook: no agent's events are called `{name}`.\n{USAGE}");
        return 1;
    };
    let folder: Option<PathBuf> = std::env::var_os(LAUNCH_DIR_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let env = |name: &str| std::env::var(name).ok();
    let input = input::read(format.agent_pid(&env), &mut std::io::stderr());
    let now = now_ms();
    let outcome = handle_guarded(format, &input, || Rules::read(folder.as_deref()), &env, now);
    if let Some(problem) = &outcome.problem {
        // A panic here would be no answer.
        let _ = writeln!(std::io::stderr(), "floti hook: {problem}");
    }
    // Before the answer, which is what lets the agent go on to its next
    // event.
    if let Some(folder) = &folder {
        let state = outcome.status.as_ref().map(|status| &status.state);
        note_prompt(format, &input, folder, state, now);
        note_context(format, &input, &env, folder);
        if let Some(status) = &outcome.status {
            let _ = write_status(folder, status);
        }
    }
    hand_over(
        format,
        &outcome.reply,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr(),
    )
}

/// Writes `reply` to `stdout`, and answers the code to exit with: the
/// reply's own, or [`EventFormat::refusal_code`] when it could not be written
/// whole, which `stderr` is told.
fn hand_over(
    format: &dyn EventFormat,
    reply: &Reply,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    if reply.stdout.is_empty() {
        return reply.code;
    }
    let written = stdout
        .write_all(&reply.stdout)
        .and_then(|()| stdout.flush());
    let Err(err) = written else {
        return reply.code;
    };
    let _ = writeln!(stderr, "{UNWRITTEN}: {err}");
    format.refusal_code().unwrap_or(UNWRITTEN_CODE)
}

/// Keeps the request in `input`, which came at `now_ms`, in `folder` unless
/// `state` says the hook answered it, and takes one away whose tool finished.
/// One the hook could not make out, which has no state, is kept too: the agent
/// may ask it, and it has to be counted. Nothing that goes wrong here reaches
/// the agent.
fn note_prompt(
    format: &dyn EventFormat,
    input: &[u8],
    folder: &Path,
    state: Option<&HookState>,
    now_ms: u64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| match format.prompt(input) {
        Some(PromptPoint::Asked { call, request })
            if state.is_none_or(|state| matches!(state, HookState::Blocked(_))) =>
        {
            request::keep_request(folder, &call, now_ms, request)
        }
        Some(PromptPoint::Finished { call }) => request::finish_request(folder, &call),
        _ => Ok(()),
    }));
}

/// Keeps in `folder` what the event `input` and the agent's environment say of
/// its context. Nothing that goes wrong here reaches the agent.
fn note_context(
    format: &dyn EventFormat,
    input: &[u8],
    env: &dyn Fn(&str) -> Option<String>,
    folder: &Path,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        format
            .context(input, env)
            .map_or(Ok(()), |told| write_context(folder, told))
    }));
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod tests;
