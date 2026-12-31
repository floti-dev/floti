//! floti-agents: start, send to, read, rename, list, wait on and stop an
//! agent's own children, start a session of its user's own, list the agents they can be started as, and (for a child) report
//! to its parent,
//! served to the host's sessions on the agent tools listener at `/mcp/agents`
//! (`floti_agents.json`).
//!
//! **Only the host serves it, and only to a session's own children.** Which
//! session is calling is which bearer token arrived ([`Caller`]); no tool
//! takes a session id, every name a tool is given is resolved among the
//! caller's own children, and anything else is not found. The work is
//! `Hosted`'s (`hosted/children.rs`): this module is the tool surface over it,
//! so that the tools and `floti agent` (which calls these same tools) answer
//! one way.
//!
//! **A standalone start is no child.** `agents_start` with `standalone` starts
//! a session of the user's own (`hosted/children/own.rs`), which none of these
//! tools reaches afterwards.
//!
//! **Nothing here needs a client.** A call is answered by the host alone, with
//! nobody attached: a child is started, listed and stopped whether or not a
//! window is open.
//!
//! **News comes through a wait.** What a child tells its parent (its report,
//! that it needs a person, that its turn ended, that it ended, an error) is
//! kept in the parent's inbox (`hosted/children/inbox.rs`) and returned by
//! `agents_wait`, or by `agents_start` and `agents_send` with `wait`, in order,
//! naming the child and the event. A wait holds, answering as a stream that says it is still
//! there, only where the caller's agent can wait in the background: its own
//! tool call for one that moves long calls to the background, a command in its
//! shell (`floti agent wait`, marked by the shell header) for one that wakes
//! on a finished background command. Any other agent's wait answers at once.
//! What a wait returns is marked heard only once the answer has reached its
//! caller ([`Delivery`]), so a dropped wait loses nothing.
//!
//! **A wait in the background is not ended by a person.** A held wait inside
//! an MCP task, or from the shell with `background` (which only
//! `floti agent wait --background` sends), runs in the background, and a
//! person typing into the caller does not end it; any other held wait holds
//! up the caller's turn and ends at a person's key (`children/wait.rs`).
//!
//! **A wait is a task where the agent offers them.** An agent whose backend
//! declares MCP tasks (`Hosted::waits_as_task`; Claude Code from 2.1.304) and
//! asks for them on its own tool call (the tasks extension at 2026-07-28) has
//! `agents_wait`, and `agents_start` or `agents_send` with `wait`, answered at once with a
//! working task ([`ToolFamily::answers_as_task`]). The wait runs inside it and
//! always holds; the task completes with the text and JSON a held wait would
//! return, and the news in it is marked heard once `tasks/get` has handed that
//! result over in full. Cancelling the task, the session ending or a host
//! restart drops it and leaves the news for the next wait. Without the
//! extension, over 2025-06-18, from the shell, or for an agent that declares
//! no tasks, a wait is held or answered at once as above.
//!
//! **`agents_report` is a child's.** It is listed and allowed, per caller, only
//! for a session that has a parent; anyone else is told the family has no such
//! tool.
//!
//! **Every tool answers in two blocks.** The first is the text a model reads;
//! the second is the same answer as JSON, which `floti agent --json` prints.
//! A refusal is one block of text, marked as an error.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock, Weak};

use serde::Deserialize;
use serde_json::{Value, json};

use super::hosted::{
    AgentDid, AgentEntry, AgentsAvailable, ChildEntry, ChildRead, ChildSent, ChildStopped,
    ChildrenListed, Holding, Hosted, ReadChild, RunCommand, SendChild, StartChild, WaitEnd,
    WaitFor, WaitRequest, Waited, off_runtime,
};
use crate::agent::availability::Availability;
use crate::agent_tools::{
    CallToolResult, Caller, ContentBlock, Delivery, GrantScope, JsonObject, Tool, ToolFamily,
    ToolFuture,
};
use crate::session::SessionId;

/// The family as the table gives it: its name, route, instructions and each
/// tool's name, description and input schema.
#[derive(Debug, Deserialize)]
struct Table {
    name: String,
    path: String,
    instructions: String,
    tools: Vec<Spec>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Spec {
    name: String,
    description: String,
    input_schema: JsonObject,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("floti_agents.json"))
        .expect("floti_agents.json is the agents family's table")
});

/// The family's name, as an agent's permission rules name it.
pub(crate) const FAMILY: &str = "floti-agents";

const AGENTS_START: &str = "agents_start";
const AGENTS_SEND: &str = "agents_send";
const AGENTS_READ: &str = "agents_read";
const AGENTS_LIST: &str = "agents_list";
const AGENTS_STOP: &str = "agents_stop";
const AGENTS_AVAILABLE: &str = "agents_available";
const AGENTS_RUN: &str = "agents_run";
const AGENTS_RENAME: &str = "agents_rename";

/// What `agents_available` was called before agents were called agents. A
/// session launched before the rename may still call it by this name.
const RETIRED_NAMES: &[(&str, &str)] = &[("agents_roles", AGENTS_AVAILABLE)];
const AGENTS_WAIT: &str = "agents_wait";
const AGENTS_REPORT: &str = "agents_report";

/// The most characters of a report's text. A longer answer is written to a
/// file, and the report gives its path.
pub(crate) const MAX_REPORT_CHARS: usize = 4000;

/// The shell commands a launch runs without asking beside the tools, one for
/// each tool `floti agent` calls, each named on its own: never `floti agent`
/// as a prefix, which would allow its siblings with it.
pub(crate) const COMMANDS: &[&str] = &[
    "floti agent start",
    "floti agent send",
    "floti agent wait",
    "floti agent read",
    "floti agent stop",
    "floti agent run",
    "floti agent rename",
];

/// The answer while the host is still assembling what the tools act on.
const STILL_STARTING: &str =
    "Floti cannot answer that right now - it is still starting up. Try again in a moment.";

/// The answer to a call from a token whose session the host has not yet
/// started: a token is minted before its session is.
const NOT_YET_RUNNING: &str = "Your session has not finished starting. Try again in a moment.";

/// The family: its switch (the `sessionAgents` setting as last written) and
/// the host it acts through, once the host has built one.
pub(crate) struct FlotiAgents {
    on: AtomicBool,
    hosted: OnceLock<Weak<Hosted>>,
}

impl FlotiAgents {
    /// Off, acting through nothing: the host switches it as its settings say
    /// once it has read them.
    pub fn new() -> Self {
        Self {
            on: AtomicBool::new(false),
            hosted: OnceLock::new(),
        }
    }

    /// Switches it on or off; a request reads it, so it takes effect at once.
    pub fn switch(&self, on: bool) {
        self.on.store(on, Ordering::SeqCst);
    }

    /// What it acts through from now on. Only the first given is kept.
    pub fn act_through(&self, hosted: Weak<Hosted>) {
        let _ = self.hosted.set(hosted);
    }

    fn hosted(&self) -> Option<Arc<Hosted>> {
        self.hosted.get().and_then(Weak::upgrade)
    }

    /// Whether `caller` is a session that has a parent to report to.
    fn reports_to_parent(&self, caller: Caller) -> bool {
        caller
            .session
            .zip(self.hosted())
            .is_some_and(|(session, hosted)| hosted.reports_to_parent(session))
    }
}

impl ToolFamily for FlotiAgents {
    fn name(&self) -> &str {
        &TABLE.name
    }

    fn route(&self) -> &str {
        &TABLE.path
    }

    fn instructions(&self) -> &str {
        &TABLE.instructions
    }

