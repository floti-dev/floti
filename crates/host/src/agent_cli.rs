//! `floti agent`: the agents family from a session's own shell.
//!
//! `floti agent start --task <text>` starts an agent of the session's own and
//! prints its name; `floti agent send <name> <text>` types a turn into it;
//! `floti agent read <name>` prints its screen as plain text;
//! `floti agent stop <name>` ends it, and `--keep` marks it as one to resume
//! later (it leaves the user's window either way); `floti agent rename <name>
//! <new name>` renames it; `floti agent wait` prints the news its
//! agents have for the session, and `--background` says it runs as a
//! background command. Each is the `agents_start`, `agents_send`,
//! `agents_read`, `agents_stop`, `agents_rename` or `agents_wait` tool called over the same
//! endpoint a session's agent tools use, so the host answers one way whoever
//! asks and the same limits, folder rule and own-children rule apply. The session is
//! known by the bearer token in `FLOTI_AGENT_TOKEN` and the address in
//! `FLOTI_AGENT_URL`, which the host puts in the environment of every session
//! it gave the agents family. Nothing here names a session: the token is the
//! whole of who is asking.
//!
//! `floti agent run [--name <name>] [--wait] -- <command...>` is the
//! `agents_run` tool: it runs a command for the user to watch, in the
//! session's folder, as a command child. With `--wait` it returns once the
//! command exits and ends with the command's own exit status.
//!
//! **A wait is a command that stays.** `floti agent wait` and
//! `floti agent start --wait` and `floti agent run --wait` hold until there is news where the session's
//! agent is woken by a finished background command (the host decides: a
//! request says only that it comes from a shell, by the `x-floti-shell`
//! header), and the host keeps the connection alive with an event each minute.
//! The command prints what the tool returned and exits; one that is cut off
//! (the host restarted, the connection went) says so and exits 1, and runs
//! again to get the news, which the host keeps until an answer has reached
//! its caller. A wait in the foreground holds up the agent's turn, so a person
//! typing into the session ends it at once; `floti agent wait --background`,
//! run as a background command, holds up nothing, and a person typing does
//! not end it.
//!
//! `floti session title <text>` titles the session it runs in, as its
//! `session_title` tool does, and `floti session send [--now] [--wait] <number>
//! <text>` sends another session the host runs a message, as its
//! `sessions_send` tool does, and `floti session notify <text>` sends the user
//! a notification, as its `notify_user` tool does, and `floti session share
//! <port>` and `floti session unshare <port>` make and end a link to a server
//! of its own, as `share_link` and `share_stop` do. `floti session read`,
//! `history`, `resume`, `rename`, `stop`, `level`, `projects`, `profiles` and `workspace` are
//! `session_read`, `sessions_history`, `sessions_resume`, `sessions_rename`, `session_stop`,
//! `session_level`, `projects_list`,
//! `profiles` and `workspace_create`. All are the floti-sessions family at
//! `FLOTI_AGENT_SESSIONS_URL`, with the same token. Several words are one
//! title or one text, so an unquoted one works as a quoted one does.
//!
//! The token goes only to a loopback address and is never printed or put in
//! an error. A refusal is printed to standard error and the exit status is 1,
//! so a script and a model both see it; with `--json` the answer is the
//! tool's JSON.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde_json::{Value, json};

use crate::agent_tools::SHELL_HEADER;

/// The variable that carries the family's address.
pub const URL_VAR: &str = "FLOTI_AGENT_URL";

/// The variable that carries the session's token.
pub const TOKEN_VAR: &str = "FLOTI_AGENT_TOKEN";

/// The variable that carries the address of the session's floti-sessions
/// family, which `floti session title` calls. Its name starts as the agents
/// family's do, so what the host strips from an inherited environment strips
/// it too.
pub const SESSIONS_URL_VAR: &str = "FLOTI_AGENT_SESSIONS_URL";

/// What `floti session` accepts.
pub const SESSION_USAGE: &str = "usage: floti session title <text>\n       floti session send [--now] [--wait] <session number> [--] <text>\n       floti session send --cancel <message> <session number>\n       floti session notify [--asked] [--] <text>\n       floti session share [--public] <port>|--artifact <id>\n       floti session unshare <port>|--artifact <id>\n       floti session read [--output] [--before <place>] [--search <text>] <session number>|past <past>\n       floti session history [--search <text>] [--folder <text>] [--since <day>] [--until <day>] [--limit <n>] [<title>]\n       floti session resume <past>\n       floti session rename <session>|past <past> <name>\n       floti session stop [--turn|--background] <session>\n       floti session level [<session>] [every|needsMe|off|default]\n       floti session projects [--rescan]\n       floti session profiles [save <name> [--<choice> <value>]... | delete <name>]\n       floti session workspace <folder> [--template <name>]";

/// What `floti agent` accepts.
pub const USAGE: &str = "usage: floti agent start --task <text> [--agent <name>] [--backend <id>] [--folder <path>] [--profile <name>] [--name <name>] [--worktree <name>] [--model <model>] [--effort <level>] [--outlive] [--can-start] [--wait] [--json]\n       floti agent start --resume <name> --task <text> [--model <model>] [--effort <level>] [--wait] [--json]\n       floti agent start --standalone --task <text> [the same choices but --outlive, --can-start and --wait] [--json]\n       floti agent send [--interrupt | --now] [--wait] [--json] <name> [--] <text>\n       floti agent send --interrupt [--json] <name>\n       floti agent send --cancel <message> [--json] <name>\n       floti agent rename [--json] <name> <new name>\n       floti agent read [--lines <n>] [--json] <name>\n       floti agent run [--name <name>] [--wait] [--json] -- <command...>\n       floti agent wait [--all] [--background] [--json] [<name>...]\n       floti agent stop [--keep] [--json] <name>";

/// How long a connection waits to be made.
const CONNECT_WAIT: Duration = Duration::from_secs(10);

/// How long the host may say nothing before it is taken as gone: a start
/// composes a launch and a stop waits for each process to end, and a wait
/// that holds is answered with an event each minute.
const ANSWER_WAIT: Duration = Duration::from_secs(120);

/// A subcommand, as parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Start(Start),
    Send(SendText),
    Read(ReadScreen),
    Run(Run),
    Stop(Stop),
    Wait(Wait),
    Rename(Rename),
}

/// `floti agent rename`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rename {
    pub child: String,
    pub name: String,
    pub json: bool,
}

/// `floti agent read`: a child's screen and the lines above it, as text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadScreen {
    pub child: String,
    /// How many lines above the screen at most (`--lines`); the host's most
    /// when none.
    pub lines: Option<u32>,
    pub json: bool,
}

/// `floti agent run`: a command the user watches run, as a child of the
/// session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    /// The command: a program and its arguments, or one word that is the
    /// whole command line.
    pub command: Vec<String>,
    /// What the child is called; the program's file name when none.
    pub name: Option<String>,
    /// Whether `--wait` was given: the command then returns once the command
    /// exits, with its exit code and last lines, and exits with that code.
    pub wait: bool,
    pub json: bool,
}

/// `floti agent send`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SendText {
    pub child: String,
    /// Empty where `--interrupt` only stops the turn, and with `cancel`.
    pub text: String,
    /// The queued message to take back (`--cancel`), in place of a text.
    pub cancel: Option<i64>,
    /// Whether `--interrupt` was given: the agent's stop key is pressed
    /// before the text.
    pub interrupt: bool,
    /// Whether `--now` was given: the agent is given the text during its turn.
    pub now: bool,
    /// Whether `--wait` was given: the command then also prints the agent's
    /// next news.
    pub wait: bool,
    pub json: bool,
}

/// `floti agent start`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Start {
    pub task: String,
    pub agent: Option<String>,
    pub backend: Option<String>,
    pub folder: Option<String>,
    pub profile: Option<String>,
    pub name: Option<String>,
    /// The one-word name of the git worktree to make for it.
    pub worktree: Option<String>,
    /// The name of one of the caller's ended agents to reopen; `task` is then
    /// its next turn.
    pub resume: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Whether `--standalone` was given: a session of the user's own.
    pub standalone: bool,
    pub outlive: bool,
    /// Whether `--can-start` was given; without it the agent chooses.
    pub can_start: bool,
    /// Whether `--wait` was given: the command then also prints the child's
    /// next news.
    pub wait: bool,
    pub json: bool,
}

/// `floti agent wait`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wait {
    /// Whether `--all` was given: wait until none of the agents is working,
    /// not for the first news.
    pub all: bool,
    /// The agents to wait on; none for all of the session's.
    pub children: Vec<String>,
    /// Whether `--background` was given: the command runs as a background
    /// command the agent is woken by, so a person typing into the session
    /// does not end it.
    pub background: bool,
    pub json: bool,
}

/// `floti agent stop`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stop {
    pub child: String,
    /// Mark it as one to resume later. It leaves the user's window either way.
    pub keep: bool,
    pub json: bool,
}

/// `floti session title`: the title the session gives itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    pub text: String,
}

/// `floti session send`: a message for another session the host runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerText {
    /// The recipient's session number, as `sessions_list` shows it.
    pub session: u64,
    /// Empty with `cancel`.
    pub text: String,
    /// The message of its own to take back (`--cancel`), in place of a text.
    pub cancel: Option<i64>,
    /// Whether `--wait` was given: the command then holds until the text is
    /// delivered or cannot be.
    pub wait: bool,
    /// Whether `--now` was given: the session is given the text during its
    /// turn.
    pub now: bool,
}

/// What `floti session share` shares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shared {
    Port(u16),
    /// An artifact, by its id.
    Artifact(String),
}

/// A `floti session` subcommand, as parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionCommand {
    Title(Title),
    Send(PeerText),
    /// `floti session notify`: what the user is to know, and whether they
    /// asked to be told.
    Notify {
        text: String,
        asked: bool,
    },
    /// `floti session share` and `floti session unshare`: a link to the
    /// server on a port or to an artifact, `public` for anybody, or its end.
    Share {
        of: Shared,
        on: bool,
        public: bool,
    },
    /// `floti session read`: the arguments of `session_read`.
    Read(Value),
    /// `floti session history`: the past sessions that match.
    History(Look),
    /// `floti session resume`: a past session, by its handle.
    Resume {
        past: String,
    },
    /// `floti session rename`: the arguments of `sessions_rename`.
    Rename(Value),
    /// `floti session stop`: the arguments of `session_stop`.
    Stop(Value),
    /// `floti session level`: the arguments of `session_level`.
    Level(Value),
    /// `floti session projects`: the projects, new ones looked for first
    /// with `rescan`.
    Projects {
        rescan: bool,
    },
    /// `floti session profiles`: the arguments of `profiles`.
    Profiles(Value),
    /// `floti session workspace`: a new one, from `template` or Starter.
    Workspace {
        folder: String,
        template: Option<String>,
    },
}

/// What `floti session history` looks for; each that is given narrows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    pub title: Option<String>,
    pub search: Option<String>,
    pub folder: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub limit: Option<u32>,
}

/// Which family a command reaches: the variable that holds its address and
/// what it means when the host has no route for it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Family {
    pub url_var: &'static str,
    pub off: &'static str,
}

const AGENTS: Family = Family {
    url_var: URL_VAR,
    off: "This session has no agents: they are off for it (Sessions can start agents, or its profile).",
};

