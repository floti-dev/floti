//! Pi's events and answers, as `floti hook pi` reads and writes them. Both
//! ends are Floti's: the events are sent by its own extension
//! ([`super::extension`]), under the names Pi gives them.
//!
//! An event is one JSON object: `event`, the `pid` of Pi's process, `cwd`,
//! and `sessionId` and `sessionFile` where Pi says which conversation it is
//! in.
//!
//! | event | the session |
//! |---|---|
//! | `session_start` | idle |
//! | `agent_start` | working |
//! | `tool_call` (`toolName`, `input`) | working, and the call is decided |
//! | `ui_prompt_start` (`kind`) | blocked: on a permission for a `confirm`, else on a question |
//! | `ui_prompt_end` (`running`) | working where a run goes on, else idle |
//! | `agent_settled`, `session_shutdown` | idle |
//! | `ask_start`, `ask_end` (`toolName`, `input`) | as it was |
//!
//! The last two are the extension's own: its dialog for a tool call opens and
//! has closed. They keep what is asked for a client to be shown, and take it
//! away. A dialog of any other extension has none, and is answered in the
//! terminal.
//!
//! Only a tool call is answered: `{"answer":"allow"}`, `"ask"`, `"deny"` with
//! its `reason`, or `"none"`, with exit 0. Having nothing to say is said, so
//! that a hook that printed nothing is never taken for one that let a call
//! through. Exit 2 is a refusal, whatever was printed.
//!
//! Pi has no judge of its own, so what a mode would leave to one is asked.
//!
//! Its tools in Floti's kinds: `bash` and `powershell` are commands, each in
//! its own shell on every OS; `read`, `grep`, `find` and `ls` read their path,
//! or the folder Pi is in; `write` and `edit` write theirs;
//! `mcp__<server>__<tool>` is a tool of a server; `tool_search` and `codemode`
//! are bookkeeping, as a script reaches nothing but Pi's other tools, whose
//! calls come here one by one. Any other is a tool by its name.

use std::path::Path;

use floti_protocol::channels::sessions::PromptAction;
use serde::Deserialize;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use super::live;
use crate::agent::hook::request::{PromptPoint, PromptRequest, call_of};
use crate::agent::hook::{Answer, Event, EventFormat, NotUnderstood, Point, Reply, ToolCall};
use crate::agent::rules::{Action, PathStyle, Shell};
use crate::platform::path_style::{Native as NativePaths, PathSpelling};
use crate::session::BlockedKind;

/// Pi's format, named `pi`.
#[derive(Debug, Clone, Copy)]
pub struct PiFormat;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    event: String,
    #[serde(default)]
    pid: Option<u32>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    session_file: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    running: bool,
    #[serde(default)]
    tool_name: Option<String>,
    #[serde(default)]
    input: Value,
}

impl EventFormat for PiFormat {
    fn name(&self) -> &'static str {
        "pi"
    }

    fn read(
        &self,
        input: &[u8],
        _env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Event, NotUnderstood> {
        let input: Input = serde_json::from_slice(input)
            .map_err(|err| NotUnderstood::new(format!("the event does not read: {err}")))?;
        let point = match input.event.as_str() {
            "session_start" => Point::Start,
            "agent_start" => Point::Prompt,
            "tool_call" => Point::BeforeTool(tool_call(
                input
                    .tool_name
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| NotUnderstood::new("a tool_call event names no tool"))?,
                &input.input,
                input.cwd.as_deref(),
                NativePaths.style(),
            )?),
            "ui_prompt_start" => Point::Blocked(match input.kind.as_deref() {
                Some("confirm") => BlockedKind::Permission,
                _ => BlockedKind::Question,
            }),
            "ui_prompt_end" if input.running => Point::AfterTool,
            "ui_prompt_end" | "agent_settled" | "session_shutdown" => Point::TurnEnd,
            _ => Point::Other,
        };
        Ok(Event {
            conversation_id: input.session_id.filter(|id| !id.is_empty()),
            agent_pid: input.pid,
            point,
        })
    }

    fn conversation_file(&self, input: &[u8]) -> Option<String> {
        serde_json::from_slice::<Input>(input)
            .ok()?
            .session_file
            .filter(|file| !file.is_empty())
    }

    fn prompt(&self, input: &[u8]) -> Option<PromptPoint> {
        let Input {
            event,
            tool_name,
            input,
            ..
        } = serde_json::from_slice(input).ok()?;
        let tool = tool_name.unwrap_or_default();
        let call = call_of(&tool, &input, None);
        match event.as_str() {
            "ask_start" => Some(PromptPoint::Asked {
                call,
                request: request(&tool, &input),
            }),
            "ask_end" => Some(PromptPoint::Finished { call }),
            _ => None,
        }
    }

    fn refusal_code(&self) -> Option<u8> {
        Some(2)
    }

    fn reply(&self, answer: Answer, point: Option<&Point>) -> Reply {
        let output = match (answer, point) {
            (_, Some(point)) if !matches!(point, Point::BeforeTool(_)) => return Reply::silent(),
            (Answer::Allow, _) => serde_json::json!({ "answer": "allow" }),
            (Answer::None, Some(Point::BeforeTool(ToolCall::Bookkeeping))) => {
                serde_json::json!({ "answer": "none" })
            }
            // Left to the agent's own judge, which Pi has none of.
            (Answer::Ask | Answer::AskByRule | Answer::None, _) => {
                serde_json::json!({ "answer": "ask" })
            }
            (Answer::Deny(why), _) => serde_json::json!({ "answer": "deny", "reason": why }),
        };
        Reply {
            stdout: format!("{output}\n").into_bytes(),
            code: 0,
        }
    }
}