    fn is_on(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    fn tools(&self) -> Vec<Tool> {
        TABLE
            .tools
            .iter()
            .map(|spec| {
                Tool::new(
                    spec.name.clone(),
                    spec.description.clone(),
                    spec.input_schema.clone(),
                )
            })
            .collect()
    }

    /// Every tool but `agents_report` for a caller with no parent.
    fn tools_for(&self, caller: Caller) -> Vec<Tool> {
        let reports = self.reports_to_parent(caller);
        self.tools()
            .into_iter()
            .filter(|tool| reports || tool.name != AGENTS_REPORT)
            .collect()
    }

    /// Every tool: each acts only on the caller's own children or its own
    /// parent, so none needs asking about.
    fn allowed_tools(&self) -> Vec<String> {
        TABLE.tools.iter().map(|spec| spec.name.clone()).collect()
    }

    fn allowed_tools_in(&self, scope: GrantScope) -> Vec<String> {
        TABLE
            .tools
            .iter()
            .filter(|spec| scope.reports_to_parent || spec.name != AGENTS_REPORT)
            .map(|spec| spec.name.clone())
            .collect()
    }

    /// Its waits can answer as MCP tasks, where a caller asks for them.
    fn offers_tasks(&self) -> bool {
        true
    }

    /// A wait, or a start that waits, holds where the caller's agent can wait
    /// in the background or keeps a long call open (`Hosted::waits_hold`).
    fn holds(&self, caller: Caller, name: &str, arguments: &JsonObject) -> bool {
        // A run that waits from the caller's shell holds whatever its agent
        // can do: the command `floti agent run --wait` is what holds, and it
        // ends on its own.
        if name == AGENTS_RUN && caller.shell {
            return is_wait(name, arguments);
        }
        is_wait(name, arguments)
            && caller
                .session
                .zip(self.hosted())
                .is_some_and(|(session, hosted)| hosted.waits_hold(session, caller.shell))
    }

    fn retired_names(&self) -> &'static [(&'static str, &'static str)] {
        RETIRED_NAMES
    }

    /// A wait, or a start that waits, from the agent's own tool call is a task
    /// where the caller's agent declares MCP tasks (`Hosted::waits_as_task`).
    /// Without the tasks extension, over 2025-06-18 (the listener asks only
    /// of a call at 2026-07-28 that declares it), from the caller's shell, or
    /// from an agent that declares none, it holds or answers at once as
    /// [`Self::holds`] says.
    fn answers_as_task(&self, caller: Caller, name: &str, arguments: &JsonObject) -> bool {
        is_wait(name, arguments)
            && caller
                .session
                .zip(self.hosted())
                .is_some_and(|(session, hosted)| hosted.waits_as_task(session, caller.shell))
    }

    fn allowed_commands(&self) -> Vec<String> {
        COMMANDS
            .iter()
            .map(|command| (*command).to_owned())
            .collect()
    }

    fn call<'a>(&'a self, caller: Caller, name: &'a str, arguments: JsonObject) -> ToolFuture<'a> {
        self.call_with(caller, name, arguments, Delivery::default())
    }

    fn call_with<'a>(
        &'a self,
        caller: Caller,
        name: &'a str,
        arguments: JsonObject,
        delivery: Delivery,
    ) -> ToolFuture<'a> {
        Box::pin(async move {
            let Some(hosted) = self.hosted() else {
                return problem(STILL_STARTING);
            };
            let Some(me) = caller.session else {
                return problem(NOT_YET_RUNNING);
            };
            let from = Waiter {
                hosted: &hosted,
                me,
                shell: caller.shell,
                background: caller.shell
                    && matches!(arguments.get("background"), Some(Value::Bool(true))),
                delivery: &delivery,
            };
            match name {
                AGENTS_START => start(&from, &arguments).await,
                AGENTS_SEND => send(&from, &arguments).await,
                AGENTS_READ => read(Arc::clone(&hosted), me, &arguments).await,
                AGENTS_RUN => run(&from, &arguments).await,
                AGENTS_WAIT => wait(&from, &arguments).await,
                AGENTS_REPORT => report(Arc::clone(&hosted), me, &arguments).await,
                AGENTS_LIST => list(hosted, me).await,
                AGENTS_STOP => stop(hosted, me, &arguments).await,
                AGENTS_RENAME => rename(hosted, me, &arguments).await,
                AGENTS_AVAILABLE => agents(hosted, me).await,
                other => problem(&format!("{} has no tool named {other}.", TABLE.name)),
            }
        })
    }
}

/// Whether the call of tool `name` waits for news: `agents_wait`, or
/// `agents_start`, `agents_send` or `agents_run` with `wait` true.
fn is_wait(name: &str, arguments: &JsonObject) -> bool {
    match name {
        AGENTS_WAIT => true,
        AGENTS_START | AGENTS_SEND | AGENTS_RUN => {
            matches!(arguments.get("wait"), Some(Value::Bool(true)))
        }
        _ => false,
    }
}

/// A call that may wait: who is calling, how, and where to say what it
/// returned once it has been delivered.
struct Waiter<'a> {
    hosted: &'a Arc<Hosted>,
    me: SessionId,
    /// The call came from `floti agent` in the caller's shell.
    shell: bool,
    /// The call came from the caller's shell saying it runs there as a
    /// background command (`floti agent wait --background`).
    background: bool,
    delivery: &'a Delivery,
}

impl Waiter<'_> {
    /// Waits for the caller's news as asked, holding where its agent can (and
    /// always inside an MCP task, which is how such an agent holds), and says
    /// the news returned is heard once the answer has been delivered: for a
    /// task, once `tasks/get` has handed over its completed result.
    async fn wait(
        &self,
        wait_for: WaitFor,
        children: Vec<String>,
        message: Option<i64>,
    ) -> Result<Waited, String> {
        let holding = if self.delivery.is_task() || self.hosted.waits_hold(self.me, self.shell) {
            self.held()
        } else {
            Holding::No
        };
        self.wait_as(holding, wait_for, children, message).await
    }

    /// How this call holds when it does: in the background inside an MCP task
    /// or as a background command, and otherwise holding up the caller's
    /// turn, which a person's key then ends.
    fn held(&self) -> Holding {
        if self.delivery.is_task() || self.background {
            Holding::InBackground
        } else {
            Holding::BlockingTurn
        }
    }

    /// [`Self::wait`], holding as `holding` says.
    async fn wait_as(
        &self,
        holding: Holding,
        wait_for: WaitFor,
        children: Vec<String>,
        message: Option<i64>,
    ) -> Result<Waited, String> {
        let waited = self
            .hosted
            .wait_for_news(
                self.me,
                WaitRequest {
                    wait_for,
                    children,
                    message,
                    holding,
                },
            )
            .await?;
        self.delivery.on_delivered(waited.confirm(self.hosted));
        Ok(waited)
    }
}

/// `agents_start`: a child of the caller, started on the task given; with
/// `wait`, then the child's next news.
async fn start(from: &Waiter<'_>, arguments: &JsonObject) -> CallToolResult {
    let asked = start_request(arguments).and_then(|request| {
        let wait = flag(arguments, "wait")?.unwrap_or(false);
        Ok((request, wait))
    });
    let (request, wait) = match asked {
        Ok(asked) => asked,
        Err(refusal) => return problem(&refusal),
    };
    match flag(arguments, "standalone") {
        Ok(Some(true)) => return start_standalone(from, request, wait).await,
        Ok(_) => {}
        Err(refusal) => return problem(&refusal),
    }
    let resumed = request.resume.is_some();
    let (hosted, me) = (Arc::clone(from.hosted), from.me);
    let started = match off_runtime(move || hosted.start_child(me, request)).await {
        Ok(started) => started,
        Err(refusal) => return problem(&refusal),
    };
    let branch = started.branch.as_deref().unwrap_or("none");
    let verb = if resumed { "Resumed" } else { "Started" };
    let mut text = format!(
        "{verb} {name}.\nname: {name}\nbackend: {backend}\nfolder: {folder}\nbranch: {branch}",
        name = started.name,
        backend = started.backend,
        folder = started.folder,
    );
    if let Some(worktree) = &started.worktree {
        text.push_str(&format!("\nworktree: {worktree}"));
    }
    if let Some(name) = &started.remote_control {
        text.push_str(&format!("\nremote control: {name}"));
    }
    if let Some(backend) = &started.no_remote_control {
        text.push_str(&format!(
            "\nremote control: none. Your session runs with Remote Control and {backend} has none, so {name} runs without it.",
            name = started.name
        ));
    }
    let mut body = json!({
        "name": started.name,
        "backend": started.backend,
        "folder": started.folder,
        "branch": started.branch,
        "worktree": started.worktree,
        "remoteControl": started.remote_control,
        "remoteControlUnavailable": started.no_remote_control.is_some(),
    });
    if wait {
        // Only that child's news: the rest stays in the inbox for a wait.
        match from
            .wait(WaitFor::Any, vec![started.name.clone()], None)
            .await
        {
            Ok(waited) => {
                text.push_str("\n\n");
                text.push_str(&waited_text(&waited));
                if let (Some(body), Value::Object(news)) =
                    (body.as_object_mut(), waited_json(&waited))
                {
                    body.extend(news);
                }
            }
            Err(refusal) => {
                text.push_str(&format!(
                    "\n\nIt is running, but waiting on it failed: {refusal}"
                ));
            }
        }
    }
    answer(text, body)
}