const SESSIONS: Family = Family {
    url_var: SESSIONS_URL_VAR,
    off: "This session has no session tools: they are off for it (Read and manage other sessions, or its profile).",
};

/// What a command printed and how it ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// For standard output.
    pub out: Option<String>,
    /// For standard error.
    pub err: Option<String>,
    /// The exit status: 0 done, 1 refused or not reached.
    pub code: u8,
}

impl Outcome {
    pub(crate) fn done(out: String) -> Self {
        Self {
            out: Some(out),
            err: None,
            code: 0,
        }
    }

    pub(crate) fn refused(err: impl Into<String>) -> Self {
        Self {
            out: None,
            err: Some(err.into()),
            code: 1,
        }
    }
}

/// The subcommand in `args` (what follows `floti agent`), or why there is
/// none.
///
/// # Errors
///
/// A sentence naming what is missing or not understood.
pub fn parse(args: &[String]) -> Result<Command, String> {
    let Some((subcommand, rest)) = args.split_first() else {
        return Err("Say what to do: start, send, read, run, rename, wait or stop.".to_owned());
    };
    match subcommand.as_str() {
        "start" => parse_start(rest).map(Command::Start),
        "send" => parse_send(rest).map(Command::Send),
        "read" => parse_read(rest).map(Command::Read),
        "run" => parse_run(rest).map(Command::Run),
        "stop" => parse_stop(rest).map(Command::Stop),
        "wait" => parse_wait(rest).map(Command::Wait),
        "rename" => parse_rename(rest).map(Command::Rename),
        other => Err(format!("`{other}` is not a floti agent command.")),
    }
}

fn parse_start(args: &[String]) -> Result<Start, String> {
    let mut start = Start::default();
    let mut task = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        let mut value = |flag: &str| -> Result<String, String> {
            inline
                .clone()
                .or_else(|| args.next().cloned())
                .ok_or_else(|| format!("{flag} needs a value."))
        };
        match flag {
            "--task" => task = Some(value(flag)?),
            // `--role` is what `--agent` was called before agents were
            // called agents, and a session launched before may still use it.
            "--agent" | "--role" => start.agent = Some(value(flag)?),
            "--backend" => start.backend = Some(value(flag)?),
            "--folder" => start.folder = Some(value(flag)?),
            "--profile" => start.profile = Some(value(flag)?),
            "--name" => start.name = Some(value(flag)?),
            "--worktree" => start.worktree = Some(value(flag)?),
            "--resume" => start.resume = Some(value(flag)?),
            "--model" => start.model = Some(value(flag)?),
            "--effort" => start.effort = Some(value(flag)?),
            "--standalone" if inline.is_none() => start.standalone = true,
            "--outlive" if inline.is_none() => start.outlive = true,
            "--can-start" if inline.is_none() => start.can_start = true,
            "--wait" if inline.is_none() => start.wait = true,
            "--json" if inline.is_none() => start.json = true,
            other => return Err(format!("`{other}` is not a floti agent start option.")),
        }
    }
    start.task = task
        .filter(|task| !task.trim().is_empty())
        .ok_or_else(|| "--task is what the agent is to do, and is required.".to_owned())?;
    Ok(start)
}

/// The agent's name, then its text as one argument. Options come before the
/// text; after `--` everything is the text, so it may begin with dashes.
fn parse_send(args: &[String]) -> Result<SendText, String> {
    let mut send = SendText::default();
    let mut child: Option<String> = None;
    let mut text: Option<String> = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--interrupt" => send.interrupt = true,
            "--now" => send.now = true,
            "--cancel" => send.cancel = Some(message_number(args.next())?),
            "--wait" => send.wait = true,
            "--json" => send.json = true,
            "--" => {
                let rest: Vec<&String> = args.by_ref().collect();
                match (rest.as_slice(), &text) {
                    ([only], None) => text = Some((*only).clone()),
                    _ => return Err(SEND_SHAPE.to_owned()),
                }
            }
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti agent send option."));
            }
            word if child.is_none() => child = Some(word.to_owned()),
            word if text.is_none() => text = Some(word.to_owned()),
            _ => return Err(SEND_SHAPE.to_owned()),
        }
    }
    send.child = child
        .filter(|child| !child.trim().is_empty())
        .ok_or_else(|| "Name the agent to send to, as floti agent start printed it.".to_owned())?;
    let text = text.filter(|text| !text.trim().is_empty());
    if send.now && send.interrupt {
        return Err("Give either --interrupt or --now, not both.".to_owned());
    }
    match text {
        Some(_) if send.cancel.is_some() => {
            return Err("Give either a text or --cancel, not both.".to_owned());
        }
        Some(text) => send.text = text,
        None if send.now => return Err("--now goes with a text.".to_owned()),
        None if send.cancel.is_some() || send.interrupt => {}
        None => return Err("Give the text to send as one argument, in quotes.".to_owned()),
    }
    Ok(send)
}

/// The number `--cancel` takes.
fn message_number(given: Option<&String>) -> Result<i64, String> {
    given
        .and_then(|number| number.trim().parse().ok())
        .ok_or_else(|| {
            "--cancel needs the message's number, as the send that queued it printed.".to_owned()
        })
}

/// The agent's name, then its new one.
fn parse_rename(args: &[String]) -> Result<Rename, String> {
    let json = args.iter().any(|arg| arg == "--json");
    let words: Vec<&String> = args.iter().filter(|arg| *arg != "--json").collect();
    match words.as_slice() {
        [child, name] if !child.starts_with("--") && !name.starts_with("--") => Ok(Rename {
            child: (*child).clone(),
            name: (*name).clone(),
            json,
        }),
        _ => Err("Give the agent's name and then its new name.".to_owned()),
    }
}

/// The child's name, with `--lines <n>` and `--json` in any order.
fn parse_read(args: &[String]) -> Result<ReadScreen, String> {
    let mut read = ReadScreen::default();
    let mut child = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        match flag {
            "--lines" => {
                let value = inline
                    .or_else(|| args.next().cloned())
                    .ok_or_else(|| "--lines needs a number.".to_owned())?;
                read.lines = Some(value.trim().parse().map_err(|_| {
                    format!("--lines is a whole number of lines above the screen, not `{value}`.")
                })?);
            }
            "--json" if inline.is_none() => read.json = true,
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti agent read option."));
            }
            name if child.is_none() => child = Some(name.to_owned()),
            _ => return Err("Name one agent to read.".to_owned()),
        }
    }
    read.child = child
        .filter(|child| !child.trim().is_empty())
        .ok_or_else(|| "Name the agent to read, as floti agent start printed it.".to_owned())?;
    Ok(read)
}

/// Options, then `--`, then the command: everything after `--` is the
/// command, whatever it begins with.
fn parse_run(args: &[String]) -> Result<Run, String> {
    let mut run = Run::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        match flag {
            "--" if inline.is_none() => {
                run.command = args.by_ref().cloned().collect();
            }
            "--name" => {
                run.name = Some(
                    inline
                        .or_else(|| args.next().cloned())
                        .ok_or_else(|| "--name needs a value.".to_owned())?,
                );
            }
            "--wait" if inline.is_none() => run.wait = true,
            "--json" if inline.is_none() => run.json = true,
            other => return Err(format!("`{other}` is not a floti agent run option.")),
        }
    }
    if run.command.iter().all(|word| word.trim().is_empty()) {
        return Err(RUN_SHAPE.to_owned());
    }
    Ok(run)
}

/// What a run is: options, then `--`, then the command.
const RUN_SHAPE: &str =
    "Give the command after --, such as floti agent run --name tests -- pnpm test.";

/// What a send is: a name and one text.
const SEND_SHAPE: &str =
    "Give the agent's name and then the text to send as one argument, in quotes.";

fn parse_wait(args: &[String]) -> Result<Wait, String> {
    let mut wait = Wait::default();
    for arg in args {
        match arg.as_str() {
            "--all" => wait.all = true,
            "--background" => wait.background = true,
            "--json" => wait.json = true,
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti agent wait option."));
            }
            name if !name.trim().is_empty() => wait.children.push(name.trim().to_owned()),
            _ => return Err("An agent's name is not blank.".to_owned()),
        }
    }
    Ok(wait)
}

fn parse_stop(args: &[String]) -> Result<Stop, String> {
    let mut stop = Stop::default();
    let mut child = None;
    for arg in args {
        match arg.as_str() {
            "--json" => stop.json = true,
            "--keep" => stop.keep = true,
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti agent stop option."));
            }
            name if child.is_none() => child = Some(name.to_owned()),
            _ => return Err("Name one agent to stop.".to_owned()),
        }
    }
    stop.child = child
        .filter(|child| !child.trim().is_empty())
        .ok_or_else(|| "Name the agent to stop, as floti agent start printed it.".to_owned())?;
    Ok(stop)
}

/// Runs `command` against the family at `FLOTI_AGENT_URL` with the token in
/// `FLOTI_AGENT_TOKEN`, printing its outcome. Returns the exit status.
pub fn run(command: &Command) -> u8 {
    let outcome = match address_and_token(URL_VAR) {
        Some((url, token)) => execute(command, &url, &token),
        None => Outcome::refused(
            "floti agent runs inside a Floti session that was given agents: FLOTI_AGENT_URL and FLOTI_AGENT_TOKEN are not set here.",
        ),
    };
    print_outcome(&outcome)
}