/// What the extension asks a person for when it asks to use `tool` on `input`.
fn request(tool: &str, input: &Value) -> PromptRequest {
    let field = |name: &str| input.get(name).and_then(Value::as_str);
    match tool {
        "bash" | "powershell" => PromptRequest::new(PromptAction::Run, tool, field("command")),
        "write" | "edit" => PromptRequest::new(PromptAction::Edit, tool, field("path"))
            .editing(live::edited(tool, input, None).map(|edit| vec![edit])),
        "read" => PromptRequest::new(PromptAction::Other, tool, field("path")),
        _ => PromptRequest::new(PromptAction::Other, tool, Some(&input.to_string())),
    }
}

/// Pi's tool `name` called with `input` in `cwd`, as Floti's action.
fn tool_call(
    name: &str,
    input: &Value,
    cwd: Option<&str>,
    style: PathStyle,
) -> Result<ToolCall, NotUnderstood> {
    let field = |field: &str| input.get(field).and_then(Value::as_str);
    let missing = |field: &str| NotUnderstood::new(format!("{name}'s input has no {field}"));
    let on_path = |path: &str,
                   spelled: &dyn Fn(&str) -> Vec<String>,
                   action: fn(String) -> Action| {
        // An address is spelled otherwise in the path it names.
        let address = path.starts_with("file://");
        let mut actions: Vec<Action> = if address {
            placed(path, cwd, style)
        } else {
            Some(path.to_owned())
        }
        .and_then(|path| places(spelled(&path), cwd, style))
        .ok_or_else(|| NotUnderstood::new(format!("{name}'s path is not one of this computer")))?
        .into_iter()
        .map(action)
        .collect();
        Ok(match actions.len() {
            1 => ToolCall::Action(actions.remove(0)),
            _ => ToolCall::Actions(actions),
        })
    };
    let read = |path| Action::Read { path };
    let write = |path| Action::Write { path };
    let action = match name {
        "bash" | "powershell" => Action::Command {
            line: field("command")
                .ok_or_else(|| missing("command"))?
                .to_owned(),
            shell: if name == "bash" {
                Shell::Posix
            } else {
                Shell::PowerShell
            },
            cwd: cwd.map(str::to_owned),
        },
        "read" | "write" | "edit" => {
            let path = field("path").ok_or_else(|| missing("path"))?;
            return match name {
                "read" => on_path(path, &looked_up, read),
                "edit" => on_path(path, &looked_up, write),
                _ => on_path(path, &as_written, write),
            };
        }
        "grep" | "find" | "ls" => {
            let path = match input.get("path") {
                None | Some(Value::Null) => ".",
                Some(path) => path.as_str().ok_or_else(|| missing("path"))?,
            };
            return on_path(path, &looked_up, read);
        }
        "tool_search" | "codemode" => return Ok(ToolCall::Bookkeeping),
        name => {
            let served = name
                .strip_prefix("mcp__")
                .and_then(|rest| rest.split_once("__"))
                .filter(|(server, tool)| !server.is_empty() && !tool.is_empty());
            match served {
                Some((server, tool)) => Action::Tool {
                    server: Some(server.to_owned()),
                    name: tool.to_owned(),
                },
                None => Action::Tool {
                    server: None,
                    name: name.to_owned(),
                },
            }
        }
    };
    Ok(ToolCall::Action(action))
}

