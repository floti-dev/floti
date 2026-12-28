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

use serde::Deserialize;
use serde_json::Value;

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
            (Answer::Ask | Answer::None, _) => serde_json::json!({ "answer": "ask" }),
            (Answer::Deny(why), _) => serde_json::json!({ "answer": "deny", "reason": why }),
        };
        Reply {
            stdout: format!("{output}\n").into_bytes(),
            code: 0,
        }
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
    let on_path = |path: &str, action: fn(String) -> Action| {
        let mut actions = opened(path, cwd, style)
            .ok_or_else(|| {
                NotUnderstood::new(format!("{name}'s path is not one of this computer"))
            })?
            .into_iter()
            .map(action);
        Ok(match (actions.next(), actions.next()) {
            (Some(only), None) => ToolCall::Action(only),
            (first, second) => ToolCall::Actions(first.into_iter().chain(second).collect()),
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
        "read" => return on_path(field("path").ok_or_else(|| missing("path"))?, read),
        "write" | "edit" => return on_path(field("path").ok_or_else(|| missing("path"))?, write),
        "grep" | "find" | "ls" => {
            let path = match input.get("path") {
                None | Some(Value::Null) => ".",
                Some(path) => path.as_str().ok_or_else(|| missing("path"))?,
            };
            return on_path(path, read);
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

/// The files Pi's tools may open for `path`, given to one in `cwd`. A rule has
/// to name what is opened, not what was written. Pi takes the path as it is
/// from 1.11; before that it drops one leading `@` and takes any Unicode space
/// for a plain one. An event does not say which Pi sent it, so where the two
/// differ both are answered. `None` for an address that is no file here.
fn opened(path: &str, cwd: Option<&str>, style: PathStyle) -> Option<Vec<String>> {
    let spaced: String = path
        .chars()
        .map(|c| match c {
            '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => ' ',
            c => c,
        })
        .collect();
    let mut files = vec![placed(path, cwd, style)?];
    let before = spaced.strip_prefix('@').unwrap_or(&spaced);
    if before != path {
        files.push(placed(before, cwd, style)?);
    }
    Some(files)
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