/// The subcommand in `args` (what follows `floti session`), or why there is
/// none.
///
/// # Errors
///
/// A sentence naming what is missing or not understood.
pub fn parse_session(args: &[String]) -> Result<SessionCommand, String> {
    let Some((subcommand, rest)) = args.split_first() else {
        return Err("Say what to do: title, send, notify, share, unshare, read, history, resume, rename, stop, level, projects, profiles or workspace.".to_owned());
    };
    match subcommand.as_str() {
        "title" => {
            let text = words_of(rest);
            if text.trim().is_empty() {
                return Err("Give the title: what this session is doing.".to_owned());
            }
            Ok(SessionCommand::Title(Title { text }))
        }
        "send" => parse_peer_send(rest).map(SessionCommand::Send),
        "notify" => {
            // Before the text or after it; after `--` every word is the text.
            let (first, rest) = match rest.split_first() {
                Some((first, rest)) if first == "--asked" => (true, rest),
                _ => (false, rest),
            };
            let (last, rest) = match rest.split_last() {
                Some((last, rest))
                    if last == "--asked" && !rest.iter().any(|word| word == "--") =>
                {
                    (true, rest)
                }
                _ => (false, rest),
            };
            let asked = first || last;
            let text = words_of(rest);
            if text.trim().is_empty() {
                return Err("Give the notification: what the user is to know.".to_owned());
            }
            Ok(SessionCommand::Notify { text, asked })
        }
        "share" | "unshare" => {
            let on = subcommand == "share";
            // Before what is shared or after it.
            let (public, of) = match rest {
                [flag, of @ ..] | [of @ .., flag] if on && flag == "--public" => (true, of),
                of => (false, of),
            };
            let of =
                match of {
                    [flag, id] if flag == "--artifact" && !id.trim().is_empty() => {
                        Shared::Artifact(id.clone())
                    }
                    [port] => Shared::Port(port.parse().map_err(|_| {
                        format!("`{port}` is not a port: give a number, 1 to 65535.")
                    })?),
                    _ => {
                        return Err(
                        "Give one port, the one your server listens on, or --artifact and its id."
                            .to_owned(),
                    );
                    }
                };
            Ok(SessionCommand::Share { of, on, public })
        }
        "read" => parse_session_read(rest).map(SessionCommand::Read),
        "history" => parse_history(rest).map(SessionCommand::History),
        "resume" => {
            let past = words_of(rest);
            if past.trim().is_empty() || past.starts_with("--") {
                return Err(PAST_SHAPE.to_owned());
            }
            Ok(SessionCommand::Resume { past })
        }
        "rename" => {
            // `past` before a handle says it is a past session's, as History's
            // listing writes it; a number or a handle alone is looked for among
            // the running ones first.
            let (past, rest) = match rest.split_first() {
                Some((first, rest)) if first == "past" => (true, rest),
                _ => (false, rest),
            };
            let (which, name) = rest.split_first().ok_or(PAST_SHAPE)?;
            let key = if past { "past" } else { "session" };
            let name = words_of(name);
            if name.trim().is_empty() {
                return Err("Give the new name after the session.".to_owned());
            }
            Ok(SessionCommand::Rename(json!({ key: which, "name": name })))
        }
        "stop" => parse_session_stop(rest).map(SessionCommand::Stop),
        "level" => parse_level(rest).map(SessionCommand::Level),
        "projects" => match rest {
            [] => Ok(SessionCommand::Projects { rescan: false }),
            [flag] if flag == "--rescan" => Ok(SessionCommand::Projects { rescan: true }),
            _ => Err("floti session projects takes --rescan or nothing.".to_owned()),
        },
        "profiles" => parse_profiles(rest).map(SessionCommand::Profiles),
        "workspace" => match rest {
            [folder] if !folder.starts_with("--") => Ok(SessionCommand::Workspace {
                folder: folder.clone(),
                template: None,
            }),
            [folder, flag, template] if flag == "--template" => Ok(SessionCommand::Workspace {
                folder: folder.clone(),
                template: Some(template.clone()),
            }),
            _ => Err("Give the new workspace's folder, and --template <name> after it.".to_owned()),
        },
        other => Err(format!("`{other}` is not a floti session command.")),
    }
}

/// The arguments of `profiles`: none, `save <name>` with a `--<choice> <value>`
/// for each, `--overlay`, `--access`, `--mcp`, `--pi-extension`, `--pi-tool` and
/// `--pi-model` once for each of theirs, or
/// `delete <name>`.
fn parse_profiles(args: &[String]) -> Result<Value, String> {
    match args {
        [] => Ok(json!({})),
        [first, name] if first == "delete" => Ok(json!({ "delete": name })),
        [first, name, rest @ ..] if first == "save" => {
            let mut save = serde_json::Map::from_iter([("name".to_owned(), json!(name))]);
            for pair in rest.chunks(2) {
                let [flag, value] = pair else {
                    return Err(format!("`{}` needs a value.", pair[0]));
                };
                match flag.strip_prefix("--") {
                    Some(
                        choice @ ("folder" | "mode" | "backend" | "model" | "effort" | "prompt"
                        | "agent"),
                    ) => {
                        save.insert(choice.to_owned(), json!(value));
                    }
                    Some(choice @ ("agents" | "remote-control")) => {
                        let on: bool = value
                            .parse()
                            .map_err(|_| format!("--{choice} is true or false."))?;
                        save.insert(choice.replace('-', "_"), json!(on));
                    }
                    Some(list @ ("overlay" | "access" | "mcp")) => {
                        let key = if list == "overlay" { "overlays" } else { list };
                        if let Some(listed) =
                            save.entry(key).or_insert_with(|| json!([])).as_array_mut()
                        {
                            listed.push(json!(value));
                        }
                    }
                    Some(list @ ("pi-extension" | "pi-tool" | "pi-model")) => {
                        let key = format!("{}s", list.trim_start_matches("pi-"));
                        let pi = save.entry("pi").or_insert_with(|| json!({}));
                        match &mut pi[key] {
                            Value::Array(listed) => listed.push(json!(value)),
                            none => *none = json!([value]),
                        }
                    }
                    _ => return Err(format!("`{flag}` is not a choice of a profile.")),
                }
            }
            Ok(json!({ "save": save }))
        }
        _ => Err("floti session profiles takes nothing, save <name> or delete <name>.".to_owned()),
    }
}

/// The session, with `--turn` or `--background` for what of it is stopped.
fn parse_session_stop(args: &[String]) -> Result<Value, String> {
    let mut asked = serde_json::Map::new();
    for arg in args {
        let (key, value) = match arg.as_str() {
            "--turn" => ("what", "turn"),
            "--background" => ("what", "background"),
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti session stop option."));
            }
            which => ("session", which),
        };
        if asked.insert(key.to_owned(), json!(value)).is_some() {
            return Err("Give one session, and at most one of --turn and --background.".to_owned());
        }
    }
    if !asked.contains_key("session") {
        return Err("Give the session to stop, as sessions_list shows it.".to_owned());
    }
    Ok(Value::Object(asked))
}

/// The session, this one when left out, and the level to give it, if any.
fn parse_level(args: &[String]) -> Result<Value, String> {
    let is_level = |word: &str| ["every", "needsMe", "off", "default"].contains(&word);
    match args {
        [] => Ok(json!({})),
        [level] if is_level(level) => Ok(json!({ "level": level })),
        [session] if !session.starts_with("--") => Ok(json!({ "session": session })),
        [session, level] if is_level(level) && !session.starts_with("--") => {
            Ok(json!({ "session": session, "level": level }))
        }
        _ => Err(
            "Give a session, this one when left out, and every, needsMe, off or default to set it."
                .to_owned(),
        ),
    }
}

/// The words in `words` as one text: what follows `--` is the text even
/// where it starts with a dash.
fn words_of(words: &[String]) -> String {
    let words = match words.split_first() {
        Some((first, words)) if first == "--" => words,
        _ => words,
    };
    words.join(" ")
}

/// What names a past session.
const PAST_SHAPE: &str =
    "Give the past session's handle, as floti session history prints it after \"past\".";

/// The arguments of `session_read`: the options, and a session number or
/// handle, or `past` and a past session's handle.
fn parse_session_read(args: &[String]) -> Result<Value, String> {
    let mut asked = serde_json::Map::new();
    let mut named = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        match flag {
            "--output" if inline.is_none() => {
                asked.insert("output".to_owned(), json!(true));
            }
            "--before" | "--search" => {
                let value = inline
                    .or_else(|| args.next().cloned())
                    .ok_or_else(|| format!("{flag} needs a value."))?;
                asked.insert(flag.trim_start_matches('-').to_owned(), json!(value));
            }
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti session read option."));
            }
            word => named.push(word),
        }
    }
    let (key, which) = match named[..] {
        ["past", which] => ("past", which),
        [which] | ["session", which] => ("session", which),
        _ => {
            return Err(
                "Give one session: its number from sessions_list, or past and a handle from floti session history."
                    .to_owned(),
            );
        }
    };
    asked.insert(key.to_owned(), json!(which));
    Ok(Value::Object(asked))
}

/// The options, and every other word as a part of the title.
fn parse_history(args: &[String]) -> Result<Look, String> {
    let mut look = Look::default();
    let mut title = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        let mut value = || {
            inline
                .clone()
                .or_else(|| args.next().cloned())
                .ok_or_else(|| format!("{flag} needs a value."))
        };
        match flag {
            "--search" => look.search = Some(value()?),
            "--folder" => look.folder = Some(value()?),
            "--since" => look.since = Some(value()?),
            "--until" => look.until = Some(value()?),
            "--limit" => {
                let given = value()?;
                look.limit = Some(
                    given
                        .trim()
                        .parse()
                        .map_err(|_| format!("--limit is a whole number, not `{given}`."))?,
                );
            }
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti session history option."));
            }
            _ => title.push(arg.as_str()),
        }
    }
    look.title = Some(title.join(" ")).filter(|title| !title.trim().is_empty());
    Ok(look)
}

/// `--wait`, the session number, then the text: every word after the number
/// is the text, and after `--` even a word that starts with a dash.
fn parse_peer_send(args: &[String]) -> Result<PeerText, String> {
    let mut wait = false;
    let mut now = false;
    let mut cancel = None;
    let mut rest = args;
    let session = loop {
        let Some((first, after)) = rest.split_first() else {
            return Err(
                "Give the session number to send to, as sessions_list shows it.".to_owned(),
            );
        };
        rest = after;
        match first.as_str() {
            "--wait" => wait = true,
            "--now" => now = true,
            "--cancel" => {
                cancel = Some(message_number(rest.first())?);
                rest = rest.get(1..).unwrap_or_default();
            }
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti session send option."));
            }
            number => {
                break number.parse::<u64>().map_err(|_| {
                    format!(
                        "`{number}` is not a session number: give the number sessions_list shows after \"session number\"."
                    )
                })?;
            }
        }
    };
    let text = words_of(rest);
    if cancel.is_some() && (wait || now || !text.is_empty()) {
        return Err("Give either a text or --cancel, not both.".to_owned());
    }
    if cancel.is_none() && text.trim().is_empty() {
        return Err("Give the text to send: it is that session's next turn.".to_owned());
    }
    Ok(PeerText {
        session,
        text,
        cancel,
        wait,
        now,
    })
}

/// Runs `command` in the session at `FLOTI_AGENT_SESSIONS_URL` with the
/// token in `FLOTI_AGENT_TOKEN`, printing the outcome. Returns the exit
/// status.
pub fn run_session(command: &SessionCommand) -> u8 {
    let outcome = match address_and_token(SESSIONS_URL_VAR) {
        Some((url, token)) => match command {
            SessionCommand::Title(title) => execute_title(title, &url, &token),
            SessionCommand::Send(send) => execute_peer_send(send, &url, &token),
            SessionCommand::Notify { text, asked } => execute_notify(text, *asked, &url, &token),
            SessionCommand::Share { of, on, public } => {
                execute_share(of, *on, *public, &url, &token)
            }
            SessionCommand::Read(asked) => {
                execute_session("session_read", asked.clone(), &url, &token)
            }
            SessionCommand::History(look) => {
                execute_session("sessions_history", history_arguments(look), &url, &token)
            }
            SessionCommand::Resume { past } => {
                execute_session("sessions_resume", json!({ "past": past }), &url, &token)
            }
            SessionCommand::Rename(asked) => {
                execute_session("sessions_rename", asked.clone(), &url, &token)
            }
            SessionCommand::Stop(asked) => {
                execute_session("session_stop", asked.clone(), &url, &token)
            }
            SessionCommand::Level(asked) => {
                execute_session("session_level", asked.clone(), &url, &token)
            }
            SessionCommand::Projects { rescan } => {
                execute_session("projects_list", json!({ "rescan": rescan }), &url, &token)
            }
            SessionCommand::Profiles(asked) => {
                execute_session("profiles", asked.clone(), &url, &token)
            }
            SessionCommand::Workspace { folder, template } => {
                let arguments = json!({ "folder": folder, "template": template });
                execute_session("workspace_create", arguments, &url, &token)
            }
        },
        None => Outcome::refused(
            "floti session runs inside a Floti session that was given its session tools: FLOTI_AGENT_SESSIONS_URL and FLOTI_AGENT_TOKEN are not set here.",
        ),
    };
    print_outcome(&outcome)
}