/// The spellings of `path` Pi's `write` may take it in. A rule has to name
/// what is opened, not what was asked for. Pi takes the path as written from
/// 1.11; before that it drops one leading `@` and takes any Unicode space for
/// a plain one. An event does not say which Pi sent it, so both are answered.
fn as_written(path: &str) -> Vec<String> {
    let spaced = plain_spaces(path);
    let before = spaced.strip_prefix('@').unwrap_or(&spaced).to_owned();
    vec![path.to_owned(), before]
}

/// The spellings of `path` a tool that needs an existing entry may open it by.
/// Where none is there as written, Pi looks for the names macOS gives files
/// that a model types otherwise: a narrow space before AM or PM, decomposed
/// accents, a curly apostrophe, each also with every Unicode space a plain
/// one. What exists when Pi looks is not known here, so all are answered.
fn looked_up(path: &str) -> Vec<String> {
    let spaced = plain_spaces(path);
    as_written(path)
        .iter()
        .chain([&spaced])
        .flat_map(|path| {
            let decomposed: String = path.nfd().collect();
            [
                path.clone(),
                narrow_before_am_pm(path),
                path.replace('\'', "\u{2019}"),
                decomposed.replace('\'', "\u{2019}"),
                decomposed,
            ]
        })
        .collect()
}

fn plain_spaces(path: &str) -> String {
    path.chars()
        .map(|c| match c {
            '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => ' ',
            c => c,
        })
        .collect()
}

/// `path` with a narrow no-break space for the plain one before each `AM.` or
/// `PM.`, in either case.
fn narrow_before_am_pm(path: &str) -> String {
    path.char_indices()
        .map(|(at, c)| match &path.as_bytes()[at..] {
            [b' ', b'a' | b'A' | b'p' | b'P', b'm' | b'M', b'.', ..] => '\u{202F}',
            _ => c,
        })
        .collect()
}

/// Where `spellings`, given to a tool in `cwd`, are, each place once. `None`
/// for an address that is no file here.
fn places(spellings: Vec<String>, cwd: Option<&str>, style: PathStyle) -> Option<Vec<String>> {
    let mut places: Vec<String> = Vec::new();
    for spelling in spellings {
        let place = placed(&spelling, cwd, style)?;
        if !places.contains(&place) {
            places.push(place);
        }
    }
    Some(places)
}

/// `path` as every Pi places it, from `cwd`: a `file:` address is its path
/// and, on Windows, a POSIX shell's `/c/x` is `C:\x`.
fn placed(path: &str, cwd: Option<&str>, style: PathStyle) -> Option<String> {
    if path.starts_with("file://") {
        let file = url::Url::parse(path).ok()?.to_file_path().ok()?;
        return Some(file.to_string_lossy().into_owned());
    }
    if style == PathStyle::Windows
        && let Some(path) = shell_drive(path)
    {
        return Some(path);
    }
    let home = path == "~"
        || path.starts_with("~/")
        || (style == PathStyle::Windows && path.starts_with("~\\"));
    Some(match cwd {
        Some(cwd) if !home && Path::new(path).is_relative() => {
            Path::new(cwd).join(path).to_string_lossy().into_owned()
        }
        _ => path.to_owned(),
    })
}

/// `/c/x`, `/mnt/c/x` or `/cygdrive/c/x` as `C:\x`.
fn shell_drive(path: &str) -> Option<String> {
    if path.contains('\\') {
        return None;
    }
    let rest = path.strip_prefix('/')?;
    let rest = ["mnt/", "cygdrive/"]
        .into_iter()
        .find_map(|mount| {
            rest.get(..mount.len())
                .filter(|start| start.eq_ignore_ascii_case(mount))
                .map(|_| &rest[mount.len()..])
        })
        .unwrap_or(rest);
    let (drive, inside) = rest.split_once('/').unwrap_or((rest, ""));
    let mut letters = drive.chars();
    let letter = letters.next().filter(char::is_ascii_alphabetic)?;
    letters.next().is_none().then(|| {
        format!(
            "{}:\\{}",
            letter.to_ascii_uppercase(),
            inside.replace('/', "\\")
        )
    })
}

#[cfg(test)]
mod tests;