/// `agents_start` with `standalone`: a session of the user's own.
async fn start_standalone(from: &Waiter<'_>, request: StartChild, wait: bool) -> CallToolResult {
    let not_its_own: Vec<&str> = [
        ("resume", request.resume.is_some()),
        ("wait", wait),
        ("outlive", request.outlive),
        ("can_start", request.can_start.is_some()),
    ]
    .iter()
    .filter(|(_, given)| *given)
    .map(|(key, _)| *key)
    .collect();
    if !not_its_own.is_empty() {
        return problem(&format!(
            "A standalone session is the user's own and not your agent, so give none of {} with it. Nothing was started.",
            not_its_own.join(", ")
        ));
    }
    let (hosted, me) = (Arc::clone(from.hosted), from.me);
    let started = match off_runtime(move || hosted.start_for_user(me, request)).await {
        Ok(started) => started,
        Err(refusal) => return problem(&refusal),
    };
    let session = started.session;
    from.hosted.tell_user(me, AgentDid::Started { session });
    let mut text = format!(
        "Started {name} as the user's own session, session number {session}. It is not your agent; tell it something with sessions_send.\nname: {name}\nbackend: {backend}\nfolder: {folder}\nbranch: {branch}",
        name = started.name,
        backend = started.backend,
        folder = started.folder,
        branch = started.branch.as_deref().unwrap_or("none"),
    );
    if let Some(worktree) = &started.worktree {
        text.push_str(&format!("\nworktree: {worktree}"));
    }
    answer(
        text,
        json!({
            "session": session,
            "name": started.name,
            "backend": started.backend,
            "folder": started.folder,
            "branch": started.branch,
            "worktree": started.worktree,
        }),
    )
}

/// `agents_rename`: one of the caller's children, by a new name.
async fn rename(hosted: Arc<Hosted>, me: SessionId, arguments: &JsonObject) -> CallToolResult {
    let Some(child) = text_argument(arguments, "child") else {
        return problem("Name the agent to rename: child.");
    };
    let Some(name) = text_argument(arguments, "name") else {
        return problem("Give its new name: name.");
    };
    match off_runtime(move || hosted.rename_child(me, &child, &name)).await {
        Ok((before, name)) => answer(
            format!("{before} is now {name}."),
            json!({ "before": before, "name": name }),
        ),
        Err(refusal) => problem(&refusal),
    }
}

/// `agents_wait`: the caller's unseen news, holding where its agent can.
async fn wait(from: &Waiter<'_>, arguments: &JsonObject) -> CallToolResult {
    let (wait_for, children) = match wait_request(arguments) {
        Ok(asked) => asked,
        Err(refusal) => return problem(&refusal),
    };
    match from.wait(wait_for, children, None).await {
        Ok(waited) => answer(waited_text(&waited), waited_json(&waited)),
        Err(refusal) => problem(&refusal),
    }
}

/// `agents_send`: text queued for one of `me`'s children and typed into it
/// as its next turn as soon as it can take it; with `wait`, then that child's
/// next news (once the text has been delivered, when it waited).
async fn send(from: &Waiter<'_>, arguments: &JsonObject) -> CallToolResult {
    let asked = send_request(arguments).and_then(|request| {
        let wait = flag(arguments, "wait")?.unwrap_or(false);
        Ok((request, wait))
    });
    let (request, wait) = match asked {
        Ok((Sending::Text(request), wait)) => (request, wait),
        Ok((_, true)) => {
            return problem(
                "wait goes with text: give it to wait for what the agent does with it.",
            );
        }
        Ok((Sending::Stop { child }, false)) => return stop_turn(from, child).await,
        Ok((Sending::Cancel { child, message }, false)) => {
            return take_back(from, child, message).await;
        }
        Err(refusal) => return problem(&refusal),
    };
    match from.hosted.send_to_child(from.me, request).await {
        Ok(sent) => {
            let (mut text, mut body) = sent_answer(&sent);
            if wait {
                // Only that child's news: the rest stays in the inbox for a
                // wait. A queued text is news only once it has been given.
                let wait_for = if sent.queued.is_some() {
                    WaitFor::AfterDelivery
                } else {
                    WaitFor::Any
                };
                match from
                    .wait(
                        wait_for,
                        vec![sent.name.clone()],
                        sent.queued.map(|queued| queued.id),
                    )
                    .await
                {
                    Ok(waited) => {
                        text.push_str("\n\n");
                        text.push_str(&waited_text(&waited));
                        if let (Some(body), Value::Object(news)) =
                            (body.as_object_mut(), waited_json(&waited))
                        {
                            body.extend(news);
                        }
                    }
                    Err(refusal) => {
                        let done = if sent.queued.is_some() {
                            "queued"
                        } else {
                            "sent"
                        };
                        text.push_str(&format!(
                            "\n\nIt was {done}, but waiting on it failed: {refusal}"
                        ));
                    }
                }
            }
            answer(text, body)
        }
        Err(refusal) => problem(&refusal),
    }
}

/// `agents_send` with `interrupt` and no text: the child's turn, stopped.
async fn stop_turn(from: &Waiter<'_>, child: String) -> CallToolResult {
    let (hosted, me) = (Arc::clone(from.hosted), from.me);
    match off_runtime(move || hosted.stop_childs_turn(me, &child)).await {
        Ok((name, stopped)) => {
            let text = if stopped {
                format!("Stopped {name}'s turn. It waits for what you send next.")
            } else {
                format!("{name} had no turn in progress, so nothing was stopped.")
            };
            answer(text, json!({ "child": name, "interrupted": stopped }))
        }
        Err(refusal) => problem(&refusal),
    }
}

/// `agents_send` with `cancel`: a message to the child, taken back.
async fn take_back(from: &Waiter<'_>, child: String, message: i64) -> CallToolResult {
    let (hosted, me) = (Arc::clone(from.hosted), from.me);
    match off_runtime(move || hosted.cancel_to_child(me, &child, message)).await {
        Ok((name, became)) => match became.said(message, &name) {
            Ok(said) => answer(said, json!({ "child": name, "cancelled": message })),
            Err(why) => problem(&why),
        },
        Err(refusal) => problem(&refusal),
    }
}

/// What a send answers before any wait: that the text was typed, or that it
/// waits in the child's queue and why.
fn sent_answer(sent: &ChildSent) -> (String, Value) {
    let name = &sent.name;
    let Some(queued) = sent.queued else {
        let how = if sent.interrupted {
            " after stopping its turn in progress"
        } else if sent.during_turn {
            " during its turn in progress"
        } else {
            ""
        };
        return (
            format!("Sent to {name}{how}."),
            json!({
                "sent": name,
                "interrupted": sent.interrupted,
                "during_turn": sent.during_turn,
            }),
        );
    };
    let ahead = match queued.ahead {
        0 => String::new(),
        1 => " behind 1 earlier message".to_owned(),
        n => format!(" behind {n} earlier messages"),
    };
    let how = if sent.interrupted {
        "its turn is stopped and it is given this"
    } else {
        "this is typed in as its next turn"
    };
    (
        format!(
            "Queued for {name}{ahead}, as message {}: {}. As soon as it can take it, {how}, and you hear delivered news then.",
            queued.id,
            queued.why.said(name)
        ),
        json!({
            "queued": name,
            "message": queued.id,
            "ahead": queued.ahead,
            "why": queued.why.word(),
            "interrupt": sent.interrupted,
        }),
    )
}

/// `agents_read`: the screen of one of `me`'s children, as plain text.
async fn read(hosted: Arc<Hosted>, me: SessionId, arguments: &JsonObject) -> CallToolResult {
    let request = match read_request(arguments) {
        Ok(request) => request,
        Err(refusal) => return problem(&refusal),
    };
    match off_runtime(move || hosted.read_child(me, &request)).await {
        Ok(read) => answer(read_text(&read), read_json(&read)),
        Err(refusal) => problem(&refusal),
    }
}