/// Calls `sessions_send` at `url`, as the session `token` names.
pub fn execute_peer_send(send: &PeerText, url: &str, token: &str) -> Outcome {
    let mut arguments = match send.cancel {
        Some(message) => json!({ "session": send.session, "cancel": message }),
        None => json!({ "session": send.session, "text": send.text, "wait": send.wait }),
    };
    if send.now {
        arguments["now"] = json!(true);
    }
    execute_session("sessions_send", arguments, url, token)
}

/// What `sessions_history` is given for `look`.
fn history_arguments(look: &Look) -> Value {
    let mut arguments = serde_json::Map::new();
    for (key, value) in [
        ("title", &look.title),
        ("search", &look.search),
        ("folder", &look.folder),
        ("since", &look.since),
        ("until", &look.until),
    ] {
        if let Some(value) = value {
            arguments.insert(key.to_owned(), json!(value));
        }
    }
    if let Some(limit) = look.limit {
        arguments.insert("limit".to_owned(), json!(limit));
    }
    Value::Object(arguments)
}

/// Calls `notify_user` at `url`, as the session `token` names.
pub fn execute_notify(text: &str, asked: bool, url: &str, token: &str) -> Outcome {
    let arguments = json!({ "text": text, "asked": asked });
    execute_session("notify_user", arguments, url, token)
}

/// Calls `share_link`, or `share_stop` with `on` false, at `url`, as the
/// session `token` names.
pub fn execute_share(of: &Shared, on: bool, public: bool, url: &str, token: &str) -> Outcome {
    let tool = if on { "share_link" } else { "share_stop" };
    let mut arguments = match of {
        Shared::Port(port) => json!({ "port": port }),
        Shared::Artifact(id) => json!({ "artifact": id }),
    };
    if public {
        arguments["public"] = true.into();
    }
    execute_session(tool, arguments, url, token)
}

/// Calls `session_title` at `url`, as the session `token` names.
pub fn execute_title(title: &Title, url: &str, token: &str) -> Outcome {
    execute_session("session_title", json!({ "title": title.text }), url, token)
}

fn execute_session(tool: &str, arguments: Value, url: &str, token: &str) -> Outcome {
    match call(SESSIONS, url, token, tool, arguments) {
        Ok(answer) => match answer.blocks.first().cloned().unwrap_or_default() {
            first if answer.failed => Outcome::refused(first),
            first => Outcome::done(first),
        },
        Err(problem) => Outcome::refused(problem),
    }
}

/// The address in `url_var` and the token, when both are set.
pub(crate) fn address_and_token(url_var: &str) -> Option<(String, String)> {
    let url = std::env::var(url_var).ok().filter(|url| !url.is_empty())?;
    let token = std::env::var(TOKEN_VAR)
        .ok()
        .filter(|token| !token.is_empty())?;
    Some((url, token))
}

/// Prints `outcome` and answers its exit status.
pub(crate) fn print_outcome(outcome: &Outcome) -> u8 {
    if let Some(out) = &outcome.out {
        println!("{out}");
    }
    if let Some(err) = &outcome.err {
        eprintln!("{err}");
    }
    outcome.code
}

/// Calls the tool `command` stands for at `url`, as the session `token`
/// names.
pub fn execute(command: &Command, url: &str, token: &str) -> Outcome {
    let (tool, arguments, json) = match command {
        Command::Start(start) => ("agents_start", start_arguments(start), start.json),
        Command::Send(send) => ("agents_send", send_arguments(send), send.json),
        Command::Read(read) => ("agents_read", read_arguments(read), read.json),
        Command::Run(run) => ("agents_run", run_arguments(run), run.json),
        Command::Stop(stop) => ("agents_stop", stop_arguments(stop), stop.json),
        Command::Wait(wait) => ("agents_wait", wait_arguments(wait), wait.json),
        Command::Rename(rename) => (
            "agents_rename",
            json!({ "child": rename.child, "name": rename.name }),
            rename.json,
        ),
    };
    match call(AGENTS, url, token, tool, arguments) {
        Ok(answer) => present(command, &answer, json),
        Err(problem) => Outcome::refused(problem),
    }
}

fn stop_arguments(stop: &Stop) -> Value {
    if stop.keep {
        json!({ "child": stop.child, "keep": true })
    } else {
        json!({ "child": stop.child })
    }
}

fn start_arguments(start: &Start) -> Value {
    let mut arguments = json!({ "task": start.task });
    let map = arguments.as_object_mut().expect("an object");
    for (key, value) in [
        ("agent", &start.agent),
        ("backend", &start.backend),
        ("folder", &start.folder),
        ("profile", &start.profile),
        ("name", &start.name),
        ("worktree", &start.worktree),
        ("resume", &start.resume),
        ("model", &start.model),
        ("effort", &start.effort),
    ] {
        if let Some(value) = value {
            map.insert(key.to_owned(), json!(value));
        }
    }
    if start.standalone {
        map.insert("standalone".to_owned(), json!(true));
    }
    if start.outlive {
        map.insert("outlive".to_owned(), json!(true));
    }
    if start.can_start {
        map.insert("can_start".to_owned(), json!(true));
    }
    if start.wait {
        map.insert("wait".to_owned(), json!(true));
    }
    arguments
}

fn send_arguments(send: &SendText) -> Value {
    let mut arguments = json!({ "child": send.child });
    if !send.text.is_empty() {
        arguments["text"] = json!(send.text);
    }
    if let Some(message) = send.cancel {
        arguments["cancel"] = json!(message);
    }
    if send.interrupt {
        arguments["interrupt"] = json!(true);
    }
    if send.now {
        arguments["now"] = json!(true);
    }
    if send.wait {
        arguments["wait"] = json!(true);
    }
    arguments
}

fn read_arguments(read: &ReadScreen) -> Value {
    let mut arguments = json!({ "child": read.child });
    if let Some(lines) = read.lines {
        arguments["lines"] = json!(lines);
    }
    arguments
}

fn run_arguments(run: &Run) -> Value {
    let mut arguments = json!({ "command": run.command });
    if let Some(name) = &run.name {
        arguments["name"] = json!(name);
    }
    if run.wait {
        arguments["wait"] = json!(true);
    }
    arguments
}

/// The exit status `run --wait` ends with: the command's own when it exited,
/// and 1 when it was stopped or has not ended.
fn exit_of_run(structured: Option<&str>) -> u8 {
    let code = structured
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .and_then(|value| {
            value["news"].as_array().and_then(|news| {
                news.iter()
                    .find(|item| item["event"] == "ended")
                    .and_then(|item| item["exitCode"].as_i64())
            })
        });
    match code {
        Some(0) => 0,
        Some(code) => u8::try_from(code)
            .ok()
            .filter(|code| *code != 0)
            .unwrap_or(1),
        None => 1,
    }
}

fn wait_arguments(wait: &Wait) -> Value {
    let mut arguments = json!({ "for": if wait.all { "all" } else { "any" } });
    if !wait.children.is_empty() {
        arguments["children"] = json!(wait.children);
    }
    if wait.background {
        arguments["background"] = json!(true);
    }
    arguments
}

/// A tool's answer: whether it failed, and its content blocks' text.
#[derive(Debug)]
pub(crate) struct Answer {
    pub failed: bool,
    pub blocks: Vec<String>,
}

/// What to print for `answer`.
fn present(command: &Command, answer: &Answer, json: bool) -> Outcome {
    let first = answer.blocks.first().cloned().unwrap_or_default();
    if answer.failed {
        return Outcome::refused(first);
    }
    let structured = answer.blocks.get(1);
    // A command that was waited on ends this one as it ended.
    let code = match command {
        Command::Run(run) if run.wait => exit_of_run(structured.map(String::as_str)),
        _ => 0,
    };
    if json {
        return Outcome {
            out: Some(structured.cloned().unwrap_or(first)),
            err: None,
            code,
        };
    }
    match command {
        // The command's name, then, with --wait, what the command left: the
        // news the host gave.
        Command::Run(run) => {
            let name = structured
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .and_then(|value| value["name"].as_str().map(str::to_owned));
            let out = match (run.wait, name) {
                (true, Some(name)) => match first.split_once("\n\n") {
                    Some((_, news)) => format!("{name}\n{news}"),
                    None => name,
                },
                (_, name) => name.unwrap_or(first),
            };
            Outcome {
                out: Some(out),
                err: None,
                code,
            }
        }
        // The child's name alone, so a script can keep it; with --wait, the
        // name and then the news the host gave.
        Command::Start(start) if !start.standalone => {
            let name = structured
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .and_then(|value| value["name"].as_str().map(str::to_owned));
            match (start.wait, name) {
                (true, Some(name)) => match first.split_once("\n\n") {
                    Some((_, news)) => Outcome::done(format!("{name}\n{news}")),
                    None => Outcome::done(name),
                },
                (_, name) => Outcome::done(name.unwrap_or(first)),
            }
        }
        // The screen as text, for a script or a model to read as it is.
        // One of the user's own is named by its session number, in the text.
        Command::Start(_)
        | Command::Send(_)
        | Command::Read(_)
        | Command::Stop(_)
        | Command::Wait(_)
        | Command::Rename(_) => Outcome::done(first),
    }
}

// ---------------------------------------------------------------------------
// MCP over HTTP
// ---------------------------------------------------------------------------

/// Where the family is: a loopback address and the path on it.
#[derive(Debug, PartialEq, Eq)]
struct Endpoint {
    address: SocketAddr,
    path: String,
}

/// `http://<loopback address>:<port><path>`. The token is sent only to a
/// loopback address, so a URL anywhere else is refused before a byte is sent.
fn endpoint_of(url_var: &str, url: &str) -> Result<Endpoint, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("{url_var} is not an http address."))?;
    let (authority, path) = match rest.find('/') {
        Some(at) => rest.split_at(at),
        None => (rest, "/"),
    };
    let address = authority
        .to_socket_addrs()
        .map_err(|_| format!("{url_var} does not name an address."))?
        .find(|address| address.ip().is_loopback())
        .ok_or_else(|| {
            format!(
                "{url_var} is not a loopback address, so this session's token is not sent there."
            )
        })?;
    Ok(Endpoint {
        address,
        path: path.to_owned(),
    })
}

/// Initialises a connection to the family, then calls `tool` with
/// `arguments`.
pub(crate) fn call(
    family: Family,
    url: &str,
    token: &str,
    tool: &str,
    arguments: Value,
) -> Result<Answer, String> {
    let endpoint = endpoint_of(family.url_var, url)?;
    rpc(
        family,
        &endpoint,
        token,
        1,
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "floti-agent", "version": crate::version::FLOTI_VERSION },
        }),
    )?;
    let result = rpc(
        family,
        &endpoint,
        token,
        2,
        "tools/call",
        json!({ "name": tool, "arguments": arguments }),
    )?;
    let blocks = result["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block["text"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    Ok(Answer {
        failed: result["isError"].as_bool().unwrap_or(false),
        blocks,
    })
}

/// One JSON-RPC request and the `result` of its answer.
fn rpc(
    family: Family,
    endpoint: &Endpoint,
    token: &str,
    id: u64,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let body =
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
    let reply = post(endpoint, token, &body)?;
    match reply.status {
        200 => {}
        401 => {
            return Err(
                "Floti does not accept this session's token: the session has ended, or the host was restarted without it."
                    .to_owned(),
            );
        }
        404 => return Err(family.off.to_owned()),
        other => return Err(format!("The Floti host answered {other}.")),
    }
    let answer = json_of(&reply.body, id)?;
    if let Some(error) = answer.get("error") {
        let message = error["message"].as_str().unwrap_or("it gave no reason");
        return Err(format!("The Floti host refused {method}: {message}"));
    }
    Ok(answer["result"].clone())
}

/// The answer to request `id` that a body holds: the body itself, or the
/// event of an event stream that answers it (the progress events before it
/// answer nothing). A stream that ends without one was cut off.
fn json_of(body: &[u8], id: u64) -> Result<Value, String> {
    let text = String::from_utf8_lossy(body);
    if let Ok(value) = serde_json::from_str::<Value>(text.trim()) {
        return Ok(value);
    }
    text.lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .filter_map(|data| serde_json::from_str::<Value>(data.trim()).ok())
        .find(|event| {
            event["id"] == json!(id)
                && (event.get("result").is_some() || event.get("error").is_some())
        })
        .ok_or_else(|| CUT_OFF.to_owned())
}

/// What is said when the host's answer ended before it was whole.
const CUT_OFF: &str =
    "The Floti host's answer was cut off. Nothing was lost: run the command again.";

#[derive(Debug)]
struct Reply {
    status: u16,
    body: Vec<u8>,
}

/// One POST of `body` to the endpoint, carrying the bearer token.
fn post(endpoint: &Endpoint, token: &str, body: &str) -> Result<Reply, String> {
    let mut stream = TcpStream::connect_timeout(&endpoint.address, CONNECT_WAIT)
        .map_err(|err| format!("Cannot reach the Floti host at {}: {err}", endpoint.address))?;
    let unreachable =
        |err: std::io::Error| format!("Lost the Floti host at {}: {err}", endpoint.address);
    stream
        .set_read_timeout(Some(ANSWER_WAIT))
        .map_err(unreachable)?;
    stream
        .set_write_timeout(Some(CONNECT_WAIT))
        .map_err(unreachable)?;
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\
         Accept: application/json, text/event-stream\r\nContent-Type: application/json\r\n\
         {SHELL_HEADER}: 1\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n",
        path = endpoint.path,
        address = endpoint.address,
        length = body.len(),
    );
    stream.write_all(head.as_bytes()).map_err(unreachable)?;
    stream.write_all(body.as_bytes()).map_err(unreachable)?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).map_err(unreachable)?;
    parse_reply(&answer)
}

/// The status and body of an HTTP/1.1 response read to its end.
fn parse_reply(answer: &[u8]) -> Result<Reply, String> {
    let malformed = || CUT_OFF.to_owned();
    let end = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(malformed)?;
    let head = String::from_utf8_lossy(&answer[..end]).into_owned();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(malformed)?;
    let chunked = head.lines().any(|line| {
        line.to_ascii_lowercase()
            .starts_with("transfer-encoding: chunked")
    });
    let rest = &answer[end + 4..];
    let body = if chunked {
        unchunk(rest).ok_or_else(malformed)?
    } else {
        rest.to_vec()
    };
    Ok(Reply { status, body })
}