/// What the text block of a read is: the lines as they were, one to a line;
/// a sentence when there are none, so the block is never empty.
fn read_text(read: &ChildRead) -> String {
    if read.lines.is_empty() {
        return if read.ended {
            format!("{} printed nothing the host kept.", read.name)
        } else {
            format!("{} has nothing on its screen.", read.name)
        };
    }
    read.lines.join("\n")
}

fn read_json(read: &ChildRead) -> Value {
    json!({
        "name": read.name,
        "command": read.command,
        "ended": read.ended,
        "lines": read.lines,
    })
}

/// `agents_run`, and `floti agent run` from the caller's shell: a command the
/// caller runs for its user to watch, as a command child; with `wait`, then
/// its exit code and last lines once it exits.
async fn run(from: &Waiter<'_>, arguments: &JsonObject) -> CallToolResult {
    let asked = run_request(arguments).and_then(|request| {
        let wait = flag(arguments, "wait")?.unwrap_or(false);
        Ok((request, wait))
    });
    let (request, wait) = match asked {
        Ok(asked) => asked,
        Err(refusal) => return problem(&refusal),
    };
    let (hosted, me) = (Arc::clone(from.hosted), from.me);
    let started = match off_runtime(move || hosted.run_command_child(me, request)).await {
        Ok(started) => started,
        Err(refusal) => return problem(&refusal),
    };
    let mut text = format!(
        "Started {name}.\nname: {name}\ncommand: {command}\nfolder: {folder}",
        name = started.name,
        command = started.command,
        folder = started.folder,
    );
    let mut body = json!({
        "name": started.name,
        "command": started.command,
        "folder": started.folder,
    });
    if wait {
        // Only that command's news: the rest stays in the inbox for a wait.
        // `floti agent run --wait` always holds, since the shell command is
        // what waits; the agent's own call holds only where it can, as a
        // start that waits does.
        let children = vec![started.name.clone()];
        let waited = if from.shell {
            from.wait_as(from.held(), WaitFor::Any, children, None)
                .await
        } else {
            from.wait(WaitFor::Any, children, None).await
        };
        match waited {
            Ok(waited) => {
                text.push_str("\n\n");
                text.push_str(&waited_text(&waited));
                if let (Some(body), Value::Object(news)) =
                    (body.as_object_mut(), waited_json(&waited))
                {
                    body.extend(news);
                }
            }
            Err(refusal) => {
                text.push_str(&format!(
                    "\n\nIt is running, but waiting on it failed: {refusal}"
                ));
            }
        }
    }
    answer(text, body)
}

/// `agents_report`: the caller, a child, tells its parent where it is.
async fn report(hosted: Arc<Hosted>, me: SessionId, arguments: &JsonObject) -> CallToolResult {
    let (state, text) = match report_request(arguments) {
        Ok(told) => told,
        Err(refusal) => return problem(&refusal),
    };
    let reported = state.clone();
    match off_runtime(move || hosted.child_reported(me, &state, &text)).await {
        Ok(()) => answer(
            format!("Reported {reported} to the agent that started you."),
            json!({ "reported": reported }),
        ),
        Err(refusal) => problem(&refusal),
    }
}

/// `agents_list`: `me`'s running children and what is left of its limits.
async fn list(hosted: Arc<Hosted>, me: SessionId) -> CallToolResult {
    match off_runtime(move || hosted.list_children(me)).await {
        Ok(listed) => {
            let text = listing_text(&listed);
            answer(text, listing_json(&listed))
        }
        Err(refusal) => problem(&refusal),
    }
}

/// `agents_available`: the agents there are now, and the files that are not
/// agents.
async fn agents(hosted: Arc<Hosted>, me: SessionId) -> CallToolResult {
    match off_runtime(move || hosted.available_agents(me)).await {
        Ok(listed) => {
            let text = available_text(&listed);
            answer(text, available_json(&listed))
        }
        Err(refusal) => problem(&refusal),
    }
}

/// `agents_stop`: one of `me`'s children, and the agents it started; with
/// `keep`, the child stays as a stopped row under `me`.
async fn stop(hosted: Arc<Hosted>, me: SessionId, arguments: &JsonObject) -> CallToolResult {
    let Some(child) = text_argument(arguments, "child") else {
        return problem("Name the agent to stop, as agents_start answered it: child.");
    };
    let keep = match flag(arguments, "keep") {
        Ok(keep) => keep.unwrap_or(false),
        Err(refusal) => return problem(&refusal),
    };
    match off_runtime(move || hosted.stop_child(me, &child, keep)).await {
        Ok(stopped) => stopped_answer(&stopped),
        Err(refusal) => problem(&refusal),
    }
}

fn stopped_answer(stopped: &ChildStopped) -> CallToolResult {
    let mut text = format!("Stopped {}.", stopped.name);
    if !stopped.also.is_empty() {
        text.push_str(&format!(
            " Its agents ended with it: {}.",
            stopped.also.join(", ")
        ));
    }
    if stopped.kept {
        text.push_str(&format!(
            " {} is kept: it has left the user's window, and you can resume it by name.",
            stopped.name
        ));
    } else {
        text.push_str(" It has left the user's window. You can still resume it.");
    }
    answer(
        text,
        json!({ "stopped": stopped.name, "also": stopped.also, "kept": stopped.kept }),
    )
}

/// What `agents_start` was asked for. A text argument of the wrong kind is a
/// refusal naming it; an argument the schema does not declare is ignored.
fn start_request(arguments: &JsonObject) -> Result<StartChild, String> {
    let task = text_argument(arguments, "task")
        .ok_or_else(|| "Give the agent its task: task is what it is to do.".to_owned())?;
    for key in [
        "agent", "role", "backend", "folder", "profile", "name", "worktree", "resume", "model",
        "effort",
    ] {
        if !matches!(
            arguments.get(key),
            None | Some(Value::Null | Value::String(_))
        ) {
            return Err(format!("{key} is text."));
        }
    }
    Ok(StartChild {
        task,
        agent: text_argument(arguments, "agent"),
        // What `agent` was called before agents were called agents; the
        // schema no longer says it, and a session launched before still may.
        role: text_argument(arguments, "role"),
        backend: text_argument(arguments, "backend"),
        folder: text_argument(arguments, "folder"),
        profile: text_argument(arguments, "profile"),
        name: text_argument(arguments, "name"),
        worktree: text_argument(arguments, "worktree"),
        outlive: flag(arguments, "outlive")?.unwrap_or(false),
        can_start: flag(arguments, "can_start")?,
        resume: text_argument(arguments, "resume"),
        model: text_argument(arguments, "model"),
        effort: text_argument(arguments, "effort"),
    })
}

/// What `agents_send` was asked to do with a child.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Sending {
    /// Give it a turn.
    Text(SendChild),
    /// Stop its turn in progress and say nothing.
    Stop { child: String },
    /// Take back a message that waits for it.
    Cancel { child: String, message: i64 },
}

/// What `agents_send` was asked: the child, and its text, whether to
/// interrupt, or the message to take back.
fn send_request(arguments: &JsonObject) -> Result<Sending, String> {
    let child = text_argument(arguments, "child").ok_or_else(|| {
        "Name the agent to send to, as agents_start answered it: child.".to_owned()
    })?;
    let text = text_argument(arguments, "text");
    let interrupt = flag(arguments, "interrupt")?.unwrap_or(false);
    let now = flag(arguments, "now")?.unwrap_or(false);
    if now && interrupt {
        return Err(
            "Give interrupt or now, not both: interrupt stops the turn that now gives the text to. Nothing was done."
                .to_owned(),
        );
    }
    if now && text.is_none() {
        return Err("now goes with text. Nothing was done.".to_owned());
    }
    if let Some(message) = arguments.get("cancel").filter(|given| !given.is_null()) {
        let message = message.as_i64().ok_or_else(|| {
            "cancel is the number of a message, as the send that queued it answered.".to_owned()
        })?;
        if text.is_some() || interrupt {
            return Err(
                "Give cancel alone, without text or interrupt. Nothing was done.".to_owned(),
            );
        }
        return Ok(Sending::Cancel { child, message });
    }
    match text {
        Some(text) => Ok(Sending::Text(SendChild {
            child,
            text,
            interrupt,
            now,
        })),
        None if interrupt => Ok(Sending::Stop { child }),
        None => Err("Give the text to send: text is the agent's next turn.".to_owned()),
    }
}