/// The body a chunked transfer carries.
fn unchunk(mut rest: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let at = rest.windows(2).position(|window| window == b"\r\n")?;
        let size_line = std::str::from_utf8(&rest[..at]).ok()?;
        // A chunk extension, if any, follows a semicolon.
        let size = usize::from_str_radix(size_line.split(';').next()?.trim(), 16).ok()?;
        if size == 0 {
            return Some(body);
        }
        let data = rest.get(at + 2..at + 2 + size)?;
        body.extend_from_slice(data);
        rest = rest.get(at + 2 + size + 2..)?;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_standalone_start_a_stopped_turn_a_cancel_and_a_rename_call_their_tools_as_asked() {
        let start = parse(&args(&[
            "start",
            "--standalone",
            "--task",
            "t",
            "--model",
            "opus",
            "--effort=high",
        ]));
        let Ok(Command::Start(start)) = start else {
            panic!("{start:?}")
        };
        assert_eq!(
            start_arguments(&start),
            json!({ "task": "t", "model": "opus", "effort": "high", "standalone": true })
        );
        let sent = |words: &[&str]| match parse(&args(words)) {
            Ok(Command::Send(send)) => Ok(send_arguments(&send)),
            Err(why) => Err(why),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            sent(&["send", "--interrupt", "worker"]),
            Ok(json!({ "child": "worker", "interrupt": true }))
        );
        assert_eq!(
            sent(&["send", "--now", "worker", "text"]),
            Ok(json!({ "child": "worker", "text": "text", "now": true }))
        );
        assert_eq!(
            sent(&["send", "--cancel", "31", "worker"]),
            Ok(json!({ "child": "worker", "cancel": 31 }))
        );
        for bad in [
            &["send", "worker"][..],
            &["send", "--now", "worker"],
            &["send", "--now", "--interrupt", "worker", "text"],
            &["send", "--cancel", "x", "worker"],
            &["send", "--cancel", "31", "worker", "text"],
        ] {
            assert!(sent(bad).is_err(), "{bad:?}");
        }
        assert_eq!(
            parse(&args(&["rename", "worker", "tests"])),
            Ok(Command::Rename(Rename {
                child: "worker".to_owned(),
                name: "tests".to_owned(),
                json: false,
            }))
        );
        assert!(parse(&args(&["rename", "worker"])).is_err());
    }

    #[test]
    fn the_past_sessions_and_the_projects_are_asked_for_from_the_shell() {
        let asked = parse_session(&args(&[
            "history",
            "billing",
            "export",
            "--folder",
            "floti",
            "--since=2026-12-24",
            "--search",
            "refund rule",
            "--limit",
            "5",
        ]));
        let Ok(SessionCommand::History(look)) = asked else {
            panic!("{asked:?}")
        };
        assert_eq!(
            history_arguments(&look),
            json!({
                "title": "billing export", "folder": "floti", "since": "2026-12-24",
                "search": "refund rule", "limit": 5
            })
        );
        assert_eq!(
            parse_session(&args(&["resume", "past", "0123456789"])),
            Ok(SessionCommand::Resume {
                past: "past 0123456789".to_owned()
            })
        );
        assert_eq!(
            parse_session(&args(&[
                "rename",
                "past",
                "0123456789",
                "Billing",
                "export"
            ])),
            Ok(SessionCommand::Rename(json!({
                "past": "0123456789", "name": "Billing export"
            })))
        );
        for (words, asked) in [
            (
                &["rename", "12", "Billing"][..],
                SessionCommand::Rename(json!({ "session": "12", "name": "Billing" })),
            ),
            (
                &["rename", "0123456789", "Billing"],
                SessionCommand::Rename(json!({ "session": "0123456789", "name": "Billing" })),
            ),
            (
                &["stop", "12"],
                SessionCommand::Stop(json!({ "session": "12" })),
            ),
            (
                &["stop", "--turn", "12"],
                SessionCommand::Stop(json!({ "session": "12", "what": "turn" })),
            ),
            (&["level"], SessionCommand::Level(json!({}))),
            (
                &["level", "off"],
                SessionCommand::Level(json!({ "level": "off" })),
            ),
            (
                &["level", "12", "default"],
                SessionCommand::Level(json!({ "session": "12", "level": "default" })),
            ),
        ] {
            assert_eq!(parse_session(&args(words)), Ok(asked), "{words:?}");
        }
        assert_eq!(
            parse_session(&args(&["projects", "--rescan"])),
            Ok(SessionCommand::Projects { rescan: true })
        );
        assert_eq!(
            parse_session(&args(&[
                "profiles",
                "save",
                "Release",
                "--mode",
                "plan",
                "--overlay",
                "a",
                "--overlay",
                "b",
                "--agents",
                "false",
                "--mcp",
                "docs",
                "--remote-control",
                "true",
                "--pi-tool",
                "+grep",
                "--pi-tool",
                "-bash",
                "--pi-extension",
                "npm:pi-notes",
                "--pi-model",
                "openai/*"
            ])),
            Ok(SessionCommand::Profiles(json!({ "save": {
                "name": "Release", "mode": "plan", "overlays": ["a", "b"], "agents": false,
                "mcp": ["docs"], "remote_control": true,
                "pi": {
                    "tools": ["+grep", "-bash"], "extensions": ["npm:pi-notes"],
                    "models": ["openai/*"]
                }
            } })))
        );
        assert_eq!(
            parse_session(&args(&["workspace", "new", "--template", "Docs"])),
            Ok(SessionCommand::Workspace {
                folder: "new".to_owned(),
                template: Some("Docs".to_owned())
            })
        );
        assert_eq!(
            parse_session(&args(&["send", "--cancel", "31", "12"])),
            Ok(SessionCommand::Send(PeerText {
                session: 12,
                text: String::new(),
                cancel: Some(31),
                wait: false,
                now: false,
            }))
        );
        for bad in [
            &["resume"][..],
            &["rename", "0123456789"],
            &["history", "--limit", "few"],
            &["projects", "all"],
            &["profiles", "save", "Release", "--mode"],
            &["profiles", "save", "Release", "--color", "x"],
            &["stop"],
            &["stop", "--turn", "--background", "12"],
            &["level", "12", "loud"],
            &["workspace"],
            &["send", "--cancel", "31", "12", "text"],
        ] {
            assert!(parse_session(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_conversation_is_read_from_the_shell_by_number_handle_or_past_handle() {
        for (given, asked) in [
            (&["12"][..], json!({ "session": "12" })),
            (
                &["session", "01a2b3c4d5", "--before", "u1:0@400"],
                json!({ "session": "01a2b3c4d5", "before": "u1:0@400" }),
            ),
            (
                &["--output", "past", "01a2b3c4d5", "--search=the refund"],
                json!({ "past": "01a2b3c4d5", "output": true, "search": "the refund" }),
            ),
        ] {
            let command: Vec<&str> = std::iter::once("read")
                .chain(given.iter().copied())
                .collect();
            assert_eq!(
                parse_session(&args(&command)),
                Ok(SessionCommand::Read(asked))
            );
        }
        for bad in [
            &["read"][..],
            &["read", "1", "2"],
            &["read", "1", "--before"],
            &["read", "1", "--output=yes"],
            &["read", "1", "--all"],
        ] {
            assert!(parse_session(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn start_takes_its_task_and_every_choice_by_flag_or_equals() {
        let parsed = parse(&args(&[
            "start",
            "--task",
            "review the diff",
            "--agent=reviewer",
            "--backend",
            "other-agent",
            "--folder",
            "src",
            "--profile",
            "Acme",
            "--name",
            "rev",
            "--worktree=ledger-store",
            "--resume",
            "rev",
            "--outlive",
            "--can-start",
            "--json",
        ]))
        .expect("a start");
        assert_eq!(
            parsed,
            Command::Start(Start {
                task: "review the diff".to_owned(),
                agent: Some("reviewer".to_owned()),
                backend: Some("other-agent".to_owned()),
                folder: Some("src".to_owned()),
                profile: Some("Acme".to_owned()),
                name: Some("rev".to_owned()),
                worktree: Some("ledger-store".to_owned()),
                resume: Some("rev".to_owned()),
                model: None,
                effort: None,
                standalone: false,
                outlive: true,
                can_start: true,
                wait: false,
                json: true,
            })
        );
    }

    #[test]
    fn start_reads_role_as_agent_and_its_usage_names_only_agent() {
        // What a session launched before agents were called agents runs.
        for flag in [&["--role", "reviewer"][..], &["--role=reviewer"][..]] {
            let mut words = vec!["start", "--task", "x"];
            words.extend_from_slice(flag);
            let Ok(Command::Start(start)) = parse(&args(&words)) else {
                panic!("a start: {flag:?}");
            };
            assert_eq!(start.agent.as_deref(), Some("reviewer"), "{flag:?}");
        }
        assert!(USAGE.contains("--agent <name>"));
        assert!(!USAGE.contains("role"), "{USAGE}");
    }

    #[test]
    fn start_takes_wait_and_wait_takes_all_json_and_names() {
        let Ok(Command::Start(start)) = parse(&args(&["start", "--task", "x", "--wait"])) else {
            panic!("a start");
        };
        assert!(start.wait);
        assert!(parse(&args(&["start", "--task", "x", "--wait=yes"])).is_err());

        assert_eq!(parse(&args(&["wait"])), Ok(Command::Wait(Wait::default())));
        assert_eq!(
            parse(&args(&[
                "wait",
                "--all",
                "--json",
                "reviewer",
                "reviewer-2"
            ])),
            Ok(Command::Wait(Wait {
                all: true,
                children: vec!["reviewer".to_owned(), "reviewer-2".to_owned()],
                background: false,
                json: true,
            }))
        );
        assert_eq!(
            parse(&args(&["wait", "--background", "reviewer"])),
            Ok(Command::Wait(Wait {
                children: vec!["reviewer".to_owned()],
                background: true,
                ..Wait::default()
            }))
        );
        assert!(parse(&args(&["wait", "--background=yes"])).is_err());
        assert!(parse(&args(&["wait", "--any"])).is_err());
        assert!(parse(&args(&["wait", " "])).is_err());
    }

    #[test]
    fn a_wait_asks_for_any_or_all_and_names_only_the_children_given() {
        assert_eq!(wait_arguments(&Wait::default()), json!({ "for": "any" }));
        assert_eq!(
            wait_arguments(&Wait {
                all: true,
                children: vec!["a".to_owned(), "b".to_owned()],
                background: false,
                json: false,
            }),
            json!({ "for": "all", "children": ["a", "b"] })
        );
        // A wait run as a background command says so, so that a person
        // typing into the session does not end it.
        assert_eq!(
            wait_arguments(&Wait {
                background: true,
                ..Wait::default()
            }),
            json!({ "for": "any", "background": true })
        );
        let start = Start {
            task: "t".to_owned(),
            wait: true,
            ..Start::default()
        };
        assert_eq!(start_arguments(&start)["wait"], json!(true));
        assert!(start_arguments(&Start::default()).get("wait").is_none());
    }

    #[test]
    fn start_without_a_task_or_with_an_unknown_option_is_a_usage_error() {
        assert!(parse(&args(&["start"])).is_err());
        assert!(parse(&args(&["start", "--task", "  "])).is_err());
        assert!(parse(&args(&["start", "--task"])).is_err());
        assert!(parse(&args(&["start", "--task", "x", "--session", "3"])).is_err());
        assert!(parse(&args(&["start", "--task", "x", "--outlive=yes"])).is_err());
        assert!(parse(&args(&[])).is_err());
        assert!(parse(&args(&["list"])).is_err());
    }

    #[test]
    fn send_takes_a_name_and_one_text_with_interrupt_and_json_before_it() {
        assert_eq!(
            parse(&args(&["send", "worker", "do this\nand that"])),
            Ok(Command::Send(SendText {
                child: "worker".to_owned(),
                text: "do this\nand that".to_owned(),
                cancel: None,
                interrupt: false,
                now: false,
                wait: false,
                json: false,
            }))
        );
        assert_eq!(
            parse(&args(&["send", "--interrupt", "--json", "worker", "stop"])),
            Ok(Command::Send(SendText {
                child: "worker".to_owned(),
                text: "stop".to_owned(),
                cancel: None,
                interrupt: true,
                now: false,
                wait: false,
                json: true,
            }))
        );
        // After `--` the text is the text, dashes and all.
        assert_eq!(
            parse(&args(&["send", "worker", "--", "--interrupt is a flag"])),
            Ok(Command::Send(SendText {
                child: "worker".to_owned(),
                text: "--interrupt is a flag".to_owned(),
                cancel: None,
                interrupt: false,
                now: false,
                wait: false,
                json: false,
            }))
        );
    }

    #[test]
    fn send_without_a_name_or_a_text_or_with_a_second_text_or_an_unknown_option_is_a_usage_error() {
        for bad in [
            vec!["send"],
            vec!["send", "worker"],
            vec!["send", "worker", "  "],
            vec!["send", "worker", "one", "two"],
            vec!["send", "worker", "--", "one", "two"],
            vec!["send", "worker", "one", "--", "two"],
            vec!["send", "--wait=yes", "worker", "text"],
            vec!["send", "--force", "worker", "text"],
        ] {
            assert!(parse(&args(&bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn send_takes_wait_and_asks_for_it_only_when_given() {
        let Ok(Command::Send(send)) = parse(&args(&["send", "--wait", "worker", "text"])) else {
            panic!("send --wait parses");
        };
        assert!(send.wait);
        assert_eq!(
            send_arguments(&send),
            json!({ "child": "worker", "text": "text", "wait": true })
        );
        assert!(send_arguments(&SendText::default()).get("wait").is_none());
    }

    #[test]
    fn send_calls_the_send_tool_with_the_name_the_text_and_interrupt_only_when_asked() {
        let sent = SendText {
            child: "worker".to_owned(),
            text: "hello".to_owned(),
            cancel: None,
            interrupt: false,
            now: false,
            wait: false,
            json: false,
        };
        assert_eq!(
            send_arguments(&sent),
            json!({ "child": "worker", "text": "hello" })
        );
        assert_eq!(
            send_arguments(&SendText {
                interrupt: true,
                wait: false,
                ..sent.clone()
            }),
            json!({ "child": "worker", "text": "hello", "interrupt": true })
        );
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(
                false,
                &[
                    "Sent to worker.",
                    r#"{"sent":"worker","interrupted":false}"#,
                ],
            ),
        ]);
        assert_eq!(
            execute(&Command::Send(sent), &host.url, "t"),
            Outcome::done("Sent to worker.".to_owned())
        );
    }

    #[test]
    fn read_takes_a_name_with_lines_and_json_in_any_order() {
        assert_eq!(
            parse(&args(&["read", "worker"])),
            Ok(Command::Read(ReadScreen {
                child: "worker".to_owned(),
                lines: None,
                json: false,
            }))
        );
        assert_eq!(
            parse(&args(&["read", "--lines", "120", "worker", "--json"])),
            Ok(Command::Read(ReadScreen {
                child: "worker".to_owned(),
                lines: Some(120),
                json: true,
            }))
        );
        assert_eq!(
            parse(&args(&["read", "worker", "--lines=0"])),
            Ok(Command::Read(ReadScreen {
                child: "worker".to_owned(),
                lines: Some(0),
                json: false,
            }))
        );
    }

    #[test]
    fn read_without_a_name_or_with_a_bad_number_or_a_second_name_is_a_usage_error() {
        for bad in [
            vec!["read"],
            vec!["read", "  "],
            vec!["read", "a", "b"],
            vec!["read", "--lines", "worker"],
            vec!["read", "--lines", "-3", "worker"],
            vec!["read", "worker", "--lines"],
            vec!["read", "--json=1", "worker"],
            vec!["read", "--all", "worker"],
        ] {
            assert!(parse(&args(&bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn read_calls_the_read_tool_with_lines_only_when_asked_and_prints_the_screen_as_it_is() {
        let read = ReadScreen {
            child: "worker".to_owned(),
            lines: None,
            json: false,
        };
        assert_eq!(read_arguments(&read), json!({ "child": "worker" }));
        assert_eq!(
            read_arguments(&ReadScreen {
                lines: Some(5),
                ..read.clone()
            }),
            json!({ "child": "worker", "lines": 5 })
        );
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(
                false,
                &["one\ntwo", r#"{"name":"worker","lines":["one","two"]}"#],
            ),
        ]);
        assert_eq!(
            execute(&Command::Read(read), &host.url, "t"),
            Outcome::done("one\ntwo".to_owned())
        );
    }

    #[test]
    fn stop_takes_one_name_a_keep_flag_and_a_json_flag() {
        assert_eq!(
            parse(&args(&["stop", "agent-2", "--json"])),
            Ok(Command::Stop(Stop {
                child: "agent-2".to_owned(),
                keep: false,
                json: true
            }))
        );
        assert_eq!(
            parse(&args(&["stop", "--keep", "agent-2"])),
            Ok(Command::Stop(Stop {
                child: "agent-2".to_owned(),
                keep: true,
                json: false
            }))
        );
        assert_eq!(
            stop_arguments(&Stop {
                child: "agent-2".to_owned(),
                keep: true,
                json: false
            }),
            json!({ "child": "agent-2", "keep": true })
        );
        assert_eq!(
            stop_arguments(&Stop {
                child: "agent-2".to_owned(),
                keep: false,
                json: false
            }),
            json!({ "child": "agent-2" })
        );
        assert!(parse(&args(&["stop"])).is_err());
        assert!(parse(&args(&["stop", "a", "b"])).is_err());
        assert!(parse(&args(&["stop", "--force", "a"])).is_err());
    }

    #[test]
    fn the_token_goes_only_to_a_loopback_address() {
        let ok = endpoint_of(URL_VAR, "http://127.0.0.1:4321/mcp/agents").expect("loopback");
        assert_eq!(ok.address, "127.0.0.1:4321".parse().unwrap());
        assert_eq!(ok.path, "/mcp/agents");
        assert!(endpoint_of(URL_VAR, "http://[::1]:4321/mcp/agents").is_ok());
        for refused in [
            "http://192.0.2.7:4321/mcp/agents",
            "https://127.0.0.1:4321/mcp/agents",
            "127.0.0.1:4321/mcp/agents",
            "http://127.0.0.1/mcp/agents",
        ] {
            assert!(endpoint_of(URL_VAR, refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_chunked_answer_and_an_event_stream_are_read() {
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
            5\r\nhello\r\n6;ext=1\r\n world\r\n0\r\n\r\n";
        let reply = parse_reply(chunked).expect("a reply");
        assert_eq!(
            (reply.status, reply.body.as_slice()),
            (200, &b"hello world"[..])
        );
        let stream = json_of(
            b"event: message\ndata: {\"id\":2,\"result\":{\"ok\":1}}\n\n",
            2,
        )
        .expect("data");
        assert_eq!(stream["result"]["ok"], 1);
        assert!(parse_reply(b"HTTP/1.1 200 OK").is_err());
    }

    #[test]
    fn the_answer_in_an_event_stream_is_the_event_for_this_request_not_a_progress_event() {
        let progress =
            "data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/message\",\"params\":{}}\n\n";
        let result = "data: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"ok\":1}}\n\n";
        let stream = format!("{progress}{result}");
        assert_eq!(
            json_of(stream.as_bytes(), 2).expect("the result")["result"]["ok"],
            1
        );

        // A stream cut off after its progress events has no answer, and says
        // that the command can be run again, never an empty success.
        assert_eq!(json_of(progress.as_bytes(), 2), Err(CUT_OFF.to_owned()));
        // An answer to another request is not this one's.
        assert_eq!(json_of(result.as_bytes(), 3), Err(CUT_OFF.to_owned()));
    }

    /// A host that answers `answers` in turn over loopback and records what it
    /// was sent.
    pub(crate) struct Host {
        pub url: String,
        pub seen: Arc<Mutex<Vec<String>>>,
    }

    pub(crate) fn host(answers: Vec<(u16, String)>) -> Host {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}/mcp/agents", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        std::thread::spawn(move || {
            for (status, body) in answers {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                loop {
                    let read = stream.read(&mut buffer).unwrap_or(0);
                    request.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&request).into_owned();
                    let Some(at) = text.find("\r\n\r\n") else {
                        if read == 0 {
                            break;
                        }
                        continue;
                    };
                    let length = text
                        .lines()
                        .find_map(|line| line.strip_prefix("Content-Length: "))
                        .and_then(|value| value.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if request.len() >= at + 4 + length || read == 0 {
                        break;
                    }
                }
                record
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request).into_owned());
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        Host { url, seen }
    }

    pub(crate) fn rpc_result(result: Value) -> (u16, String) {
        (
            200,
            json!({ "jsonrpc": "2.0", "id": 1, "result": result }).to_string(),
        )
    }

    pub(crate) fn tool_answer(failed: bool, texts: &[&str]) -> (u16, String) {
        rpc_result(json!({
            "isError": failed,
            "content": texts.iter().map(|text| json!({ "type": "text", "text": text })).collect::<Vec<_>>(),
        }))
    }

    fn start_command(json: bool) -> Command {
        Command::Start(Start {
            task: "do it".to_owned(),
            json,
            ..Start::default()
        })
    }

    #[test]
    fn start_prints_the_childs_name_or_with_json_the_tools_answer_and_sends_the_token() {
        let reply = r#"{"name":"agent","backend":"b"}"#;
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(false, &["Started agent.", reply]),
            rpc_result(json!({})),
            tool_answer(false, &["Started agent.", reply]),
        ]);
        let text = execute(&start_command(false), &host.url, "secret-token");
        assert_eq!(text, Outcome::done("agent".to_owned()));
        let json = execute(&start_command(true), &host.url, "secret-token");
        assert_eq!(json, Outcome::done(reply.to_owned()));
        let seen = host.seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 4);
        assert!(
            seen.iter()
                .all(|request| request.contains("Authorization: Bearer secret-token"))
        );
        assert!(seen[1].contains("\"agents_start\"") && seen[1].contains("\"do it\""));
    }

    fn wait_command(all: bool, json: bool) -> Command {
        Command::Wait(Wait {
            all,
            children: vec!["reviewer".to_owned()],
            background: false,
            json,
        })
    }

    #[test]
    fn wait_prints_the_news_or_with_json_the_tools_answer_and_marks_the_request_as_from_a_shell() {
        let news = "reviewer reported done: Fixed both bugs.";
        let structured = r#"{"news":[{"child":"reviewer","event":"report","state":"done","text":"Fixed both bugs."}],"working":[],"ended":"news"}"#;
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(false, &[news, structured]),
            rpc_result(json!({})),
            tool_answer(false, &[news, structured]),
        ]);
        assert_eq!(
            execute(&wait_command(true, false), &host.url, "t"),
            Outcome::done(news.to_owned())
        );
        assert_eq!(
            execute(&wait_command(false, true), &host.url, "t"),
            Outcome::done(structured.to_owned())
        );
        let seen = host.seen.lock().unwrap().clone();
        assert!(seen[1].contains("\"agents_wait\""));
        assert!(seen[1].contains("\"for\":\"all\"") && seen[1].contains("\"reviewer\""));
        assert!(seen[3].contains("\"for\":\"any\""));
        assert!(
            seen.iter()
                .all(|request| request.contains("x-floti-shell: 1")),
            "{seen:?}"
        );
    }

    #[test]
    fn a_refused_wait_exits_non_zero_with_the_reason() {
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(
                true,
                &["ghost is not one of your agents. Yours are: reviewer."],
            ),
        ]);
        let outcome = execute(&wait_command(false, false), &host.url, "t");
        assert_eq!(outcome.code, 1);
        assert_eq!(outcome.out, None);
        assert_eq!(
            outcome.err.as_deref(),
            Some("ghost is not one of your agents. Yours are: reviewer.")
        );
    }

    #[test]
    fn start_with_wait_prints_the_name_and_then_the_news() {
        let text = "Started reviewer.\nname: reviewer\n\nreviewer reported done: ok";
        let structured = r#"{"name":"reviewer","news":[],"working":[],"ended":"news"}"#;
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(false, &[text, structured]),
        ]);
        let command = Command::Start(Start {
            task: "t".to_owned(),
            wait: true,
            ..Start::default()
        });
        assert_eq!(
            execute(&command, &host.url, "t"),
            Outcome::done("reviewer\nreviewer reported done: ok".to_owned())
        );
        assert!(host.seen.lock().unwrap()[1].contains("\"wait\":true"));
    }

    #[test]
    fn run_takes_its_options_then_everything_after_the_double_dash_as_the_command() {
        assert_eq!(
            parse(&args(&[
                "run", "--name", "tests", "--wait", "--json", "--", "pnpm", "test", "--name", "x",
            ])),
            Ok(Command::Run(Run {
                command: args(&["pnpm", "test", "--name", "x"]),
                name: Some("tests".to_owned()),
                wait: true,
                json: true,
            }))
        );
        assert_eq!(
            parse(&args(&[
                "run",
                "--name=a b",
                "--",
                "pnpm test && echo done"
            ])),
            Ok(Command::Run(Run {
                command: args(&["pnpm test && echo done"]),
                name: Some("a b".to_owned()),
                ..Run::default()
            }))
        );
    }

    #[test]
    fn run_without_a_command_or_with_an_option_it_does_not_have_is_refused() {
        for bad in [
            vec!["run"],
            vec!["run", "--name", "x"],
            vec!["run", "--"],
            vec!["run", "--", "  "],
            vec!["run", "--name"],
            vec!["run", "--wait=yes", "--", "ls"],
            vec!["run", "--folder", "x", "--", "ls"],
            vec!["run", "pnpm", "test"],
        ] {
            let refused = parse(&args(&bad)).unwrap_err();
            assert!(!refused.is_empty(), "{bad:?}");
        }
        assert!(
            parse(&args(&["run", "--name", "x"]))
                .unwrap_err()
                .contains("Give the command after --")
        );
    }

    #[test]
    fn run_calls_agents_run_with_its_words_name_and_wait() {
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(false, &["Started tests.", r#"{"name":"tests"}"#]),
        ]);
        let command = Command::Run(Run {
            command: args(&["pnpm", "test"]),
            name: Some("tests".to_owned()),
            wait: false,
            json: false,
        });
        assert_eq!(
            execute(&command, &host.url, "t"),
            Outcome::done("tests".to_owned())
        );
        let seen = host.seen.lock().unwrap().clone();
        assert!(seen[1].contains("\"agents_run\""), "{seen:?}");
        assert!(seen[1].contains(r#""command":["pnpm","test"]"#), "{seen:?}");
        assert!(seen[1].contains(r#""name":"tests""#), "{seen:?}");
        assert!(!seen[1].contains("\"wait\""), "{seen:?}");
        assert!(seen[1].contains("x-floti-shell: 1"), "{seen:?}");
    }

    #[test]
    fn run_with_wait_prints_the_name_and_the_news_and_exits_with_the_commands_code() {
        let text =
            "Started tests.\nname: tests\n\ntests ended with exit code 3. Its last lines:\nline 1";
        let structured = |code: Value| {
            json!({
                "name": "tests",
                "news": [{ "child": "tests", "event": "ended", "exitCode": code, "lastLines": ["line 1"] }],
                "working": [],
                "ended": "news",
            })
            .to_string()
        };
        for (code, wanted) in [
            (json!(0), 0),
            (json!(3), 3),
            (json!(255), 255),
            (json!(256), 1),
            (json!(-1), 1),
            // 0xC0000005 wrapped to a signed 32-bit value: it fits no exit
            // status, so the call ends with 1 and its text and JSON carry it.
            (json!(-1_073_741_819), 1),
        ] {
            let host = host(vec![
                rpc_result(json!({})),
                tool_answer(false, &[text, &structured(code.clone())]),
            ]);
            let command = Command::Run(Run {
                command: args(&["pnpm", "test"]),
                wait: true,
                ..Run::default()
            });
            let outcome = execute(&command, &host.url, "t");
            assert_eq!(outcome.code, wanted, "{code}");
            assert_eq!(
                outcome.out.as_deref(),
                Some("tests\ntests ended with exit code 3. Its last lines:\nline 1")
            );
            assert!(host.seen.lock().unwrap()[1].contains("\"wait\":true"));
        }

        // With --json the answer is the tool's, and the status is the same.
        let as_json = host(vec![
            rpc_result(json!({})),
            tool_answer(false, &[text, &structured(json!(5))]),
        ]);
        let command = Command::Run(Run {
            command: args(&["pnpm"]),
            wait: true,
            json: true,
            ..Run::default()
        });
        let outcome = execute(&command, &as_json.url, "t");
        assert_eq!(outcome.code, 5);
        assert_eq!(outcome.out, Some(structured(json!(5))));

        // A command that was stopped, or not waited out, has no code to give.
        for news in [
            json!([{ "child": "tests", "event": "ended", "state": "stopped" }]),
            json!([]),
        ] {
            let host = host(vec![
                rpc_result(json!({})),
                tool_answer(
                    false,
                    &[
                        "Started tests.\n\nNothing new yet.",
                        &json!({ "name": "tests", "news": news }).to_string(),
                    ],
                ),
            ]);
            let command = Command::Run(Run {
                command: args(&["pnpm"]),
                wait: true,
                ..Run::default()
            });
            assert_eq!(execute(&command, &host.url, "t").code, 1);
        }
    }

    #[test]
    fn run_without_wait_exits_zero_whatever_the_answer_says_of_a_code() {
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(false, &["Started tests.", r#"{"name":"tests"}"#]),
        ]);
        let command = Command::Run(Run {
            command: args(&["pnpm"]),
            ..Run::default()
        });
        assert_eq!(execute(&command, &host.url, "t").code, 0);
    }

    #[test]
    fn a_refusal_is_printed_to_standard_error_and_exits_non_zero_without_the_token() {
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(true, &["The limit of 4 running agents per parent holds."]),
        ]);
        let outcome = execute(&start_command(false), &host.url, "secret-token");
        assert_eq!(outcome.code, 1);
        assert_eq!(outcome.out, None);
        assert_eq!(
            outcome.err.as_deref(),
            Some("The limit of 4 running agents per parent holds.")
        );
        assert!(!format!("{outcome:?}").contains("secret-token"));
    }

    #[test]
    fn an_unauthorised_or_missing_route_is_said_plainly_and_names_no_token() {
        for (status, wanted) in [(401, "token"), (404, "no agents")] {
            let host = host(vec![(status, String::new())]);
            let outcome = execute(&start_command(false), &host.url, "secret-token");
            assert_eq!(outcome.code, 1, "{status}");
            let message = outcome.err.expect("a message");
            assert!(message.contains(wanted), "{message}");
            assert!(!message.contains("secret-token"), "{message}");
        }
    }

    fn titled(text: &str) -> Result<SessionCommand, String> {
        Ok(SessionCommand::Title(Title {
            text: text.to_owned(),
        }))
    }

    #[test]
    fn session_title_takes_its_words_as_one_title_and_refuses_none() {
        assert_eq!(
            parse_session(&args(&["title", "Agents page: edit and delete agents"])),
            titled("Agents page: edit and delete agents")
        );
        // Unquoted, the words are the same title.
        assert_eq!(
            parse_session(&args(&["title", "Fix", "the", "login"])),
            titled("Fix the login")
        );
        assert_eq!(
            parse_session(&args(&["title", "--", "--dashes", "first"])),
            titled("--dashes first")
        );
        for refused in [&["title"][..], &["title", "  "], &["name", "x"], &[]] {
            assert!(parse_session(&args(refused)).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn session_notify_takes_its_words_as_one_text_and_calls_notify_user() {
        assert_eq!(
            parse_session(&args(&["notify", "All", "done."])),
            Ok(SessionCommand::Notify {
                text: "All done.".to_owned(),
                asked: false
            })
        );
        assert_eq!(
            parse_session(&args(&["notify", "--asked", "--", "--done"])),
            Ok(SessionCommand::Notify {
                text: "--done".to_owned(),
                asked: true
            })
        );
        assert_eq!(
            parse_session(&args(&["notify", "All", "done.", "--asked"])),
            Ok(SessionCommand::Notify {
                text: "All done.".to_owned(),
                asked: true
            })
        );
        assert_eq!(
            parse_session(&args(&["notify", "--", "Pass", "--asked"])),
            Ok(SessionCommand::Notify {
                text: "Pass --asked".to_owned(),
                asked: false
            })
        );
        for refused in [&["notify", " "][..], &["notify", "--asked"]] {
            assert!(parse_session(&args(refused)).is_err(), "{refused:?}");
        }
        let sent = host(vec![
            rpc_result(json!({})),
            tool_answer(false, &["Sent to the user's phone."]),
        ]);
        assert_eq!(
            execute_notify("All done.", true, &sent.url, "secret-token"),
            Outcome::done("Sent to the user's phone.".to_owned())
        );
        let seen = sent.seen.lock().unwrap().clone();
        let call = seen.last().expect("the call");
        assert!(call.contains(r#""name":"notify_user""#), "{call}");
        assert!(call.contains(r#""text":"All done.""#), "{call}");
        assert!(call.contains(r#""asked":true"#), "{call}");
    }

    #[test]
    fn session_share_and_unshare_take_a_port_or_an_artifact_and_call_a_tool_each() {
        for words in [["share", "--public", "5173"], ["share", "5173", "--public"]] {
            assert_eq!(
                parse_session(&args(&words)),
                Ok(SessionCommand::Share {
                    of: Shared::Port(5173),
                    on: true,
                    public: true
                })
            );
        }
        assert!(parse_session(&args(&["unshare", "--public", "5173"])).is_err());
        let artifact = |on, public| {
            Ok(SessionCommand::Share {
                of: Shared::Artifact("a1".to_owned()),
                on,
                public,
            })
        };
        for (words, on, public) in [
            (&["share", "--artifact", "a1"][..], true, false),
            (&["share", "--public", "--artifact", "a1"], true, true),
            (&["share", "--artifact", "a1", "--public"], true, true),
            (&["unshare", "--artifact", "a1"], false, false),
        ] {
            assert_eq!(parse_session(&args(words)), artifact(on, public));
        }
        let sent = host(vec![rpc_result(json!({})), tool_answer(false, &["Said."])]);
        execute_share(
            &Shared::Artifact("a1".to_owned()),
            true,
            true,
            &sent.url,
            "t",
        );
        let seen = sent.seen.lock().unwrap().clone();
        let call = seen.last().expect("the call");
        assert!(
            call.contains(r#""artifact":"a1""#) && call.contains(r#""public":true"#),
            "{call}"
        );
        for (word, on, tool, public) in [
            ("share", true, "share_link", false),
            ("share", true, "share_link", true),
            ("unshare", false, "share_stop", false),
        ] {
            assert_eq!(
                parse_session(&args(&[word, "5173"])),
                Ok(SessionCommand::Share {
                    of: Shared::Port(5173),
                    on,
                    public: false
                })
            );
            for refused in [
                &[word][..],
                &[word, "x"],
                &[word, "70000"],
                &[word, "1", "2"],
                &[word, "--artifact"],
                &[word, "--artifact", " "],
                &[word, "--artifact", "a1", "5173"],
            ] {
                assert!(parse_session(&args(refused)).is_err(), "{refused:?}");
            }
            let sent = host(vec![rpc_result(json!({})), tool_answer(false, &["Said."])]);
            assert_eq!(
                execute_share(&Shared::Port(5173), on, public, &sent.url, "secret-token"),
                Outcome::done("Said.".to_owned())
            );
            let seen = sent.seen.lock().unwrap().clone();
            let call = seen.last().expect("the call");
            assert!(call.contains(&format!(r#""name":"{tool}""#)), "{call}");
            assert!(call.contains(r#""port":5173"#), "{call}");
            assert_eq!(call.contains(r#""public":true"#), public, "{call}");
        }
    }

    #[test]
    fn session_send_takes_a_number_then_its_words_as_one_text_and_refuses_what_is_missing() {
        let sent = |session, text: &str, wait| {
            Ok(SessionCommand::Send(PeerText {
                session,
                text: text.to_owned(),
                cancel: None,
                wait,
                now: false,
            }))
        };
        assert_eq!(
            parse_session(&args(&["send", "12", "The launcher work is merged."])),
            sent(12, "The launcher work is merged.", false)
        );
        assert_eq!(
            parse_session(&args(&["send", "--wait", "12", "rebase", "on", "main"])),
            sent(12, "rebase on main", true)
        );
        assert_eq!(
            parse_session(&args(&["send", "12", "--", "--force", "is", "fine"])),
            sent(12, "--force is fine", false)
        );
        assert_eq!(
            parse_session(&args(&["send", "--now", "12", "stop there"])),
            Ok(SessionCommand::Send(PeerText {
                session: 12,
                text: "stop there".to_owned(),
                cancel: None,
                wait: false,
                now: true,
            }))
        );
        for (refused, says) in [
            (&["send"][..], "session number"),
            (&["send", "--wait"], "session number"),
            (&["send", "agnostic", "hello"], "not a session number"),
            (&["send", "-3", "hello"], "not a session number"),
            (&["send", "12"], "Give the text"),
            (&["send", "12", "  "], "Give the text"),
            (
                &["send", "--force", "12", "x"],
                "not a floti session send option",
            ),
            (&["send", "--now", "--cancel", "31", "12"], "not both"),
        ] {
            let reason = parse_session(&args(refused)).unwrap_err();
            assert!(reason.contains(says), "{refused:?}: {reason}");
        }
    }

    #[test]
    fn session_send_calls_the_sessions_tool_and_prints_its_answer_or_refusal() {
        let delivered = host(vec![
            rpc_result(json!({})),
            tool_answer(false, &["Delivered to agnostic (session 12)."]),
        ]);
        let send = PeerText {
            session: 12,
            text: "rebase on main".to_owned(),
            cancel: None,
            wait: true,
            now: true,
        };
        assert_eq!(
            execute_peer_send(&send, &delivered.url, "secret-token"),
            Outcome::done("Delivered to agnostic (session 12).".to_owned())
        );
        let seen = delivered.seen.lock().unwrap().clone();
        let call = seen.last().expect("the call");
        assert!(call.contains(r#""name":"sessions_send""#), "{call}");
        assert!(call.contains(r#""session":12"#), "{call}");
        assert!(call.contains(r#""text":"rebase on main""#), "{call}");
        assert!(call.contains(r#""wait":true"#), "{call}");

        let refused = host(vec![
            rpc_result(json!({})),
            tool_answer(true, &["agnostic (session 12) has ended."]),
        ]);
        let outcome = execute_peer_send(&send, &refused.url, "secret-token");
        assert_eq!(outcome.code, 1);
        assert_eq!(
            outcome.err.as_deref(),
            Some("agnostic (session 12) has ended.")
        );

        let off = host(vec![(404, String::new())]);
        let outcome = execute_peer_send(&send, &off.url, "secret-token");
        assert_eq!(outcome.code, 1);
        let message = outcome.err.expect("a message");
        assert!(message.contains("no session tools"), "{message}");
        assert!(!message.contains("secret-token"), "{message}");
    }

    #[test]
    fn session_title_calls_the_sessions_tool_and_prints_its_answer_or_refusal() {
        let titled = host(vec![
            rpc_result(json!({})),
            tool_answer(false, &["Titled this session: Fix the login"]),
        ]);
        let title = Title {
            text: "Fix the login".to_owned(),
        };
        assert_eq!(
            execute_title(&title, &titled.url, "secret-token"),
            Outcome::done("Titled this session: Fix the login".to_owned())
        );
        let seen = titled.seen.lock().unwrap().clone();
        let call = seen.last().expect("the call");
        assert!(call.contains(r#""name":"session_title""#), "{call}");
        assert!(call.contains(r#""title":"Fix the login""#), "{call}");

        let refused = host(vec![
            rpc_result(json!({})),
            tool_answer(true, &["A title is one line."]),
        ]);
        let outcome = execute_title(&title, &refused.url, "secret-token");
        assert_eq!(outcome.code, 1);
        assert_eq!(outcome.err.as_deref(), Some("A title is one line."));

        // A launch without the session tools has no route for them.
        let off = host(vec![(404, String::new())]);
        let outcome = execute_title(&title, &off.url, "secret-token");
        assert_eq!(outcome.code, 1);
        let message = outcome.err.expect("a message");
        assert!(message.contains("no session tools"), "{message}");
        assert!(!message.contains("secret-token"), "{message}");
    }

    #[test]
    fn stop_prints_the_tools_text_and_a_host_that_is_not_there_is_a_refusal() {
        let host = host(vec![
            rpc_result(json!({})),
            tool_answer(
                false,
                &["Stopped agent.", r#"{"stopped":"agent","also":[]}"#],
            ),
        ]);
        let stop = Command::Stop(Stop {
            child: "agent".to_owned(),
            keep: false,
            json: false,
        });
        assert_eq!(
            execute(&stop, &host.url, "t"),
            Outcome::done("Stopped agent.".to_owned())
        );
        // Nothing listens there now.
        let gone = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp/agents", gone.local_addr().unwrap());
        drop(gone);
        assert_eq!(execute(&stop, &url, "t").code, 1);
    }
}