/// What `agents_read` was asked: the child, and how many lines above its
/// screen at most. More than the host reads is read as the most it does.
fn read_request(arguments: &JsonObject) -> Result<ReadChild, String> {
    let child = text_argument(arguments, "child")
        .ok_or_else(|| "Name the agent to read, as agents_start answered it: child.".to_owned())?;
    let lines = match arguments.get("lines") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .map(|count| usize::try_from(count).unwrap_or(usize::MAX))
                .ok_or_else(|| {
                    "lines is a whole number of lines above the screen, from 0 to 200.".to_owned()
                })?,
        ),
    };
    Ok(ReadChild { child, lines })
}

/// What `agents_run` was asked: the command's words, and a name.
fn run_request(arguments: &JsonObject) -> Result<RunCommand, String> {
    let words = match arguments.get("command") {
        Some(Value::Array(words)) => words
            .iter()
            .map(|word| word.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| "command is a list of words, each text.".to_owned())?,
        _ => return Err("Give the command to run: command is a list of words.".to_owned()),
    };
    if !matches!(
        arguments.get("name"),
        None | Some(Value::Null | Value::String(_))
    ) {
        return Err("name is text.".to_owned());
    }
    Ok(RunCommand {
        words,
        name: text_argument(arguments, "name"),
    })
}

/// A true-or-false argument; none when it is left out.
fn flag(arguments: &JsonObject, key: &str) -> Result<Option<bool>, String> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(format!("{key} is true or false.")),
    }
}

/// What `agents_wait` was asked: what to wait for and which children, none
/// for all of them. A name given alone is the same as a list of one.
fn wait_request(arguments: &JsonObject) -> Result<(WaitFor, Vec<String>), String> {
    let wait_for = match arguments.get("for") {
        None | Some(Value::Null) => WaitFor::Any,
        Some(Value::String(word)) => match word.trim().to_ascii_lowercase().as_str() {
            "any" => WaitFor::Any,
            "all" => WaitFor::All,
            _ => return Err("for is any or all.".to_owned()),
        },
        Some(_) => return Err("for is any or all.".to_owned()),
    };
    let names = match arguments.get("children") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(name)) => vec![name.clone()],
        Some(Value::Array(names)) => names
            .iter()
            .map(|name| {
                name.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "children is a list of names.".to_owned())
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("children is a list of names.".to_owned()),
    };
    let children = names
        .into_iter()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect();
    Ok((wait_for, children))
}

/// What `agents_report` was told: its state, and its text if it is not too
/// long to be one. The refusal says what to do instead.
fn report_request(arguments: &JsonObject) -> Result<(String, String), String> {
    let state = match arguments.get("state").and_then(Value::as_str) {
        Some(word) => match word.trim().to_ascii_lowercase().as_str() {
            state @ ("done" | "stuck" | "note") => state.to_owned(),
            _ => return Err("state is done, stuck or note.".to_owned()),
        },
        None => return Err("Say how you are reporting: state is done, stuck or note.".to_owned()),
    };
    let text = text_argument(arguments, "text").ok_or_else(|| {
        "Say what you are reporting: text is what to tell the agent that started you.".to_owned()
    })?;
    let length = text.chars().count();
    if length > MAX_REPORT_CHARS {
        return Err(format!(
            "That report is {length} characters and a report is at most {MAX_REPORT_CHARS}. Put the longer answer in a file and report its path."
        ));
    }
    Ok((state, text))
}

/// A non-blank text argument, trimmed.
fn text_argument(arguments: &JsonObject, key: &str) -> Option<String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn listing_text(listed: &ChildrenListed) -> String {
    let mut out = String::new();
    if listed.children.is_empty() {
        out.push_str("You have no running children.\n");
    } else {
        for child in &listed.children {
            out.push_str(&child_text(child));
            out.push('\n');
        }
    }
    let limits = &listed.limits;
    out.push_str(&format!(
        "Limits left: {} of {} agents running at once, {} of {} starts, {} of {} on this host, {} of {} command children running at once.",
        limits.children_left,
        limits.children_per_parent,
        limits.starts_left,
        limits.starts_per_parent,
        limits.host_left,
        limits.sessions_per_host,
        limits.commands_left,
        limits.commands_per_parent,
    ));
    if let Some(reason) = &limits.cannot_start {
        out.push_str(&format!(" {reason}"));
    }
    out
}

fn child_text(child: &ChildEntry) -> String {
    let branch = child.branch.as_deref().unwrap_or("none");
    // A command child shows its command where any other child shows its
    // agent.
    let kind = match &child.command {
        Some(command) => format!("command {command}"),
        None => format!("agent {}", child.agent.as_deref().unwrap_or("none")),
    };
    let mut line = format!(
        "{name}  {kind}  {backend}  {state} since {since}  {folder}  branch {branch}",
        name = child.name,
        backend = child.backend,
        state = child.state,
        since = child.since,
        folder = child.folder,
    );
    if child.worktree {
        line.push_str("  works in a worktree");
    }
    if child.outlive {
        line.push_str("  outlives you");
    }
    if child.can_start {
        line.push_str("  may start agents");
    }
    line
}

fn listing_json(listed: &ChildrenListed) -> Value {
    let limits = &listed.limits;
    json!({
        "children": listed.children.iter().map(|child| json!({
            "name": child.name,
            "agent": child.agent,
            "command": child.command,
            "worktree": child.worktree,
            "backend": child.backend,
            "state": child.state,
            "since": child.since,
            "folder": child.folder,
            "branch": child.branch,
            "outlive": child.outlive,
            "canStart": child.can_start,
        })).collect::<Vec<_>>(),
        "limits": {
            "childrenPerParent": limits.children_per_parent,
            "childrenLeft": limits.children_left,
            "startsPerParent": limits.starts_per_parent,
            "startsLeft": limits.starts_left,
            "sessionsPerHost": limits.sessions_per_host,
            "hostLeft": limits.host_left,
            "commandsPerParent": limits.commands_per_parent,
            "commandsLeft": limits.commands_left,
            "depth": limits.depth,
            "cannotStart": limits.cannot_start,
        },
    })
}

fn available_text(listed: &AgentsAvailable) -> String {
    let mut out = String::new();
    for agent in &listed.agents {
        out.push_str(&agent_text(agent));
        out.push('\n');
    }
    if let Some(local) = &listed.local_models {
        out.push_str(&format!(
            "This computer's models, for `model`, on {}:\n",
            local.backends.join(" or ")
        ));
        for (model, name) in &local.models {
            out.push_str(&format!("{model}: {name}\n"));
        }
    }
    if !listed.bad.is_empty() {
        out.push_str("Agent files that cannot be used:\n");
        for bad in &listed.bad {
            out.push_str(&format!("{}: {}\n", bad.file, bad.problem));
        }
    }
    out.trim_end().to_owned()
}

fn agent_text(agent: &AgentEntry) -> String {
    let yes_no = |flag: bool| if flag { "yes" } else { "no" };
    let backends = if agent.backends.is_empty() {
        "none that can run here now".to_owned()
    } else {
        agent
            .backends
            .iter()
            .map(|backend| {
                let unknown = agent
                    .states
                    .iter()
                    .any(|each| &each.backend == backend && each.state == Availability::Unknown);
                if unknown {
                    format!("{backend} (sign-in could not be told)")
                } else {
                    backend.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut text = format!(
        "{name}  worktree {worktree}  may start agents {can_start}  runs on {backends}",
        name = agent.name,
        worktree = yes_no(agent.worktree),
        can_start = yes_no(agent.can_start),
    );
    if !agent.description.is_empty() {
        text.push_str(&format!("\n  {}", agent.description));
    }
    for reason in agent.states.iter().filter_map(|each| each.reason.as_ref()) {
        text.push_str(&format!("\n  Cannot run here now: {reason}."));
    }
    for line in &agent.unused_lines {
        text.push_str(&format!("\n  {}", unused_line_text(&agent.name, line)));
    }
    text
}

/// The sentence naming a line of an agent's file that Floti no longer uses.
fn unused_line_text(agent: &str, line: &str) -> String {
    format!("The {line} line in {agent}.md is no longer used and is ignored; it can be deleted.")
}

fn available_json(listed: &AgentsAvailable) -> Value {
    json!({
        "agents": listed.agents.iter().map(|agent| json!({
            "name": agent.name,
            "description": agent.description,
            "worktree": agent.worktree,
            "canStart": agent.can_start,
            "backends": agent.backends,
            "states": agent.states.iter().map(|each| json!({
                "backend": each.backend,
                "state": each.state.word(),
                "reason": each.reason,
            })).collect::<Vec<_>>(),
            "unusedLines": agent.unused_lines.iter().map(|line| json!({
                "line": line,
                "text": unused_line_text(&agent.name, line),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "localModels": listed.local_models.as_ref().map(|local| json!({
            "backends": local.backends,
            "models": local.models.iter().map(|(model, name)| json!({
                "model": model,
                "name": name,
            })).collect::<Vec<_>>(),
        })),
        "bad": listed.bad.iter().map(|bad| json!({
            "file": bad.file,
            "problem": bad.problem,
        })).collect::<Vec<_>>(),
    })
}

/// What a wait answers, as a model reads it: each item of news on its own
/// line, then who is still working and why the wait ended early, if it did.
fn waited_text(waited: &Waited) -> String {
    let mut lines: Vec<String> = waited.news.iter().map(|news| news.line()).collect();
    if lines.is_empty() {
        lines.push(
            match waited.end {
                WaitEnd::CallerEnded => "Your session has ended.",
                _ if waited.working.is_empty() => {
                    "Nothing new, and none of those agents is working."
                }
                // A wait that does not hold says when to ask again.
                WaitEnd::NothingNew => "Nothing new yet. Wait again after your next piece of work.",
                _ => "Nothing new yet.",
            }
            .to_owned(),
        );
    }
    if !waited.working.is_empty() {
        lines.push(format!("Still working: {}.", waited.working.join(", ")));
    }
    if waited.end == WaitEnd::TakenBack {
        lines.push("You took the message back, so there is nothing to wait for.".to_owned());
    }
    if waited.end == WaitEnd::MessageWaits {
        lines.push(
            "A message waits for your turn to end. End your turn to be given it, and wait again after."
                .to_owned(),
        );
    }
    if waited.end == WaitEnd::Typed {
        lines.push(
            "Someone typed into your terminal, so this wait ended early. Wait again when you are ready."
                .to_owned(),
        );
    }
    lines.join("\n")
}

/// The same, for `floti agent wait --json` to print.
fn waited_json(waited: &Waited) -> Value {
    let ended = match waited.end {
        WaitEnd::News => "news",
        WaitEnd::Idle => "idle",
        WaitEnd::NothingNew => "nothingNew",
        WaitEnd::Typed => "typed",
        WaitEnd::MessageWaits => "messageWaits",
        WaitEnd::TakenBack => "takenBack",
        WaitEnd::CallerEnded => "callerEnded",
    };
    json!({
        "news": waited.news.iter().map(|news| news.json()).collect::<Vec<_>>(),
        "working": waited.working,
        "ended": ended,
    })
}

/// A success: the text, then the same answer as JSON.
fn answer(text: String, json: Value) -> CallToolResult {
    CallToolResult::success(vec![
        ContentBlock::text(text),
        ContentBlock::text(json.to_string()),
    ])
}

/// A refusal the model can read.
fn problem(message: &str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.to_owned())])
}

/// What a test of a launch checks about the `floti agent` commands it allows.
#[cfg(test)]
pub(crate) mod allowances {
    use super::*;
    use crate::agent::AgentToolServer;

    /// The family as a launch is given it: its tools and commands as the host
    /// grants them.
    pub(crate) fn launch_server() -> AgentToolServer {
        let family = FlotiAgents::new();
        AgentToolServer {
            name: family.name().to_owned(),
            description: String::new(),
            url: format!("http://127.0.0.1:41000{}", family.route()),
            token: "secret-token".to_owned(),
            allowed_tools: family.allowed_tools_in(GrantScope::default()),
            allowed_commands: family.allowed_commands(),
        }
    }

    /// The arguments of a launch that allow more of `floti agent` than the
    /// subcommands named on their own: a wildcard over the subcommands or
    /// over the family's tools.
    pub(crate) fn too_broad(args: &[String]) -> Vec<String> {
        const BROAD: &[&str] = &[
            "floti agent:*",
            "floti agent *",
            "floti:*",
            "floti *",
            "floti-agents.*",
            "mcp__floti-agents__*",
        ];
        args.iter()
            .filter(|arg| {
                let arg = arg.to_ascii_lowercase();
                BROAD.iter().any(|broad| arg.contains(broad))
                    || arg == "mcp__floti-agents"
                    || arg == "floti-agents"
            })
            .cloned()
            .collect()
    }

    /// The arguments that follow `flag`, up to the next argument that
    /// begins with `--`.
    pub(crate) fn values_after(args: &[String], flag: &str) -> Vec<String> {
        args.iter()
            .skip_while(|arg| *arg != flag)
            .skip(1)
            .take_while(|arg| !arg.starts_with("--"))
            .cloned()
            .collect()
    }

    /// The argument after each occurrence of `flag`.
    pub(crate) fn each_value_of(args: &[String], flag: &str) -> Vec<String> {
        args.windows(2)
            .filter(|pair| pair[0] == flag)
            .map(|pair| pair[1].clone())
            .collect()
    }

    #[test]
    fn the_check_names_an_argument_that_allows_a_wildcard_and_passes_the_seven_commands() {
        let owned = |words: &[&str]| -> Vec<String> {
            words.iter().map(|word| (*word).to_owned()).collect()
        };
        for broad in [
            "Bash(floti agent:*)",
            "Bash(floti:*)",
            "mcp__floti-agents__*",
            "mcp__floti-agents",
            "floti-agents.*",
        ] {
            assert_eq!(too_broad(&owned(&[broad])), [broad], "{broad}");
        }
        let fine = owned(&[
            "Bash(floti agent start:*)",
            "Bash(floti agent send:*)",
            "Bash(floti agent wait:*)",
            "Bash(floti agent read:*)",
            "Bash(floti agent stop:*)",
            "Bash(floti agent run:*)",
            "Bash(floti agent rename:*)",
            "mcp__floti-agents__agents_send",
            "mcp__floti-agents__agents_run",
            "floti agent send",
            "floti agent run",
            "floti-agents.agents_send",
        ]);
        assert_eq!(too_broad(&fine), Vec::<String>::new());
        assert_eq!(
            values_after(&owned(&["--a", "x", "y", "--b", "z"]), "--a"),
            ["x", "y"]
        );
        assert_eq!(
            each_value_of(&owned(&["--a", "x", "--b", "z", "--a", "y"]), "--a"),
            ["x", "y"]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_definitions::BadDefinition;
    use crate::server::hosted::{BackendState, EventKind, Facts, LocalModelsAvailable, News};

    fn arguments(value: Value) -> JsonObject {
        value.as_object().expect("an object").clone()
    }

    #[test]
    fn the_table_names_the_ten_tools_and_the_route() {
        let family = FlotiAgents::new();
        assert_eq!(family.name(), "floti-agents");
        assert_eq!(family.route(), "/mcp/agents");
        let names: Vec<String> = family
            .tools()
            .into_iter()
            .map(|tool| tool.name.to_string())
            .collect();
        assert_eq!(
            names,
            [
                "agents_start",
                "agents_send",
                "agents_read",
                "agents_list",
                "agents_stop",
                "agents_available",
                "agents_wait",
                "agents_run",
                "agents_rename",
                "agents_report"
            ]
        );
        assert_eq!(family.allowed_tools(), names);
        // Each command on its own: never `floti agent` as a prefix.
        assert_eq!(
            family.allowed_commands(),
            [
                "floti agent start",
                "floti agent send",
                "floti agent wait",
                "floti agent read",
                "floti agent stop",
                "floti agent run",
                "floti agent rename"
            ]
        );
        assert!(!family.is_on());
        family.switch(true);
        assert!(family.is_on());
    }

    #[test]
    fn each_rule_about_one_tool_is_in_that_tools_description() {
        for (name, rule) in [
            (AGENTS_LIST, "call agents_wait; never poll this in a loop"),
            (AGENTS_WAIT, "loses nothing: call it again"),
            (AGENTS_WAIT, "`floti agent wait --background`"),
            (AGENTS_STOP, "pass keep only then"),
            (AGENTS_REPORT, "reaches only the agent that started you"),
        ] {
            let tool = TABLE.tools.iter().find(|tool| tool.name == name);
            let said = &tool.expect("the tool").description;
            assert!(said.contains(rule), "{name}: {rule} in {said}");
        }
    }

    #[test]
    fn a_run_waits_for_news_only_when_asked_to_as_a_start_does() {
        for name in ["agents_start", "agents_send", "agents_run"] {
            assert!(is_wait(name, &arguments(json!({ "wait": true }))), "{name}");
            assert!(
                !is_wait(name, &arguments(json!({ "wait": false }))),
                "{name}"
            );
            assert!(!is_wait(name, &arguments(json!({}))), "{name}");
        }
        // From the shell, `floti agent run --wait` holds whatever the agent
        // can do: the command is what waits.
        let family = FlotiAgents::new();
        let shell = Caller {
            grant: crate::agent_tools::GrantId::for_tests(1),
            session: None,
            shell: true,
        };
        assert!(family.holds(shell, "agents_run", &arguments(json!({ "wait": true }))));
        assert!(!family.holds(shell, "agents_run", &arguments(json!({}))));
    }

    #[test]
    fn a_launch_of_a_child_is_allowed_agents_report_and_any_other_launch_is_not() {
        let family = FlotiAgents::new();
        let child = family.allowed_tools_in(GrantScope {
            reports_to_parent: true,
            direct: false,
        });
        let plain = family.allowed_tools_in(GrantScope::default());
        assert!(child.iter().any(|name| name == "agents_report"));
        assert!(!plain.iter().any(|name| name == "agents_report"));
        for name in [
            "agents_start",
            "agents_send",
            "agents_read",
            "agents_wait",
            "agents_list",
            "agents_stop",
            "agents_run",
        ] {
            assert!(plain.iter().any(|tool| tool == name), "{name}");
            assert!(child.iter().any(|tool| tool == name), "{name}");
        }
    }

    #[test]
    fn a_read_needs_a_child_and_takes_a_whole_number_of_lines_above_the_screen() {
        assert_eq!(
            read_request(&arguments(json!({ "child": " worker " }))),
            Ok(ReadChild {
                child: "worker".to_owned(),
                lines: None,
            })
        );
        // The host reads no more than 200, whatever is asked: 5000 is read as
        // 200 where the lines are read.
        for (given, lines) in [(json!(0), 0), (json!(120), 120), (json!(5000), 5000)] {
            assert_eq!(
                read_request(&arguments(json!({ "child": "worker", "lines": given })))
                    .map(|read| read.lines),
                Ok(Some(lines))
            );
        }
        assert_eq!(
            read_request(&arguments(json!({ "child": "worker", "lines": null })))
                .map(|read| read.lines),
            Ok(None)
        );
        for bad in [
            json!({}),
            json!({ "child": " " }),
            json!({ "child": "worker", "lines": -1 }),
            json!({ "child": "worker", "lines": 1.5 }),
            json!({ "child": "worker", "lines": "many" }),
            json!({ "child": "worker", "lines": true }),
        ] {
            assert!(read_request(&arguments(bad.clone())).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_read_answers_with_the_lines_as_they_are_or_a_sentence_when_there_are_none() {
        let read = |lines: &[&str], ended: bool| ChildRead {
            name: "tests".to_owned(),
            command: true,
            ended,
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
        };
        assert_eq!(
            read_text(&read(&["one", "", "  three"], false)),
            "one\n\n  three"
        );
        assert!(read_text(&read(&[], false)).contains("nothing on its screen"));
        assert!(read_text(&read(&[], true)).contains("printed nothing"));
        assert_eq!(
            read_json(&read(&["one"], true)),
            json!({ "name": "tests", "command": true, "ended": true, "lines": ["one"] })
        );
    }

    #[test]
    fn a_send_needs_a_child_and_a_text_and_interrupts_only_when_told_to() {
        assert_eq!(
            send_request(&arguments(
                json!({ "child": " worker ", "text": " line one\nline two " })
            )),
            Ok(Sending::Text(SendChild {
                child: "worker".to_owned(),
                text: "line one\nline two".to_owned(),
                interrupt: false,
                now: false,
            }))
        );
        assert_eq!(
            send_request(&arguments(
                json!({ "child": "worker", "text": "x", "interrupt": true })
            )),
            Ok(Sending::Text(SendChild {
                child: "worker".to_owned(),
                text: "x".to_owned(),
                interrupt: true,
                now: false,
            }))
        );
        assert_eq!(
            send_request(&arguments(
                json!({ "child": "worker", "text": "x", "now": true })
            )),
            Ok(Sending::Text(SendChild {
                child: "worker".to_owned(),
                text: "x".to_owned(),
                interrupt: false,
                now: true,
            }))
        );
        let child = "worker".to_owned();
        assert_eq!(
            send_request(&arguments(json!({ "child": "worker", "interrupt": true }))),
            Ok(Sending::Stop {
                child: child.clone()
            })
        );
        assert_eq!(
            send_request(&arguments(json!({ "child": "worker", "cancel": 31 }))),
            Ok(Sending::Cancel { child, message: 31 })
        );
        for bad in [
            json!({ "text": "x" }),
            json!({ "child": "worker" }),
            json!({ "child": " ", "text": "x" }),
            json!({ "child": "worker", "text": "  " }),
            json!({ "child": "worker", "text": "x", "interrupt": "yes" }),
            json!({ "child": "worker", "text": "x", "now": "yes" }),
            json!({ "child": "worker", "text": "x", "now": true, "interrupt": true }),
            json!({ "child": "worker", "now": true }),
            json!({ "child": "worker", "now": true, "cancel": 31 }),
            json!({ "child": "worker", "text": "x", "cancel": 31 }),
            json!({ "child": "worker", "interrupt": true, "cancel": 31 }),
            json!({ "child": "worker", "cancel": "the last" }),
        ] {
            assert!(send_request(&arguments(bad.clone())).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_wait_is_for_any_unless_it_says_all_and_names_children_as_a_list_or_one_name() {
        assert_eq!(
            wait_request(&arguments(json!({}))),
            Ok((WaitFor::Any, vec![]))
        );
        assert_eq!(
            wait_request(&arguments(
                json!({ "for": "ALL", "children": [" a ", "b", " "] })
            )),
            Ok((WaitFor::All, vec!["a".to_owned(), "b".to_owned()]))
        );
        assert_eq!(
            wait_request(&arguments(json!({ "for": null, "children": "solo" }))),
            Ok((WaitFor::Any, vec!["solo".to_owned()]))
        );
        for bad in [
            json!({ "for": "some" }),
            json!({ "for": 3 }),
            json!({ "children": 3 }),
            json!({ "children": ["a", 3] }),
        ] {
            assert!(wait_request(&arguments(bad.clone())).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_report_is_done_stuck_or_note_with_text_of_at_most_4000_characters() {
        assert_eq!(
            report_request(&arguments(
                json!({ "state": " Done ", "text": " all fixed " })
            )),
            Ok(("done".to_owned(), "all fixed".to_owned()))
        );
        for state in ["done", "stuck", "note"] {
            assert!(report_request(&arguments(json!({ "state": state, "text": "x" }))).is_ok());
        }
        assert!(
            report_request(&arguments(json!({ "state": "finished", "text": "x" })))
                .unwrap_err()
                .contains("done, stuck or note")
        );
        assert!(report_request(&arguments(json!({ "text": "x" }))).is_err());
        assert!(report_request(&arguments(json!({ "state": "done", "text": "  " }))).is_err());
        assert!(report_request(&arguments(json!({ "state": "done" }))).is_err());

        // Exactly the cap is a report; one more is refused with the reason and
        // what to do instead. Characters are counted, not bytes.
        let at_cap = "é".repeat(MAX_REPORT_CHARS);
        assert!(report_request(&arguments(json!({ "state": "done", "text": at_cap }))).is_ok());
        let over = "x".repeat(MAX_REPORT_CHARS + 1);
        let refusal =
            report_request(&arguments(json!({ "state": "done", "text": over }))).unwrap_err();
        assert!(refusal.contains("4001"), "{refusal}");
        assert!(refusal.contains("at most 4000"), "{refusal}");
        assert!(refusal.contains("file"), "{refusal}");
    }

    fn news(child: &str, event: EventKind, state: Option<&str>) -> News {
        News {
            id: 1,
            child: child.to_owned(),
            event,
            facts: Facts {
                state: state.map(str::to_owned),
                detail: Some("all fixed".to_owned()),
                exit_code: None,
            },
            at: "2026-11-06T10:00:00.000Z".to_owned(),
        }
    }

    #[test]
    fn a_wait_answers_with_each_item_on_a_line_who_is_still_working_and_why_it_ended() {
        let waited = Waited {
            news: vec![
                news("reviewer", EventKind::Report, Some("done")),
                news("worker", EventKind::TurnEnded, None),
            ],
            working: vec!["scout".to_owned()],
            end: WaitEnd::News,
        };
        assert_eq!(
            waited_text(&waited),
            "reviewer reported done: all fixed\nworker ended its turn without reporting.\nStill working: scout."
        );
        let body = waited_json(&waited);
        assert_eq!(body["ended"], "news");
        assert_eq!(body["working"], json!(["scout"]));
        assert_eq!(body["news"][0]["child"], "reviewer");
        assert_eq!(body["news"][0]["event"], "report");
        assert_eq!(body["news"][1]["event"], "turn_ended");

        let nothing = Waited {
            news: vec![],
            working: vec!["scout".to_owned()],
            end: WaitEnd::NothingNew,
        };
        assert_eq!(
            waited_text(&nothing),
            "Nothing new yet. Wait again after your next piece of work.\nStill working: scout."
        );
        let idle = Waited {
            news: vec![],
            working: vec![],
            end: WaitEnd::Idle,
        };
        assert_eq!(
            waited_text(&idle),
            "Nothing new, and none of those agents is working."
        );
        let typed = Waited {
            news: vec![],
            working: vec!["scout".to_owned()],
            end: WaitEnd::Typed,
        };
        assert!(waited_text(&typed).contains("typed into your terminal"));
        assert_eq!(waited_json(&typed)["ended"], "typed");
        let message = Waited {
            end: WaitEnd::MessageWaits,
            ..typed
        };
        assert!(waited_text(&message).contains("End your turn to be given it"));
        assert_eq!(waited_json(&message)["ended"], "messageWaits");
    }

    #[test]
    fn a_start_needs_a_task_and_reads_each_choice_it_is_given() {
        assert!(start_request(&arguments(json!({}))).is_err());
        assert!(start_request(&arguments(json!({ "task": "  " }))).is_err());
        let request = start_request(&arguments(json!({
            "task": " review it ",
            "agent": "reviewer",
            "backend": "other-agent",
            "folder": "src",
            "profile": "Acme",
            "name": "r",
            "outlive": true,
            "can_start": false,
            "session": 3,
        })))
        .expect("a request");
        assert_eq!(request.task, "review it");
        assert_eq!(request.agent.as_deref(), Some("reviewer"));
        assert_eq!(request.backend.as_deref(), Some("other-agent"));
        assert_eq!(request.folder.as_deref(), Some("src"));
        assert_eq!(request.profile.as_deref(), Some("Acme"));
        assert_eq!(request.name.as_deref(), Some("r"));
        assert!(request.outlive);
        assert_eq!(request.can_start, Some(false));
    }

    #[test]
    fn a_start_reads_wait_as_true_or_false_and_refuses_anything_else() {
        assert_eq!(
            flag(&arguments(json!({ "wait": true })), "wait"),
            Ok(Some(true))
        );
        assert_eq!(flag(&arguments(json!({})), "wait"), Ok(None));
        assert!(flag(&arguments(json!({ "wait": "yes" })), "wait").is_err());
    }

    fn listed_agents() -> AgentsAvailable {
        AgentsAvailable {
            agents: vec![
                AgentEntry {
                    name: "agent".into(),
                    description: String::new(),
                    worktree: false,
                    can_start: false,
                    backends: vec!["claude-code".into(), "other-agent".into()],
                    states: vec![
                        BackendState {
                            backend: "claude-code".into(),
                            state: Availability::Ready,
                            reason: None,
                        },
                        BackendState {
                            backend: "codex".into(),
                            state: Availability::SignedOut,
                            reason: Some(
                                "Codex is not signed in on this host (run codex login there to sign in)"
                                    .into(),
                            ),
                        },
                        BackendState {
                            backend: "other-agent".into(),
                            state: Availability::Unknown,
                            reason: None,
                        },
                    ],
                    unused_lines: vec![],
                },
                AgentEntry {
                    name: "scout".into(),
                    description: "Looks around.".into(),
                    worktree: true,
                    can_start: true,
                    backends: vec![],
                    states: vec![BackendState {
                        backend: "claude-code".into(),
                        state: Availability::Missing,
                        reason: Some("Claude Code is not installed on this host".into()),
                    }],
                    unused_lines: vec!["class".into()],
                },
            ],
            local_models: None,
            bad: vec![BadDefinition::new(
                "typo.md",
                vec![crate::agent_definitions::DefinitionProblem::whole(
                    "the key disalowed_tools is not an agent field",
                )],
            )],
        }
    }

    #[test]
    fn the_agents_answer_names_each_agent_what_it_is_and_the_backends_that_can_run_it() {
        let text = available_text(&listed_agents());
        assert_eq!(
            text,
            "agent  worktree no  may start agents no  runs on claude-code, other-agent (sign-in could not be told)\n  \
             Cannot run here now: Codex is not signed in on this host (run codex login there to sign in).\n\
             scout  worktree yes  may start agents yes  runs on none that can run here now\n  Looks around.\n  \
             Cannot run here now: Claude Code is not installed on this host.\n  \
             The class line in scout.md is no longer used and is ignored; it can be deleted.\n\
             Agent files that cannot be used:\n\
             typo.md: the key disalowed_tools is not an agent field"
        );
        assert_eq!(
            available_json(&listed_agents()),
            json!({
                "agents": [
                    {
                        "name": "agent",
                        "description": "",
                        "worktree": false,
                        "canStart": false,
                        "backends": ["claude-code", "other-agent"],
                        "states": [
                            { "backend": "claude-code", "state": "ready", "reason": null },
                            {
                                "backend": "codex",
                                "state": "signed-out",
                                "reason": "Codex is not signed in on this host (run codex login there to sign in)",
                            },
                            { "backend": "other-agent", "state": "unknown", "reason": null },
                        ],
                        "unusedLines": [],
                    },
                    {
                        "name": "scout",
                        "description": "Looks around.",
                        "worktree": true,
                        "canStart": true,
                        "backends": [],
                        "states": [{
                            "backend": "claude-code",
                            "state": "missing",
                            "reason": "Claude Code is not installed on this host",
                        }],
                        "unusedLines": [{
                            "line": "class",
                            "text": "The class line in scout.md is no longer used and is ignored; it can be deleted.",
                        }],
                    },
                ],
                "localModels": null,
                "bad": [
                    { "file": "typo.md", "problem": "the key disalowed_tools is not an agent field" },
                ],
            })
        );
    }

    #[test]
    fn a_listing_with_no_bad_file_says_nothing_of_them() {
        let mut listed = listed_agents();
        listed.bad.clear();
        assert!(!available_text(&listed).contains("cannot be used"));
        listed.local_models = Some(LocalModelsAvailable {
            backends: vec!["codex".into(), "pi".into()],
            models: vec![("local/one".into(), "One".into())],
        });
        assert!(
            available_text(&listed)
                .ends_with("This computer's models, for `model`, on codex or pi:\nlocal/one: One")
        );
        assert_eq!(
            available_json(&listed)["localModels"]["models"][0]["model"],
            "local/one"
        );
        assert_eq!(available_json(&listed)["bad"], json!([]));
    }

    #[test]
    fn a_choice_of_the_wrong_kind_is_refused_naming_it() {
        let wrong = start_request(&arguments(json!({ "task": "t", "outlive": "yes" })))
            .expect_err("a refusal");
        assert!(wrong.contains("outlive"), "{wrong}");
        let wrong =
            start_request(&arguments(json!({ "task": "t", "folder": 4 }))).expect_err("a refusal");
        assert!(wrong.contains("folder"), "{wrong}");
    }
}
