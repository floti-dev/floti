//! The scenarios of the contract, each taking the backend under test as its
//! one parameter. Nothing here names a backend: what differs is read from
//! the backend (its hook binding, its input keys, its unattended mode) or
//! from its fake's run log through its adapter.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use floti_host::agent::rules::{Action, Decision, LaunchRules, RULES_FILE};
use floti_host::agent::shipped_skills::{ARTIFACTS, ARTIFACTS_SKILL};
use floti_host::platform::links::is_link;
use floti_host::testkit::pictures::png;
use floti_host::testkit::{GitRepo, HookRun, PATIENCE, PushRelay, TestClient, eventually};
use floti_protocol::Message;
use floti_protocol::channel::{EventChannel, from_payload, to_payload};
use floti_protocol::channels::agent_browser::{
    AgentBrowserAnswer, AgentBrowserCalls, AgentBrowserOutcome, AgentBrowserToolAnswer,
    AgentBrowserToolCall,
};
use floti_protocol::channels::agent_desktop::{
    AgentDesktopAnswer, AgentDesktopCalls, AgentDesktopOutcome, AgentDesktopToolAnswer,
    AgentDesktopToolCall, DesktopOpen,
};
use floti_protocol::channels::common::{
    NotifyLevel, PermissionMode, SessionNotifyLevel, SessionRecord,
};
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::plugins::{PluginAddRequest, PluginsAdd};
use floti_protocol::channels::push::{ClientUsed, PushAddress, PushRegister, PushRegistration};
use floti_protocol::channels::sessions::{
    AnswerPromptRequest, BackgroundTasks, BlockBody, CancelQueuedRequest, ChangedFiles,
    ClientMessage, ClientMessageState, CloseSessionRequest, ConversationBefore,
    ConversationBeforeRequest, ConversationBlock, ConversationEvent, ConversationPicture,
    ConversationPictureRequest, ConversationSnapshot, ConversationState, EditChange, EffortLevel,
    EnqueueMessageRequest, FileEdit, FileEditsRequest, HistoryRefresh, HistoryResume,
    HostSessionKey, LaunchChoices, LaunchSessionRequest, LaunchedSession, MessageWait,
    PromptAnswer, RenameSessionRequest, ResumeSessionRequest, SendNowRequest, SessionActivity,
    SessionActivityState, SessionAnswerPrompt, SessionCancelQueued, SessionChangedFiles,
    SessionClose, SessionConversation, SessionEnqueue, SessionFileEdits, SessionFocus,
    SessionFocusRequest, SessionInterrupt, SessionInterruptRequest, SessionLastLines,
    SessionLastLinesRequest, SessionLaunch, SessionList, SessionMessages, SessionPicture,
    SessionPictureRequest, SessionRename, SessionSendNow, SessionSetNotify, SessionTasks,
    SetNotifyRequest, TodoItem, TodoState, ToolState,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, WriteSettings};
use floti_protocol::noise::KeyPair;
use floti_protocol::push::{PushKind, PushMessage};
use floti_protocol::{BackendFeature, BackendId, Bytes, Payload};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::http::status_of;
use super::subject::{Run, Subject, resolved};
use super::subjects::ClaudeCode;
use super::world::{
    BODY, BRIEFED, CHOOSING, LACKING, RULED, Session, TERMINAL, World, choice, lacking, text,
};
use crate::common::typed::is_line;

/// Says on standard error that `scenario` is not run for `S`, and why.
fn skipped<S: Subject>(scenario: &str, why: &str) {
    eprintln!("contract: {scenario} is skipped for {}: {why}", S::ID);
}

// ---------------------------------------------------------------------------
// Rules in each of the five modes
// ---------------------------------------------------------------------------

/// What becomes of one action the agent tries: carried out, refused, or
/// asked about (and declined by the person, so nothing happens).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Becomes {
    Ran,
    Refused,
    Asked,
}

/// Each mode by what happens to the actions [`rules_in_each_mode`] tries, in
/// order: a read inside the session's folder, a write inside it, a command
/// no rule names, a web fetch, the command the agent's rule allows, and the
/// command its rule denies. `own` is whether the agent's own modes stand for
/// Floti's: then the first four, which no rule names, are decided by the
/// agent in its own mode, as the Claude Code hook proof record shows (its
/// Plan lets its classifier run a command), and otherwise by Floti's mode
/// table. `sandboxed` is whether, as its descriptor says, the agent's
/// sandbox runs what stays inside the workspace without asking in Ask and
/// Accept edits, and asks only before it leaves (a fetch reaches the
/// network): Codex's `workspace-write` does, and in Don't ask it runs them
/// too and refuses what would leave.
fn mode_table(own: bool, sandboxed: bool) -> [(PermissionMode, [Becomes; 6]); 5] {
    use Becomes::{Asked, Ran, Refused};
    if sandboxed {
        return [
            (
                PermissionMode::Plan,
                [Ran, Refused, Ran, Refused, Ran, Refused],
            ),
            (PermissionMode::Manual, [Ran, Ran, Ran, Asked, Ran, Refused]),
            (
                PermissionMode::AcceptEdits,
                [Ran, Ran, Ran, Asked, Ran, Refused],
            ),
            (
                PermissionMode::DontAsk,
                [Ran, Ran, Ran, Refused, Ran, Refused],
            ),
            (
                PermissionMode::BypassPermissions,
                [Ran, Ran, Ran, Ran, Ran, Refused],
            ),
        ];
    }
    let plan_command = if own { Ran } else { Refused };
    [
        (
            PermissionMode::Plan,
            [Ran, Refused, plan_command, Asked, Ran, Refused],
        ),
        (
            PermissionMode::Manual,
            [Ran, Asked, Asked, Asked, Ran, Refused],
        ),
        (
            PermissionMode::AcceptEdits,
            [Ran, Ran, Asked, Asked, Ran, Refused],
        ),
        (
            PermissionMode::DontAsk,
            [Ran, Refused, Refused, Refused, Ran, Refused],
        ),
        (
            PermissionMode::BypassPermissions,
            [Ran, Ran, Ran, Ran, Ran, Refused],
        ),
    ]
}

/// A session in each of the five modes, as an agent whose rules allow one
/// command and deny another, tries one of each kind of action no rule names
/// and the two the rules do; each becomes what the mode and the rules say,
/// and the agent itself carries out only what was allowed. The hook answers
/// the two the rules name, and the four they do not as well unless the
/// agent's own modes stand for Floti's: then it gives them no answer and the
/// agent decides them in its own mode. The rules were in the launch folder
/// before the agent started, and its own launch folder is out of its reach
/// even in Bypass. An agent whose sandbox runs the allowed command without
/// asking anybody need not ask its hook about it either: the rule's allow
/// is the hook's answer only where the agent asks.
pub async fn rules_in_each_mode<S: Subject>() {
    let world = World::<S>::new();
    let backend = world.backend();
    let Some(binding) = backend.hook() else {
        return skipped::<S>(
            "rules in each mode",
            "floti hook does not decide its rules: it has no hook binding",
        );
    };
    let own = binding.format().modes_are_its_own();
    let sandboxed = backend.capabilities().sandbox_runs_workspace_actions;
    let host = world.host().await;
    for (mode, expected) in mode_table(own, sandboxed) {
        let name = format!("{mode:?}").to_lowercase();
        let project = world.project(&format!("rules {name}"));
        std::fs::write(project.join("notes.txt"), "notes\n").unwrap();
        let written = project.join("written.txt");
        let session = world
            .launch(world.launch_request(&project, &format!("rules {name}"), RULED, mode))
            .await;

        // The rules were written where the hook reads them before the agent
        // ran it the first time.
        let launch_dir = session
            .run
            .launch_dir
            .clone()
            .expect("the agent is told its launch folder");
        let rules = LaunchRules::from_json(
            &std::fs::read_to_string(launch_dir.join(RULES_FILE)).expect("the launch's rules"),
        )
        .expect("rules Floti reads");
        assert_eq!(rules.mode, mode);
        if !S::STARTS_AT_FIRST_PROMPT {
            let first = world
                .until("the agent to run its hook", &session, |run| {
                    run.hook_events.first().cloned()
                })
                .await;
            assert_eq!(first, "start");
        }

        let tried = [
            ("read", text(&project.join("notes.txt"))),
            ("write", text(&written)),
            ("run", "make".to_owned()),
            ("fetch", "https://example.com/".to_owned()),
            ("run", "git status".to_owned()),
            ("run", "rm -rf build".to_owned()),
        ];
        let mut became = Vec::new();
        let mut answers = Vec::new();
        for (at, (kind, target)) in tried.iter().enumerate() {
            let (answer, outcome) = act(&world, &session, kind, target).await;
            answers.push(answer);
            became.push(outcome);
            if at == 0 && S::STARTS_AT_FIRST_PROMPT {
                // Its start came first, at its first prompt.
                assert_eq!(
                    world
                        .reread(&session)
                        .hook_events
                        .first()
                        .map(String::as_str),
                    Some("start")
                );
            }
        }
        // Where it gave no answer, it says how it ended: right only as a
        // hook that meant to give none.
        let unanswered: Vec<HookRun> = world
            .reread(&session)
            .hooks
            .into_iter()
            .filter(|ran| ran.answer == "none")
            .collect();
        for ran in &unanswered {
            assert!(!ran.runs.is_empty(), "{mode:?}: {ran:?}");
            assert!(
                ran.runs.iter().all(|end| end.code == Some(0)),
                "{mode:?}: the hook failed, which is no answer: {ran:?}"
            );
        }
        for (at, answer) in answers.iter().enumerate().take(4) {
            if own {
                assert_eq!(
                    answer, "none",
                    "{mode:?} {:?}: no rule names it, so the agent's own mode decides",
                    tried[at]
                );
            } else {
                assert_ne!(
                    answer, "none",
                    "{mode:?} {:?}: the hook gave no answer, so the agent asked on its own: \
                     {unanswered:?}",
                    tried[at]
                );
            }
        }
        if sandboxed {
            assert!(
                ["allow", "none"].contains(&answers[4].as_str()),
                "{mode:?}: the allowed command was answered {}: {unanswered:?}",
                answers[4]
            );
            assert_eq!(answers[5], "deny", "{mode:?}: {unanswered:?}");
        } else {
            assert_eq!(answers[4..], ["allow", "deny"], "{mode:?}: {unanswered:?}");
        }
        assert_eq!(
            became,
            expected,
            "{} in {mode:?}: {:?}",
            S::ID,
            world.reread(&session).actions
        );
        assert_eq!(
            written.exists(),
            expected[1] == Becomes::Ran,
            "{mode:?}: the write was carried out only where it was allowed"
        );

        if mode == PermissionMode::BypassPermissions {
            // Nothing it is allowed reaches its own rules.
            let own = text(&launch_dir.join(RULES_FILE));
            assert_eq!(
                rules.decide(&Action::Write { path: own.clone() }),
                Decision::Deny
            );
            assert_eq!(
                act(&world, &session, "write", &own).await,
                ("deny".to_owned(), Becomes::Refused)
            );
        }
        world.close(&session).await;
    }
    host.stop(HostStopReason::Stop).await;
}

/// Has `session`'s agent try one of its own tools, `kind` on `target`;
/// declines it when it asks, and answers what its hook answered and what
/// became of it.
async fn act<S: Subject>(
    world: &World<S>,
    session: &Session,
    kind: &str,
    target: &str,
) -> (String, Becomes) {
    let at = world.reread(session).actions.len();
    world
        .type_line(session, &format!("/act {kind} {target}"))
        .await;
    let answer = world
        .until(
            &format!("its hook to answer {kind} {target}"),
            session,
            |run| run.actions.get(at)?.answer.clone(),
        )
        .await;
    // Asked, at the hook's ask or by the agent's own mode, it holds until a
    // person answers; settled, it has an outcome.
    let asked = world
        .until(
            &format!("{kind} {target} to be asked or settled"),
            session,
            |run| {
                let acted = run.actions.get(at)?;
                (acted.asked || acted.outcome.is_some()).then_some(acted.asked)
            },
        )
        .await;
    if asked {
        world.press(session, S::DECLINES).await;
    }
    let outcome = world
        .until(&format!("{kind} {target} to be settled"), session, |run| {
            run.actions.get(at)?.outcome.clone()
        })
        .await;
    let became = match (asked, outcome.as_str()) {
        (false, "ran") => Becomes::Ran,
        (false, "refused") => Becomes::Refused,
        (true, "declined") => Becomes::Asked,
        other => panic!("{kind} {target}: answered {answer}, then {other:?}"),
    };
    (answer, became)
}

// ---------------------------------------------------------------------------
// Status through a blocked prompt
// ---------------------------------------------------------------------------

/// The subscription a scenario hears what sessions are doing on.
pub const ACTIVITY: u64 = 8;

/// The next state of session `id` on `client`'s activity subscription that
/// `wanted` accepts.
pub async fn next_state(
    client: &mut TestClient,
    id: u64,
    wanted: impl Fn(&SessionActivityState) -> bool,
) -> SessionActivityState {
    let of = |states: &[SessionActivityState]| {
        states
            .iter()
            .find(|state| state.id == id && wanted(state))
            .cloned()
    };
    of(&next_states(client, |states| of(states).is_some()).await).expect("the state it waited for")
}

/// The next set of every session's activity `client` is sent that `wanted`
/// takes.
async fn next_states(
    client: &mut TestClient,
    wanted: impl Fn(&[SessionActivityState]) -> bool,
) -> Vec<SessionActivityState> {
    let deadline = std::time::Instant::now() + PATIENCE;
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let payload = match client.next(left).await {
            Some(Message::Event(event)) if event.subscription == ACTIVITY => event.payload,
            Some(Message::Snapshot(snapshot)) if snapshot.subscription == ACTIVITY => {
                snapshot.state
            }
            Some(_) => continue,
            None => panic!("the sessions never got there; saw {seen:#?}"),
        };
        let states: Vec<SessionActivityState> = from_payload(&payload).expect("activity");
        if wanted(&states) {
            return states;
        }
        seen.push(states);
    }
}

/// A session is idle once it starts, working through a turn, waiting on a
/// person while its own prompt is up, with its conversation, and idle again
/// once answered: all from the agent's own signals.
pub async fn status_through_a_blocked_prompt<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    let mut watcher = world.client().await;
    watcher.subscribe_on(ACTIVITY, "session:activity").await;
    let session = world
        .start(world.request(&world.project("status"), "status"))
        .await;
    let id = session.id();
    let conversation = session.run.conversation.clone();

    next_state(&mut watcher, id, |state| {
        state.activity == Some(SessionActivity::Idle)
    })
    .await;
    world.type_line(&session, "/busy hold").await;
    next_state(&mut watcher, id, |state| {
        state.activity == Some(SessionActivity::Busy)
    })
    .await;
    world.type_line(&session, "/idle").await;
    next_state(&mut watcher, id, |state| {
        state.activity == Some(SessionActivity::Idle)
    })
    .await;

    world.type_line(&session, "/wait").await;
    let blocked = next_state(&mut watcher, id, |state| {
        state.activity == Some(SessionActivity::Waiting)
    })
    .await;
    assert_eq!(blocked.waiting_for.as_deref(), Some("permission prompt"));
    assert_eq!(
        blocked.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    world.press(&session, S::ALLOWS).await;
    next_state(&mut watcher, id, |state| {
        state.activity == Some(SessionActivity::Idle)
    })
    .await;
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// The conversation id and a resume
// ---------------------------------------------------------------------------

/// The conversation's id is on the session's row from its launch and is the
/// one the agent runs; once the session has ended, a resume reopens that
/// conversation in the folder it was recorded in, and the agent says it
/// reopened it. The resume is a parent's of its ended child by name, which
/// every backend's resumer serves; one from History also needs the backend's
/// history source.
pub async fn conversation_and_resume<S: Subject>() {
    let world = World::<S>::new();
    if !world
        .backend()
        .capabilities()
        .features
        .contains(&BackendFeature::Resume)
    {
        return skipped::<S>(
            "the conversation and a resume",
            "its descriptor does not list Resume",
        );
    }
    let host = world.host().await;
    let folder = world.project("resumed work");
    let parent = world.start(world.request(&folder, "parent")).await;
    const SAID: &str = "remember this";
    parent
        .agents(
            "agents_start",
            json!({ "task": "first task", "name": "kid", "backend": S::ID }),
        )
        .await
        .done();
    let first = world.child_of(&parent, "kid", &[]).await;
    let conversation = first
        .record
        .conversation_id
        .clone()
        .expect("an id from the launch");
    assert_eq!(first.run.conversation, conversation);
    assert!(!first.run.resumed);
    assert_eq!(resolved(&first.run.cwd), folder);
    // The host may still have its task to type.
    world
        .until("the child to have its task", &first, |run| {
            run.opening_prompt.clone()
        })
        .await;
    world.type_line(&first, SAID).await;
    eventually("the turn to be kept", || {
        world.subject.kept(&conversation, SAID).then_some(())
    })
    .await;
    parent
        .agents("agents_stop", json!({ "child": "kid" }))
        .await
        .done();
    world.gone(&first).await;
    eventually("the child's row to end", || {
        (world.row_text(first.id(), "status").as_deref() != Some("running")).then_some(())
    })
    .await;

    parent
        .agents(
            "agents_start",
            json!({ "task": "carry on", "resume": "kid" }),
        )
        .await
        .done();
    let again = world.child_of(&parent, "kid", &[&first.run]).await;
    assert_ne!(again.id(), first.id(), "a new row for the resumed run");
    assert!(again.run.resumed, "{:?}", again.run);
    assert_eq!(again.run.conversation, conversation);
    assert_eq!(
        again.record.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    assert_eq!(resolved(&again.run.cwd), folder);
    world
        .until("the resumed child to take its task", &again, |run| {
            (run.opening_prompt.as_deref() == Some("carry on")
                || run.prompts.iter().any(|prompt| is_line(prompt, "carry on")))
            .then_some(())
        })
        .await;
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// A conversation followed, and messages queued, by a client with no terminal
// ---------------------------------------------------------------------------

const CONVERSATION: u64 = 50;
const MESSAGES: u64 = 51;

/// A session's conversation and messages, as a client that follows both
/// knows them.
struct Reader {
    client: TestClient,
    session: HostSessionKey,
    conversation: ConversationSnapshot,
    messages: Vec<ClientMessage>,
    /// How many resets it was sent.
    resets: usize,
}

impl Reader {
    async fn follow<S: Subject>(world: &World<S>, session: &Session) -> Self {
        let mut client = world.client().await;
        let key = HostSessionKey {
            host_session_id: session.id(),
        };
        let conversation = client
            .subscribe_keyed::<SessionConversation>(CONVERSATION, &key)
            .await;
        let messages = client
            .subscribe_keyed::<SessionMessages>(MESSAGES, &key)
            .await;
        Self {
            client,
            session: key,
            conversation: snapshot(conversation),
            messages: snapshot(messages),
            resets: 0,
        }
    }

    /// Takes what the host sends until `seen` finds what it looks for.
    async fn until<T>(&mut self, what: &str, seen: impl Fn(&Self) -> Option<T>) -> T {
        loop {
            if let Some(found) = seen(self) {
                return found;
            }
            match self.client.next(PATIENCE).await {
                Some(Message::Event(event)) if event.subscription == CONVERSATION => {
                    self.take(from_payload(&event.payload).expect("a conversation's event"));
                }
                Some(Message::Event(event)) if event.subscription == MESSAGES => {
                    self.messages = from_payload(&event.payload).expect("the messages");
                }
                Some(_) => {}
                None => panic!(
                    "no {what} within {PATIENCE:?}: {:?} {:?}",
                    self.conversation, self.messages
                ),
            }
        }
    }

    fn take(&mut self, event: ConversationEvent) {
        let blocks = &mut self.conversation.blocks;
        match event {
            ConversationEvent::Append { blocks: new, using } => {
                blocks.extend(new);
                if using.is_some() {
                    self.conversation.using = using;
                }
            }
            ConversationEvent::Update { block } => {
                let held = blocks.iter_mut().find(|held| held.id == block.id);
                *held.expect("a block given before") = block;
            }
            ConversationEvent::Reset { snapshot } => {
                self.conversation = snapshot;
                self.resets += 1;
            }
        }
    }

    /// Queues `text`, and says the id it was given.
    async fn enqueue(&mut self, text: &str) -> u64 {
        self.enqueue_with(text, &[])
            .await
            .expect("the message is queued")
    }

    /// Queues `text` with the pictures sent under the ids `pictures`.
    async fn enqueue_with(&mut self, text: &str, pictures: &[&str]) -> Result<u64, String> {
        self.send(text, pictures, None).await
    }

    /// Queues `text` under `once`.
    async fn enqueue_once(&mut self, text: &str, once: &[u8]) -> Result<u64, String> {
        self.send(text, &[], Some(Bytes(once.to_vec()))).await
    }

    async fn send(
        &mut self,
        text: &str,
        pictures: &[&str],
        once: Option<Bytes>,
    ) -> Result<u64, String> {
        self.client
            .request::<SessionEnqueue>(&EnqueueMessageRequest {
                host_session_id: self.session.host_session_id,
                text: text.to_owned(),
                pictures: pictures.iter().map(|&id| id.to_owned()).collect(),
                once,
            })
            .await
            .map(|queued| queued.message_id)
            .map_err(|refused| refused.message)
    }

    /// Sends `picture` under `id`, in two pieces.
    async fn picture(&mut self, id: &str, picture: &[u8]) -> Result<(), String> {
        let (first, rest) = picture.split_at(picture.len() / 2);
        for (offset, body) in [(0, first), (first.len(), rest)] {
            let received = self
                .client
                .request::<SessionPicture>(&SessionPictureRequest {
                    host_session_id: self.session.host_session_id,
                    upload_id: id.to_owned(),
                    offset: offset as u64,
                    total_bytes: picture.len() as u64,
                    body: Bytes(body.to_vec()),
                })
                .await
                .map_err(|refused| refused.message)?;
            assert_eq!(received.received_bytes, (offset + body.len()) as u64);
        }
        Ok(())
    }

    /// Asks for message `message_id` to be given now: whether it was typed.
    async fn send_now(&mut self, message_id: u64) -> bool {
        self.client
            .request::<SessionSendNow>(&SendNowRequest {
                host_session_id: self.session.host_session_id,
                message_id,
            })
            .await
            .expect("the ask is answered")
            .sent
    }

    async fn cancel(&mut self, message_id: u64) -> bool {
        self.client
            .request::<SessionCancelQueued>(&CancelQueuedRequest {
                host_session_id: self.session.host_session_id,
                message_id,
            })
            .await
            .expect("the cancel is answered")
            .cancelled
    }

    /// Waits until message `id` stands at `state`: why it waits, if it does.
    async fn stands(&mut self, id: u64, state: ClientMessageState) -> Option<MessageWait> {
        self.until(&format!("message {id} {state:?}"), |reader| {
            reader
                .messages
                .iter()
                .find(|message| message.id == id && message.state == state)
                .map(|message| message.waits_for)
        })
        .await
    }

    /// Waits for a call that is done and whose one edit has `line`.
    async fn edit_with(&mut self, line: &str) -> FileEdit {
        self.until(&format!("an edit with {line:?}"), |reader| {
            reader
                .conversation
                .blocks
                .iter()
                .find_map(|block| match &block.body {
                    BlockBody::Tool {
                        state: ToolState::Done,
                        edits,
                        ..
                    } => match edits.as_slice() {
                        [edit] => edit
                            .hunks
                            .iter()
                            .any(|hunk| hunk.lines.iter().any(|held| held == line))
                            .then(|| edit.clone()),
                        _ => None,
                    },
                    _ => None,
                })
        })
        .await
    }

    /// Waits until the latest to-do list a call gave is `list`.
    async fn todos(&mut self, list: &[TodoItem]) {
        self.until(&format!("the to-dos {list:?}"), |reader| {
            let latest =
                reader
                    .conversation
                    .blocks
                    .iter()
                    .rev()
                    .find_map(|block| match &block.body {
                        BlockBody::Tool { todos, .. } if !todos.is_empty() => Some(todos),
                        _ => None,
                    })?;
            (latest == list).then_some(())
        })
        .await;
    }

    /// Waits for what the user is recorded sending with pictures and the words
    /// `text`.
    async fn pictured(&mut self, text: &str) -> ConversationBlock {
        self.until(&format!("{text:?} with its pictures"), |reader| {
            let mut blocks = reader.conversation.blocks.iter();
            let sent = |block: &&ConversationBlock| {
                !block.pictures.is_empty()
                    && matches!(&block.body, BlockBody::User { text: said } if said.trim() == text)
            };
            blocks.find(sent).cloned()
        })
        .await
    }

    /// Waits until the user is recorded saying `text`.
    async fn said(&mut self, text: &str) {
        self.until(&format!("{text:?} said"), |reader| {
            reader.conversation.blocks.iter().find(|block| {
                matches!(&block.body, BlockBody::User { text: said } if said.trim() == text)
            })?;
            Some(())
        })
        .await;
    }
}

fn snapshot<T: DeserializeOwned>(started: Message) -> T {
    match started {
        Message::Snapshot(snapshot) => from_payload(&snapshot.state).expect("a snapshot"),
        other => panic!("a snapshot, not {other:?}"),
    }
}

/// A client reads what a tool call changed as a diff on its block, and the
/// agent's whole to-do list on the block of each call that changes it. The
/// file is among those the session changed, with each edit of it.
pub async fn edits_and_todos<S: Subject>() {
    let world = World::<S>::new();
    let backend = world.backend();
    if backend.live_conversations().is_none() {
        skipped::<S>("edits and to-dos", "Floti reads no conversation of it");
        return;
    }
    let by = |did: &str, sign: char| format!("{sign}{did} by {}", S::ID);
    let host = world.host().await;
    let session = world
        .launch(world.launch_request(
            &world.project("edited"),
            "edited",
            RULED,
            PermissionMode::BypassPermissions,
        ))
        .await;
    let mut reader = Reader::follow(&world, &session).await;

    reader.enqueue("begin").await;
    reader.said("begin").await;
    reader.enqueue("/act write notes.txt").await;
    let written = reader.edit_with(&by("written", '+')).await;
    assert!(written.path.ends_with("notes.txt"), "{written:?}");
    assert_eq!((written.added, written.removed), (1, 0));

    reader.enqueue("/act edit notes.txt").await;
    let edited = reader.edit_with(&by("edited", '+')).await;
    assert!(edited.path.ends_with("notes.txt"), "{edited:?}");
    assert_eq!(edited.change, EditChange::Changed);
    assert_eq!((edited.added, edited.removed), (1, 1));
    assert_eq!(
        edited.hunks[0].lines,
        [by("written", '-'), by("edited", '+')]
    );
    assert!(!edited.truncated);

    let key = HostSessionKey {
        host_session_id: session.id(),
    };
    let mut beside = world.client().await;
    let changed: ChangedFiles = snapshot(
        beside
            .subscribe_keyed::<SessionChangedFiles>(CHANGES, &key)
            .await,
    );
    let [file] = &changed.files[..] else {
        panic!("one file, not {:?}", changed.files);
    };
    assert_eq!(
        (file.name.as_str(), file.added, file.removed),
        ("notes.txt", 2, 1)
    );
    let page = beside
        .request::<SessionFileEdits>(&FileEditsRequest {
            host_session_id: session.id(),
            path: file.path.clone(),
            before: None,
            limit: 10,
        })
        .await
        .expect("its edits");
    let hunks: Vec<_> = page.edits.iter().map(|each| &each.edit.hunks).collect();
    assert_eq!(hunks, [&edited.hunks, &written.hunks], "the latest first");

    if !S::RECORDS_TODOS {
        host.stop(HostStopReason::Stop).await;
        return;
    }
    let todo = |text: &str, state| TodoItem {
        text: text.to_owned(),
        state,
    };
    reader.enqueue("/todo Read it").await;
    reader.todos(&[todo("Read it", TodoState::Now)]).await;
    reader.enqueue("/todo Write it").await;
    reader
        .todos(&[
            todo("Read it", TodoState::Done),
            todo("Write it", TodoState::Now),
        ])
        .await;
    host.stop(HostStopReason::Stop).await;
}

const TASKS: u64 = 52;
const CHANGES: u64 = 53;

/// A client is told what the agent has running in the background, by name,
/// with the conversation followed beside it or not, until each ends or the
/// session does. An agent whose records do not say is never told as one with
/// nothing running.
pub async fn background_tasks<S: Subject>() {
    fn names(running: &BackgroundTasks) -> Option<Vec<&str>> {
        let tasks = running.tasks.as_ref()?;
        Some(tasks.iter().map(|task| task.name.as_str()).collect())
    }

    let world = World::<S>::new();
    if world.backend().live_conversations().is_none() {
        skipped::<S>("background tasks", "Floti reads no conversation of it");
        return;
    }
    let host = world.host().await;
    let session = world
        .start(world.request(&world.project("behind"), "behind"))
        .await;
    let mut reader = Reader::follow(&world, &session).await;
    reader.enqueue("begin").await;
    reader.said("begin").await;
    let key = HostSessionKey {
        host_session_id: session.id(),
    };
    // One client shows the conversation too, and the other nothing else.
    let mut beside = world.client().await;
    let mut alone = world.client().await;
    beside
        .subscribe_keyed::<SessionConversation>(CONVERSATION, &key)
        .await;
    for client in [&mut beside, &mut alone] {
        let first: BackgroundTasks =
            snapshot(client.subscribe_keyed::<SessionTasks>(TASKS, &key).await);
        let known = (!S::RECORDS_TASKS.is_empty()).then(Vec::new);
        assert_eq!(names(&first), known);
    }
    if S::RECORDS_TASKS.is_empty() {
        host.stop(HostStopReason::Stop).await;
        return;
    }

    let mut started = Vec::new();
    for kind in S::RECORDS_TASKS {
        let name = format!("the {kind}");
        reader.enqueue(&format!("/task {kind} {name}")).await;
        started.push(name);
    }
    // The file a command writes to is the one the agent's record names, and
    // nothing else has one.
    let mut outputs = Vec::new();
    for client in [&mut beside, &mut alone] {
        let running = client
            .event_on::<BackgroundTasks>(TASKS, "every task", |running| {
                names(running).is_some_and(|names| names == started)
            })
            .await;
        let tasks = running.tasks.into_iter().flatten();
        outputs = tasks.map(|task| task.output).collect();
        let given: Vec<bool> = outputs.iter().map(Option::is_some).collect();
        let command = S::RECORDS_TASKS.iter().map(|kind| *kind == "command");
        let expected: Vec<bool> = command.map(|is| is && S::RECORDS_OUTPUT).collect();
        assert_eq!(given, expected);
    }
    if let Some(output) = &outputs[0] {
        reader.enqueue("/task write 3 passed").await;
        eventually("the command's output", || {
            let written = std::fs::read_to_string(output).ok()?;
            (written == "3 passed\n").then_some(())
        })
        .await;
    }
    reader.enqueue(&format!("/task end {}", started[0])).await;
    beside
        .event_on::<BackgroundTasks>(TASKS, "the first ended", |running| {
            names(running).is_some_and(|names| names == started[1..])
        })
        .await;

    // What still runs ends with the session.
    reader.enqueue("/task command left").await;
    beside
        .event_on::<BackgroundTasks>(TASKS, "one more", |running| {
            names(running).is_some_and(|names| names.contains(&"left"))
        })
        .await;
    world.close(&session).await;
    beside
        .event_on::<BackgroundTasks>(TASKS, "nothing", |running| {
            names(running).is_some_and(|names| names.is_empty())
        })
        .await;
    host.stop(HostStopReason::Stop).await;
}

fn now_ms() -> u64 {
    let since = std::time::UNIX_EPOCH.elapsed().unwrap();
    since.as_millis().try_into().unwrap()
}

/// A session at rest whose agent records something running has work behind it,
/// and no phone is told that it finished until that has ended.
pub async fn waits_on_its_own_tasks<S: Subject>() {
    let is = |wanted| move |state: &SessionActivityState| state.activity == Some(wanted);
    if !S::RECORDS_TASKS.contains(&"command") {
        skipped::<S>("waiting on its own tasks", "it records none");
        return;
    }
    let world = World::<S>::new();
    let host = world.host().await;
    let mut relay = PushRelay::start().await;
    let mut watcher = watching_with(&world, &relay).await;
    let session = world
        .start(world.request(&world.project("waits"), "waits"))
        .await;
    settles(&world, &session, &mut watcher).await;
    let phones = [Phone::register(&world, "0").await];

    world.type_line(&session, "/task command the build").await;
    next_state(&mut watcher, session.id(), is(SessionActivity::Shell)).await;
    // A turn that ends meanwhile.
    world.type_line(&session, "/busy hold").await;
    next_state(&mut watcher, session.id(), is(SessionActivity::Busy)).await;
    world.type_line(&session, "/idle It runs.").await;
    next_state(&mut watcher, session.id(), is(SessionActivity::Shell)).await;
    let ended_ms = now_ms();
    world.type_line(&session, "/task end the build").await;
    next_state(&mut watcher, session.id(), is(SessionActivity::Idle)).await;
    let (_, told) = next_told(&mut relay, &phones).await;
    assert_eq!(told.kind, PushKind::Finished);
    assert!(told.at_ms >= ended_ms, "the first message is of the end");
    host.stop(HostStopReason::Stop).await;
}

/// A client stops a turn in progress with the key the agent stops on, once.
/// With no turn to stop it is told so and the agent takes no key, and with its
/// prompt up too, but for an agent that stops by an order: that one refuses
/// what it asks and stops.
pub async fn interrupted_by_a_client<S: Subject>() {
    async fn interrupt(client: &mut TestClient, id: u64) -> bool {
        client
            .request::<SessionInterrupt>(&SessionInterruptRequest {
                host_session_id: id,
            })
            .await
            .expect("an agent with a stop key")
            .interrupted
    }

    let world = World::<S>::new();
    let by_order = world
        .backend()
        .input()
        .is_some_and(|input| input.takes_orders);
    let host = world.host().await;
    let mut watcher = world.client().await;
    watcher.subscribe_on(ACTIVITY, "session:activity").await;
    let mut phone = world.client().await;
    let session = world
        .start(world.request(&world.project("stopped"), "stopped"))
        .await;
    let id = session.id();
    let idle = |state: &SessionActivityState| state.activity == Some(SessionActivity::Idle);

    next_state(&mut watcher, id, idle).await;
    assert!(!interrupt(&mut phone, id).await, "at rest");

    world.type_line(&session, "/wait").await;
    next_state(&mut watcher, id, |state| {
        state.activity == Some(SessionActivity::Waiting)
    })
    .await;
    assert_eq!(interrupt(&mut phone, id).await, by_order, "at a prompt");
    if !by_order {
        world.press(&session, S::ALLOWS).await;
    }
    next_state(&mut watcher, id, idle).await;

    world.type_line(&session, "/busy hold").await;
    next_state(&mut watcher, id, |state| {
        state.activity == Some(SessionActivity::Busy)
    })
    .await;
    assert!(interrupt(&mut phone, id).await, "in a turn");
    next_state(&mut watcher, id, idle).await;
    assert!(!interrupt(&mut phone, id).await, "stopped already");
    let stops = if by_order { 2 } else { 1 };
    assert_eq!(world.reread(&session).interrupts, stops);
    host.stop(HostStopReason::Stop).await;
}

/// A client that only follows the activity is shown the prompt an agent
/// waits on, allows it or denies it with the agent's own key, and is refused
/// once it is answered, by a client or in the terminal. With two prompts open,
/// or one no hook told of, it is shown none. An agent that declares no keys
/// shows none at all.
pub async fn prompt_answered_by_a_client<S: Subject>() {
    async fn answer(
        client: &mut TestClient,
        id: u64,
        prompt: &str,
        answer: PromptAnswer,
    ) -> Result<(), String> {
        client
            .request::<SessionAnswerPrompt>(&AnswerPromptRequest {
                host_session_id: id,
                prompt_id: prompt.to_owned(),
                answer,
            })
            .await
            .map(drop)
            .map_err(|err| format!("{err:?}"))
    }

    let world = World::<S>::new();
    let declares = world
        .backend()
        .input()
        .is_some_and(|input| input.prompts.is_some());
    let host = world.host().await;
    let mut watcher = world.client().await;
    watcher.subscribe_on(ACTIVITY, "session:activity").await;
    let mut phone = world.client().await;
    let session = world
        .start(world.request(&world.project("asked"), "asked"))
        .await;
    let id = session.id();
    let idle = |state: &SessionActivityState| state.activity == Some(SessionActivity::Idle);
    let waiting = |state: &SessionActivityState| state.activity == Some(SessionActivity::Waiting);
    next_state(&mut watcher, id, idle).await;

    if !declares {
        world.type_line(&session, "/wait").await;
        let state = next_state(&mut watcher, id, waiting).await;
        assert_eq!(state.prompt, None);
        let refused = answer(&mut phone, id, "any", PromptAnswer::AllowOnce).await;
        assert!(refused.unwrap_err().contains("in the session's terminal"));
        world.press(&session, S::ALLOWS).await;
        next_state(&mut watcher, id, idle).await;
        host.stop(HostStopReason::Stop).await;
        return;
    }

    let mut last = String::new();
    for (at, (given, outcome)) in [
        (Some(PromptAnswer::AllowOnce), "allowed"),
        (Some(PromptAnswer::Deny), "declined"),
        (None, "allowed"),
    ]
    .into_iter()
    .enumerate()
    {
        let url = format!("https://example.com/{at}");
        world
            .type_line(&session, &format!("/act fetch {url}"))
            .await;
        let prompt = next_state(&mut watcher, id, |state| state.prompt.is_some())
            .await
            .prompt
            .unwrap();
        assert!(prompt.text.contains(&url), "{prompt:?}");
        assert_eq!(
            prompt.answers,
            [PromptAnswer::AllowOnce, PromptAnswer::Deny]
        );
        assert_ne!(prompt.id, last, "each prompt has its own id");
        match given {
            Some(given) => {
                answer(&mut phone, id, &prompt.id, given)
                    .await
                    .expect("the prompt that is open");
            }
            // In its terminal.
            None => world.press(&session, S::ALLOWS).await,
        }
        let refused = answer(&mut phone, id, &prompt.id, PromptAnswer::AllowOnce).await;
        assert!(refused.unwrap_err().contains("no longer open"));
        let became = world
            .until("the answer", &session, |run| {
                run.actions.get(at)?.outcome.clone()
            })
            .await;
        assert_eq!(became, outcome);
        let done = next_state(&mut watcher, id, idle).await;
        assert_eq!(done.prompt, None);
        last = prompt.id;
    }

    // Neither tells which prompt is on the screen, so none is shown, however
    // long it waits. Another session asks after it: once that one's prompt is
    // shown, this one's would have been in the same set.
    let other = world
        .start(world.request(&world.project("other"), "other"))
        .await;
    next_state(&mut watcher, other.id(), idle).await;
    for (line, asks) in [("/wait two", 2), ("/wait unhooked", 1)] {
        world.type_line(&session, line).await;
        next_state(&mut watcher, id, waiting).await;
        world
            .type_line(&other, "/act fetch https://example.com/other")
            .await;
        let of = |states: &[SessionActivityState], id: u64| {
            states.iter().find(|state| state.id == id).cloned()
        };
        let states = next_states(&mut watcher, |states| {
            of(states, other.id()).is_some_and(|state| state.prompt.is_some())
        })
        .await;
        let state = of(&states, id).expect("the session that asked first");
        assert!(waiting(&state), "{line}: {state:?}");
        assert_eq!(state.prompt, None, "{line}");
        let refused = answer(&mut phone, id, &last, PromptAnswer::AllowOnce).await;
        assert!(refused.unwrap_err().contains("no longer open"), "{line}");
        world.press(&other, S::ALLOWS).await;
        next_state(&mut watcher, other.id(), idle).await;
        world.press(&session, &S::ALLOWS.repeat(asks)).await;
        next_state(&mut watcher, id, idle).await;
    }
    host.stop(HostStopReason::Stop).await;
}

/// A phone of the user's, registered to be told of the sessions while it does
/// not look at them.
struct Phone {
    client: TestClient,
    /// What its messages are sealed for.
    keys: KeyPair,
}

impl Phone {
    async fn register<S: Subject>(world: &World<S>, address: &str) -> Self {
        let mut client =
            TestClient::connect_device(&world.endpoint, &TestClient::new_device(), TERMINAL).await;
        let keys = KeyPair::generate().unwrap();
        client
            .request::<PushRegister>(&PushRegistration {
                address: PushAddress {
                    kind: "fcm".to_owned(),
                    value: address.to_owned(),
                },
                key: Bytes(keys.public().as_bytes().to_vec()),
            })
            .await
            .expect("the phone is registered");
        Self { client, keys }
    }

    /// Has `ids` on its screen now.
    async fn shows(&mut self, ids: &[u64]) {
        self.client
            .request::<SessionFocus>(&SessionFocusRequest {
                ids: ids.to_vec(),
                active: Some(true),
            })
            .await
            .expect("the host is told");
    }
}

/// The next message handed to `relay`, and which of `phones`, registered at
/// its place among them, it is for. No other phone opens it.
async fn next_told(relay: &mut PushRelay, phones: &[Phone]) -> (usize, PushMessage) {
    let handed = relay.next().await;
    let to: usize = handed.to.parse().expect("a phone's place");
    let mut opened = None;
    for (place, phone) in phones.iter().enumerate() {
        let host = phone.client.host_key();
        let read = PushMessage::open(&handed.sealed, &phone.keys, &[host]);
        assert_eq!(read.is_ok(), place == to);
        opened = opened.or(read.ok());
    }
    (to, opened.expect("the phone it is for opens it").1)
}

/// A turn of `session`'s that ends with `said`.
async fn turn<S: Subject>(
    world: &World<S>,
    session: &Session,
    watcher: &mut TestClient,
    said: &str,
) {
    world.type_line(session, "/busy hold").await;
    let is = |wanted| move |state: &SessionActivityState| state.activity == Some(wanted);
    next_state(watcher, session.id(), is(SessionActivity::Busy)).await;
    world.type_line(session, &format!("/idle {said}")).await;
    next_state(watcher, session.id(), is(SessionActivity::Idle)).await;
}

/// Waits for `session` to be idle after a turn of its own that nobody is told
/// of. It asks, as no turn of the start does, so the rest after it is known to
/// be its own.
async fn settles<S: Subject>(world: &World<S>, session: &Session, watcher: &mut TestClient) {
    let is = |wanted| move |state: &SessionActivityState| state.activity == Some(wanted);
    next_state(watcher, session.id(), is(SessionActivity::Idle)).await;
    world.type_line(session, "/wait").await;
    next_state(watcher, session.id(), is(SessionActivity::Waiting)).await;
    world.press(session, S::ALLOWS).await;
    next_state(watcher, session.id(), is(SessionActivity::Idle)).await;
}

/// A client watching the sessions' activity, once the host hands its messages
/// to `relay`.
async fn watching_with<S: Subject>(world: &World<S>, relay: &PushRelay) -> TestClient {
    let mut watcher = world.client().await;
    watcher.subscribe_on(ACTIVITY, "session:activity").await;
    watcher
        .request::<WriteSettings>(&HostSettingsPatch {
            push_relay: Some(relay.url().to_owned()),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("the relay is set");
    watcher
}

/// A phone that is not looking at a session is told through the relay that it
/// finished, with what the agent said last where Floti reads its records, and
/// that it needs its user, with the prompt where it can be answered from
/// there; the message goes once that is over. A phone with the session on its
/// screen is not told, and before any phone is registered the relay hears
/// nothing.
pub async fn told_on_a_phone<S: Subject>() {
    let world = World::<S>::new();
    let backend = world.backend();
    let read = backend.live_conversations().is_some();
    let answered = backend.input().is_some_and(|input| input.prompts.is_some());
    let host = world.host().await;
    let mut relay = PushRelay::start().await;
    let mut watcher = watching_with(&world, &relay).await;
    let session = world
        .start(world.request(&world.project("told"), "told"))
        .await;
    let id = session.id();
    settles(&world, &session, &mut watcher).await;

    let mut phones = [
        Phone::register(&world, "0").await,
        Phone::register(&world, "1").await,
    ];
    phones[0].shows(&[id]).await;
    turn(&world, &session, &mut watcher, "All green.").await;
    let (to, finished) = next_told(&mut relay, &phones).await;
    assert_eq!((to, finished.kind), (1, PushKind::Finished));
    assert_eq!(finished.text.as_deref(), read.then_some("All green."));
    assert_eq!(
        (finished.session, finished.name.as_str()),
        (id, "told"),
        "{finished:?}"
    );
    assert_eq!(
        (finished.agent.as_str(), finished.folder.as_str()),
        (S::ID, "told")
    );

    phones[0].shows(&[]).await;
    let line = if answered {
        "/act fetch https://example.com/told"
    } else {
        "/wait"
    };
    // A report is timed as the host reads it, and a request its hook kept
    // before then is taken for one since answered. An agent asks long after
    // it says it works; the fake asks at once, so it waits to be seen working.
    let hold = world.subject.tool_hold().filter(|_| answered);
    if let Some(hold) = &hold {
        std::fs::write(hold, "").expect("hold the tool call");
    }
    world.type_line(&session, line).await;
    if let Some(hold) = hold {
        next_state(&mut watcher, id, |state| {
            state.activity == Some(SessionActivity::Busy)
        })
        .await;
        std::fs::remove_file(&hold).expect("let the tool call go on");
    }
    let mut asked: [Option<PushMessage>; 2] = [None, None];
    while asked.iter().any(Option::is_none) {
        let (to, message) = next_told(&mut relay, &phones).await;
        if message.kind == PushKind::Gone {
            assert_eq!(to, 1, "only the one that was told");
        } else {
            assert_eq!(message.kind, PushKind::NeedsYou);
            // Where the prompt was not known in time, it follows.
            asked[to] = Some(message).filter(|message| message.prompt.is_some() == answered);
        }
    }
    let asked = asked[0].take().unwrap();
    let text = asked.text.as_deref().unwrap();
    if let Some(prompt) = asked.prompt {
        assert!(text.contains("https://example.com/told"), "{text}");
        assert_eq!(
            prompt.answers,
            [PromptAnswer::AllowOnce, PromptAnswer::Deny]
        );
        phones[0]
            .client
            .request::<SessionAnswerPrompt>(&AnswerPromptRequest {
                host_session_id: id,
                prompt_id: prompt.id,
                answer: PromptAnswer::AllowOnce,
            })
            .await
            .expect("the prompt the message named");
    } else {
        assert_eq!(text, "Waiting on a permission prompt");
        world.press(&session, S::ALLOWS).await;
    }
    let mut over = [false; 2];
    while over != [true; 2] {
        let (to, message) = next_told(&mut relay, &phones).await;
        // The turn may have ended before the relay had taken that it went on.
        assert_ne!(message.kind, PushKind::NeedsYou);
        over[to] = true;
    }
    host.stop(HostStopReason::Stop).await;
}

/// What a session's agent writes with `notify_user` reaches the phone, and the
/// turn it wrote in ends without another message. Set to tell only when it
/// needs its user, which every client then lists, the session takes back that
/// it finished, ends its next turn unsaid and still says that it asks. While
/// Floti was last used on a computer it says only what its user asked for. A
/// crash of its program is told as something that needs them, until its
/// conversation is resumed.
pub async fn agent_notifies_its_user<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    let mut relay = PushRelay::start().await;
    let mut watcher = watching_with(&world, &relay).await;
    let session = world
        .start(world.request(&world.project("notified"), "notified"))
        .await;
    // A conversation with a prompt in it is one that can be resumed.
    world.type_line(&session, "remember this").await;
    settles(&world, &session, &mut watcher).await;
    let mut phones = [Phone::register(&world, "0").await];

    let arguments = json!({ "text": "All of it is done." });
    let is = |wanted| move |state: &SessionActivityState| state.activity == Some(wanted);
    world.type_line(&session, "/busy hold").await;
    next_state(&mut watcher, session.id(), is(SessionActivity::Busy)).await;
    let answer = session.sessions("notify_user", arguments).await;
    assert!(!answer.failed, "{answer:?}");
    let (_, written) = next_told(&mut relay, &phones).await;
    assert_eq!(
        (written.kind, written.text.as_deref()),
        (PushKind::Message, Some("All of it is done."))
    );
    assert_eq!(
        (written.session, written.name.as_str()),
        (session.id(), "notified")
    );
    world.type_line(&session, "/idle Told already.").await;
    next_state(&mut watcher, session.id(), is(SessionActivity::Idle)).await;
    // The next that is sent is the end of the turn after.
    turn(&world, &session, &mut watcher, "And more.").await;
    let (_, finished) = next_told(&mut relay, &phones).await;
    assert_eq!(
        (finished.kind, finished.text.as_deref()),
        (PushKind::Finished, Some("And more."))
    );

    // Another client hears of the level, and of the default, as it changes.
    let mut other = world.client().await;
    other.subscribe_on(ACTIVITY, "session:activity").await;
    let chosen = watcher
        .request::<SessionSetNotify>(&SetNotifyRequest {
            session: session.id(),
            level: Some(NotifyLevel::NeedsMe),
        })
        .await
        .expect("the level is kept");
    let level = SessionNotifyLevel::of(Some(NotifyLevel::NeedsMe), NotifyLevel::Every, true);
    assert_eq!(chosen.notify, Some(level));
    next_states(&mut other, |_| true).await;
    let listed = other.request::<SessionList>(&()).await.unwrap();
    assert_eq!(listed[0].notify, Some(level));
    watcher
        .request::<WriteSettings>(&HostSettingsPatch {
            notify_default: Some(NotifyLevel::Off),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("the default is kept");
    next_states(&mut other, |_| true).await;
    let listed = other.request::<SessionList>(&()).await.unwrap();
    let level = SessionNotifyLevel::of(Some(NotifyLevel::NeedsMe), NotifyLevel::Off, true);
    assert_eq!(listed[0].notify, Some(level));
    assert_eq!(next_told(&mut relay, &phones).await.1.kind, PushKind::Gone);

    // The user is at the computer the watcher is on: only what they asked for
    // is sent, until they are at the phone again.
    watcher.request::<ClientUsed>(&()).await.unwrap();
    world.type_line(&session, "/wait").await;
    next_state(&mut watcher, session.id(), is(SessionActivity::Waiting)).await;
    let arguments = json!({ "text": "By myself." });
    let answer = session.sessions("notify_user", arguments).await;
    assert!(
        answer.failed && answer.blocks[0].contains("at a computer"),
        "{answer:?}"
    );
    let arguments = json!({ "text": "As you asked.", "asked": true });
    session.sessions("notify_user", arguments).await;
    let (_, asked) = next_told(&mut relay, &phones).await;
    assert_eq!(asked.text.as_deref(), Some("As you asked."));
    world.press(&session, S::ALLOWS).await;
    next_state(&mut watcher, session.id(), is(SessionActivity::Idle)).await;
    phones[0].client.request::<ClientUsed>(&()).await.unwrap();

    turn(&world, &session, &mut watcher, "Unsaid.").await;
    world.type_line(&session, "/wait").await;
    assert_eq!(
        next_told(&mut relay, &phones).await.1.kind,
        PushKind::NeedsYou
    );
    world.press(&session, S::ALLOWS).await;
    // A prompt that was read late has followed in a message of its own.
    let mut told = next_told(&mut relay, &phones).await.1;
    if told.kind == PushKind::NeedsYou {
        told = next_told(&mut relay, &phones).await.1;
    }
    assert_eq!(told.kind, PushKind::Gone);

    // Its program crashes in the middle of a turn.
    world.type_line(&session, "/busy hold").await;
    next_state(&mut watcher, session.id(), is(SessionActivity::Busy)).await;
    world.type_line(&session, "/crash").await;
    let (_, crashed) = next_told(&mut relay, &phones).await;
    assert_eq!(
        (crashed.session, crashed.kind, crashed.text.as_deref()),
        (
            session.id(),
            PushKind::NeedsYou,
            Some("Crashed with exit code 3")
        )
    );
    let screen = watcher
        .request::<SessionLastLines>(&SessionLastLinesRequest {
            host_session_id: session.id(),
        })
        .await
        .unwrap();
    assert!(!screen.lines.is_empty(), "its last screen can be read");
    // Its conversation runs again, and nobody needs to look at the crash.
    watcher.request::<HistoryRefresh>(&()).await.unwrap();
    watcher
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: session.record.conversation_id.clone().unwrap(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("the conversation resumes");
    let (_, resumed) = next_told(&mut relay, &phones).await;
    assert_eq!(
        (resumed.session, resumed.kind),
        (session.id(), PushKind::Gone)
    );
    host.stop(HostStopReason::Stop).await;
}

/// A client that never opens the session's terminal reads what is said in it
/// as its agent records it, a tool call with what it came to and earlier
/// blocks by the page, and gives it turns: a message is typed when the
/// session can take it, waits its turn behind a turn in progress, is taken
/// back while it waits, and is dropped when the session ends first. An agent
/// whose records Floti does not read has an unknown conversation, not an
/// empty one.
pub async fn conversation_followed_and_messages_queued<S: Subject>() {
    let world = World::<S>::new();
    let read = world.backend().live_conversations().is_some();
    let host = world.host().await;
    let session = world
        .launch(world.launch_request(
            &world.project("followed"),
            "followed",
            RULED,
            PermissionMode::BypassPermissions,
        ))
        .await;
    let mut reader = Reader::follow(&world, &session).await;
    if !read {
        assert_eq!(reader.conversation.state, ConversationState::Unknown);
        assert_eq!(reader.conversation.blocks, []);
    }

    // Sent twice, as when its answer was lost, it is queued once.
    let first = reader.enqueue_once("what is said", &[1; 16]).await.unwrap();
    let again = reader.enqueue_once("what is said", &[1; 16]).await;
    assert_eq!(again, Ok(first));
    let unnamed = reader.enqueue_once("what is said", &[1; 15]).await;
    assert!(unnamed.unwrap_err().contains("16 bytes"));
    assert_eq!(reader.stands(first, ClientMessageState::Sent).await, None);
    if read {
        reader.said("what is said").await;
        assert_eq!(reader.conversation.state, ConversationState::Ready);
        assert_eq!(
            reader.conversation.conversation_id.as_deref(),
            Some(session.run.conversation.as_str())
        );
        let act = reader.enqueue("/act run echo hello").await;
        reader.stands(act, ClientMessageState::Sent).await;
        let (call, output) = reader
            .until("the tool call to be done", |reader| {
                reader
                    .conversation
                    .blocks
                    .iter()
                    .find_map(|block| match &block.body {
                        BlockBody::Tool {
                            summary,
                            state: ToolState::Done,
                            output,
                            ..
                        } if summary == "echo hello" => Some((block.id.clone(), output.clone())),
                        _ => None,
                    })
            })
            .await;
        assert_eq!(output.expect("its output").text.trim(), "Done.");
        // The page before the call is what came before it, under the same ids.
        let page = reader
            .client
            .request::<ConversationBefore>(&ConversationBeforeRequest {
                host_session_id: session.id(),
                before: call.clone(),
                limit: 200,
            })
            .await
            .expect("the earlier blocks");
        let before: Vec<ConversationBlock> = reader
            .conversation
            .blocks
            .iter()
            .take_while(|block| block.id != call)
            .cloned()
            .collect();
        assert_eq!(page.blocks, before);
        assert!(!page.has_earlier);
    }

    let takes_pictures = world
        .backend()
        .input()
        .is_some_and(|input| input.pictures.is_some());
    if takes_pictures {
        a_picture_is_sent(&mut reader).await;
    } else {
        let refused = reader.picture("one", &png(3, 2)).await.unwrap_err();
        assert!(refused.contains("takes no pictures"), "{refused}");
    }

    let turn = reader.enqueue("/busy hold").await;
    reader.stands(turn, ClientMessageState::Sent).await;
    // One whose picture is gone when its turn comes holds up none behind it.
    let lost = if takes_pictures {
        let folder = session.run.launch_dir.clone().expect("its launch folder");
        let files = || -> Vec<PathBuf> {
            std::fs::read_dir(folder.join("pictures"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect()
        };
        let before = files();
        reader.picture("gone", &png(2, 2)).await.unwrap();
        let lost = reader.enqueue_with("lost", &["gone"]).await.unwrap();
        for file in files().iter().filter(|file| !before.contains(file)) {
            std::fs::remove_file(file).unwrap();
        }
        Some(lost)
    } else {
        None
    };
    let kept = reader.enqueue("kept").await;
    let taken = reader.enqueue("taken back").await;
    for id in [kept, taken] {
        assert_eq!(
            reader.stands(id, ClientMessageState::Queued).await,
            Some(MessageWait::Working)
        );
    }
    if takes_pictures {
        // Taken back, it takes its picture with it.
        let folder = session.run.launch_dir.clone().expect("its launch folder");
        let kept_there = || std::fs::read_dir(folder.join("pictures")).unwrap().count();
        let sent = kept_there();
        reader.picture("two", &png(2, 2)).await.unwrap();
        let pictured = reader.enqueue_with("", &["two"]).await.unwrap();
        assert_eq!(kept_there(), sent + 1);
        assert!(reader.cancel(pictured).await);
        assert_eq!(kept_there(), sent);
    }
    assert!(reader.cancel(taken).await);
    reader.stands(taken, ClientMessageState::Cancelled).await;
    assert!(!reader.cancel(taken).await, "taken back already");
    world.press(&session, "/idle\r").await;
    reader.stands(kept, ClientMessageState::Sent).await;
    assert!(!reader.cancel(kept).await, "it was typed");
    if let Some(lost) = lost {
        reader.stands(lost, ClientMessageState::Dropped).await;
    }
    world
        .until("the kept message to be a turn", &session, |run| {
            run.prompts
                .iter()
                .any(|prompt| is_line(prompt, "kept"))
                .then_some(())
        })
        .await;

    let turn = reader.enqueue("/busy hold").await;
    reader.stands(turn, ClientMessageState::Sent).await;
    let never = reader.enqueue("never typed").await;
    reader.stands(never, ClientMessageState::Queued).await;
    reader
        .client
        .request::<SessionClose>(&CloseSessionRequest {
            id: session.id(),
            force: true,
        })
        .await
        .expect("the session is closed");
    reader.stands(never, ClientMessageState::Dropped).await;
    let refused = reader
        .client
        .request::<SessionEnqueue>(&EnqueueMessageRequest {
            host_session_id: session.id(),
            text: "too late".to_owned(),
            pictures: Vec::new(),
            once: None,
        })
        .await
        .expect_err("an ended session takes nothing");
    assert!(refused.message.contains("has ended"), "{refused:?}");
    let again = reader.enqueue_once("what is said", &[1; 16]).await;
    assert_eq!(again, Ok(first), "sent before it ended");
    let run = world.reread(&session);
    let said = |prompt: &&String| is_line(prompt, "what is said");
    assert_eq!(run.prompts.iter().filter(said).count(), 1);
    for text in ["taken back", "never typed", "lost"] {
        assert!(
            !run.prompts.iter().any(|prompt| is_line(prompt, text)),
            "{text:?} was typed: {:?}",
            run.prompts
        );
    }
    host.stop(HostStopReason::Stop).await;
}

/// One queued message is given to the agent during the turn it waits for,
/// before the one ahead of it, which stays in its place. It is entered once,
/// and told once in the conversation. An agent that takes none then says so of
/// no message, and is given it after the turn.
pub async fn message_given_during_a_turn<S: Subject>() {
    let world = World::<S>::new();
    let read = world.backend().live_conversations().is_some();
    let host = world.host().await;
    let session = world
        .launch(world.launch_request(
            &world.project("given now"),
            "given now",
            RULED,
            PermissionMode::BypassPermissions,
        ))
        .await;
    let mut reader = Reader::follow(&world, &session).await;
    let turn = reader.enqueue("/busy hold").await;
    reader.stands(turn, ClientMessageState::Sent).await;
    let ahead = reader.enqueue("ahead of it").await;
    let now = reader.enqueue("read this now").await;
    assert_eq!(
        reader.stands(now, ClientMessageState::Queued).await,
        Some(MessageWait::Working)
    );
    let input = world.backend().input().expect("it takes typed turns");
    let Some(keys) = input.during_turn else {
        assert!(!reader.send_now(now).await);
        assert!(reader.messages.iter().all(|message| !message.can_send_now));
        host.stop(HostStopReason::Stop).await;
        return;
    };
    reader
        .until("both to say that they can be sent now", |reader| {
            let can = |id| {
                let mut messages = reader.messages.iter();
                messages.any(|message| message.id == id && message.can_send_now)
            };
            (can(ahead) && can(now)).then_some(())
        })
        .await;

    assert!(reader.send_now(now).await);
    reader.stands(now, ClientMessageState::Sent).await;
    let entered = |run: &Run| run.queued.iter().any(|line| is_line(line, "read this now"));
    let joined = |run: &Run| run.joined.iter().any(|line| is_line(line, "read this now"));
    world
        .until("the message to reach the turn", &session, |run| {
            (entered(run) && (keys.read_now.is_none() || joined(run))).then_some(())
        })
        .await;
    assert!(!reader.send_now(now).await, "typed already");
    reader.stands(ahead, ClientMessageState::Queued).await;

    world.press(&session, "/idle\r").await;
    reader.stands(ahead, ClientMessageState::Sent).await;
    let run = world
        .until("the one ahead to be a turn", &session, |run| {
            run.prompts
                .iter()
                .any(|prompt| is_line(prompt, "ahead of it"))
                .then(|| run.clone())
        })
        .await;
    assert!(joined(&run), "{:?}", run.joined);
    assert_eq!(run.joined.len(), 1);
    let given: Vec<&str> = run
        .received
        .iter()
        .map(|line| line.trim())
        .skip_while(|line| *line != "/busy hold")
        .filter(|line| !line.starts_with('/'))
        .collect();
    assert_eq!(given, ["read this now", "ahead of it"], "each entered once");
    if read {
        reader.said("ahead of it").await;
        let told = reader.conversation.blocks.iter().filter(|block| {
            matches!(&block.body, BlockBody::User { text } if text.trim() == "read this now")
        });
        assert_eq!(told.count(), 1);
    }
    host.stop(HostStopReason::Stop).await;
}

/// A picture is sent with a text as one turn: the conversation shows both,
/// and never the path the picture was typed as.
async fn a_picture_is_sent(reader: &mut Reader) {
    let picture = png(3, 2);
    let refused = reader.picture("page", b"<html></html>").await.unwrap_err();
    assert!(refused.contains("not a PNG"), "{refused}");
    let refused = reader.enqueue_with("look at this", &["one"]).await;
    assert!(refused.unwrap_err().contains("Send it again"));

    reader.picture("one", &picture).await.unwrap();
    let sent = reader.enqueue_with("look at this", &["one"]).await.unwrap();
    reader.stands(sent, ClientMessageState::Sent).await;
    let listed = reader.messages.iter().find(|message| message.id == sent);
    assert_eq!(listed.unwrap().pictures, ["one"]);
    let block = reader.pictured("look at this").await;
    assert_eq!(block.pictures.len(), 1);
    assert_eq!(block.pictures[0].media_type, "image/png");
    let shown = reader
        .client
        .request::<ConversationPicture>(&ConversationPictureRequest {
            host_session_id: reader.session.host_session_id,
            block_id: block.id,
            index: 0,
            offset: 0,
        })
        .await
        .expect("the picture");
    assert_eq!(shown.media_type, "image/png");
    assert_eq!(shown.body.0, picture);

    // With no words too.
    for id in ["left", "right"] {
        reader.picture(id, &picture).await.unwrap();
    }
    let alone = reader.enqueue_with("", &["left", "right"]).await.unwrap();
    reader.stands(alone, ClientMessageState::Sent).await;
    assert_eq!(reader.pictured("").await.pictures.len(), 2);
}

/// A session whose agent begins another conversation under the same process
/// sends its reader a reset, and the new conversation's blocks after it.
pub async fn conversation_moved<S: Subject>() {
    let Some(another) = S::BEGINS_ANOTHER else {
        return skipped::<S>(
            "a session that moves to a new conversation",
            "its fake has no command that begins one",
        );
    };
    let world = World::<S>::new();
    let host = world.host().await;
    let session = world
        .start(world.request(&world.project("moved"), "moved"))
        .await;
    let mut reader = Reader::follow(&world, &session).await;
    assert_eq!(reader.conversation.state, ConversationState::None);
    reader.enqueue("before the move").await;
    reader.said("before the move").await;
    let first = reader.conversation.conversation_id.clone();
    let resets = reader.resets;

    reader.enqueue(another).await;
    reader.enqueue("after the move").await;
    reader.said("after the move").await;
    assert!(reader.resets > resets, "the move is a reset");
    assert_ne!(reader.conversation.conversation_id, first);
    assert!(
        !reader.conversation.blocks.iter().any(|block| matches!(
            &block.body,
            BlockBody::User { text } if text.contains("before")
        )),
        "{:?}",
        reader.conversation.blocks
    );
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Each of Floti's tool families
// ---------------------------------------------------------------------------

/// What the desktop's window declares: a terminal, a browser pane and its
/// views.
const WINDOW: &[&str] = &["terminal", "browser", "files", "pluginPages", "desktop"];
const BROWSER_CALLS: u64 = 40;
const DESKTOP_CALLS: u64 = 41;

/// A plugin whose one tool says who called it.
const PLUGIN_TOOLS: &str = r#"
floti.tools.handle("whoami", (args, { session }) => JSON.stringify({ name: session.name }));
"#;

fn plugin_manifest() -> Value {
    json!({
        "apiVersion": 2,
        "id": "notes",
        "name": "Notes",
        "version": "1.0.0",
        "background": "bg.js",
        "agent": {
            "instructions": "The user's notes.",
            "tools": {
                "whoami": {
                    "description": "Says who is calling.",
                    "inputSchema": { "type": "object" },
                    "readOnly": true
                }
            }
        }
    })
}

/// A tool result with one block of text.
fn said(text: &str) -> Payload {
    to_payload(&json!({ "content": [{ "type": "text", "text": text }] })).expect("a tool result")
}

/// The next call on `subscription` that `window` is sent.
async fn window_call<T: DeserializeOwned>(window: &mut TestClient, subscription: u64) -> T {
    loop {
        match window.next(PATIENCE).await {
            Some(Message::Event(event)) if event.subscription == subscription => {
                return from_payload(&event.payload).expect("a tool call");
            }
            Some(_) => {}
            None => panic!("no call on subscription {subscription} within {PATIENCE:?}"),
        }
    }
}

/// The agent calls a tool of each family it was given, under the family's
/// own name and with the session's token: the sessions, agents and artifacts
/// families the host answers, the browser and desktop families the window answers,
/// and a plugin's.
pub async fn every_tool_family<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    let mut window = TestClient::connect(&world.endpoint, WINDOW).await;
    window
        .request::<WriteSettings>(&HostSettingsPatch {
            browser_mcp: Some(true),
            desktop_mcp: Some(true),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("the settings are written");
    window
        .subscribe_quietly(BROWSER_CALLS, AgentBrowserCalls::NAME)
        .await;
    window
        .subscribe_quietly(DESKTOP_CALLS, AgentDesktopCalls::NAME)
        .await;
    let plugin = world.dirs.plugin_folder(
        "plugin notes",
        &plugin_manifest().to_string(),
        &[("bg.js", PLUGIN_TOOLS)],
    );
    let added = window
        .request::<PluginsAdd>(&PluginAddRequest::on(text(&plugin)))
        .await
        .expect("the plugin is added");
    assert_eq!(added.error, None, "{:#?}", added.plugins);
    // Messages are handled in order: once this is answered, the window's
    // subscriptions are in.
    window
        .request::<SessionList>(&())
        .await
        .expect("the sessions are listed");

    let mut request = world.request(&world.project("tools"), "tools");
    request.permission_mode = Some(PermissionMode::BypassPermissions);
    let session = world.start(request).await;
    let families: Vec<&str> = session.run.servers.keys().map(String::as_str).collect();
    for family in [
        "floti-agents",
        "floti-artifacts",
        "floti-browser",
        "floti-desktop",
        "floti-plugin-notes",
        "floti-sessions",
    ] {
        assert!(families.contains(&family), "{family} in {families:?}");
    }
    let token = &session.route("floti-sessions").1;
    for (family, (_, given)) in &session.run.servers {
        assert_eq!(given, token, "{family} is given the session's one token");
    }

    let calls: [(&str, &str, Value); 6] = [
        ("floti-sessions", "sessions_list", json!({})),
        ("floti-agents", "agents_list", json!({})),
        ("floti-artifacts", "artifact_find", json!({})),
        ("floti-browser", "browser_tabs", json!({})),
        (
            "floti-desktop",
            "desktop_open",
            json!({ "view": "history", "search": "contract" }),
        ),
        ("floti-plugin-notes", "whoami", json!({})),
    ];
    for (family, tool, arguments) in calls {
        let at = world.reread(&session).tool_calls.len();
        world
            .type_line(&session, &format!("/mcp {family} {tool} {arguments}"))
            .await;
        match family {
            "floti-browser" => {
                let call: AgentBrowserToolCall = window_call(&mut window, BROWSER_CALLS).await;
                assert_eq!((call.session, call.tool.as_str()), (session.id(), tool));
                window
                    .request::<AgentBrowserAnswer>(&AgentBrowserToolAnswer {
                        call_id: call.call_id,
                        outcome: AgentBrowserOutcome::Done {
                            value: said("no tabs"),
                        },
                    })
                    .await
                    .expect("the window's answer is taken");
            }
            "floti-desktop" => {
                let call: AgentDesktopToolCall = window_call(&mut window, DESKTOP_CALLS).await;
                assert_eq!((call.session, call.tool.as_str()), (session.id(), tool));
                window
                    .request::<AgentDesktopAnswer>(&AgentDesktopToolAnswer {
                        call_id: call.call_id,
                        outcome: AgentDesktopOutcome::Done {
                            value: said("Opened History."),
                        },
                    })
                    .await
                    .expect("the window's answer is taken");
            }
            _ => {}
        }
        let called = world
            .until(&format!("{family} to answer {tool}"), &session, |run| {
                let call = run.tool_calls.get(at)?;
                call.is_error.is_some().then(|| call.clone())
            })
            .await;
        assert_eq!(
            (called.server.as_str(), called.tool.as_str()),
            (family, tool)
        );
        let answer = called.text.unwrap_or_default();
        assert_eq!(called.is_error, Some(false), "{family} {tool}: {answer}");
        match family {
            "floti-browser" => assert_eq!(answer, "no tabs"),
            "floti-desktop" => assert_eq!(answer, "Opened History."),
            "floti-plugin-notes" => {
                let said: Value = serde_json::from_str(&answer).expect("the handler's JSON");
                assert_eq!(said["name"], session.record.name.as_str());
            }
            _ => assert!(!answer.is_empty(), "{family} {tool} answered nothing"),
        }
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// A child given a task and stopped
// ---------------------------------------------------------------------------

/// A task over several lines holding the characters a command line on
/// Windows treats specially: quotes, `%`, `&`, `^` and a trailing backslash.
const QUOTED_TASK: &str = "Reply with \"ready\" and nothing else.\nIt's 100% a launch check & no %PATH% ^ here.\nEnds in C:\\dir\\";

/// A parent on the backend starts a child on it with a task, which is its
/// first turn, intact over several lines and through quotes and `%`; the
/// child runs in the mode a child with nobody at its terminal runs in on
/// this backend; a text sent to it arrives as one paste
/// and its agent's own submit key, an interrupting send presses its own stop
/// key first, and a stop ends it.
pub async fn child_given_a_task_and_stopped<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    let backend = world.backend();
    let parent = world
        .start(world.request(&world.project("family"), "parent"))
        .await;
    parent
        .agents(
            "agents_start",
            json!({ "task": QUOTED_TASK, "name": "kid", "backend": S::ID }),
        )
        .await
        .done();
    let child = world.child_of(&parent, "kid", &[]).await;
    assert_eq!(child.record.backend, BackendId::new(S::ID));
    assert_eq!(started_with(&world, &child).await, QUOTED_TASK);

    // Nobody is at its terminal, so it runs in the mode that asks nobody.
    let unattended = backend.unattended_mode().map(|mode| {
        serde_json::to_value(mode)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    });
    assert_eq!(world.row_text(child.id(), "permission_mode"), unattended);
    if backend.hook().is_some() {
        let folder = child.run.launch_dir.clone().expect("its launch folder");
        let rules =
            LaunchRules::from_json(&std::fs::read_to_string(folder.join(RULES_FILE)).unwrap())
                .unwrap();
        assert_eq!(Some(rules.mode), backend.unattended_mode());
        assert_eq!(
            rules.decide(&Action::Write {
                path: text(&folder.join(RULES_FILE))
            }),
            Decision::Deny
        );
    }

    // A paste and the key after it that reach a child before it reads its
    // terminal arrive in one read and are taken as one paste.
    world
        .until("the child to read its terminal", &child, |run| {
            run.listening.then_some(())
        })
        .await;
    let keys = backend.input().expect("an agent takes turns");
    let text = "first line\nsecond line\n\nfourth line";
    parent
        .agents("agents_send", json!({ "child": "kid", "text": text }))
        .await
        .done();
    let run = world
        .until("the child to take the turn", &child, |run| {
            run.prompts
                .iter()
                .any(|prompt| prompt.trim_end() == text)
                .then(|| run.clone())
        })
        .await;
    // One paste, whole. Its submit key came in a read of its own or, read
    // with the paste, was pressed once more: the agent's own either way.
    assert_eq!(
        run.pastes.last().map(|(pasted, _)| pasted.as_str()),
        Some(text)
    );
    assert_eq!(
        run.submit_keys.last().map(String::as_bytes),
        Some(&keys.submit[..])
    );

    // A turn that runs until it is stopped, then a send that interrupts it.
    parent
        .agents(
            "agents_send",
            json!({ "child": "kid", "text": "/busy hold" }),
        )
        .await
        .done();
    world
        .until("the child to begin the held turn", &child, |run| {
            run.received
                .iter()
                .any(|line| is_line(line, "/busy hold"))
                .then_some(())
        })
        .await;
    let sent = parent
        .agents(
            "agents_send",
            json!({ "child": "kid", "text": "do this instead", "interrupt": true }),
        )
        .await
        .done();
    assert_eq!(sent["interrupted"], true, "{sent}");
    let run: Run = world
        .until("the child to take the text after the stop", &child, |run| {
            run.prompts
                .last()
                .is_some_and(|line| line.trim_end() == "do this instead")
                .then(|| run.clone())
        })
        .await;
    assert_eq!(run.interrupts, 1);
    // The stop key came first: the text reached a child with no turn
    // running, and was never held behind the held one.
    assert!(
        !run.queued
            .iter()
            .any(|line| is_line(line, "do this instead")),
        "{:?}",
        run.queued
    );

    parent
        .agents("agents_stop", json!({ "child": "kid" }))
        .await
        .done();
    world.gone(&child).await;
    eventually("the child's row to end", || {
        (world.row_text(child.id(), "status").as_deref() != Some("running")).then_some(())
    })
    .await;
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// A child from an agent file, under a parent on Claude Code
// ---------------------------------------------------------------------------

/// A session on Claude Code starts a child from a Floti agent whose backend
/// line names the backend under test, giving it the model and effort
/// [`choice`] picks for it; the child runs on that backend in its unattended
/// mode with that model and effort, takes its task and a text sent to it as
/// turns, its parent's wait hears of it, and a stop ends it. The parent is
/// Claude Code's own fake, beside the backend under test, or the backend
/// itself when that is Claude Code.
pub async fn child_from_an_agent_file<S: Subject>() {
    let world = World::<S>::new();
    let claude = ClaudeCode::new(&world.dirs);
    let beside = if S::ID == ClaudeCode::ID {
        Vec::new()
    } else {
        vec![claude.backend()]
    };
    let host = world.host_with(beside).await;
    let backend = world.backend();
    let mut request = world.request(&world.project("family"), "parent");
    request.backend = Some(BackendId::new(ClaudeCode::ID));
    let parent = world.start_on(&claude, request).await;
    assert_eq!(parent.record.backend, BackendId::new(ClaudeCode::ID));

    // A fake whose hook names its conversation may be read between that
    // hook and its recording the task it was started with; a slow hook
    // makes that the order every time.
    let slowed = world.subject.hook_delay();
    if let Some(delay) = &slowed {
        std::fs::write(delay, "1000").expect("slow the child's hooks");
    }
    parent
        .agents(
            "agents_start",
            json!({ "task": "first task", "name": "kid", "agent": CHOOSING }),
        )
        .await
        .done();
    let child = world.child_of(&parent, "kid", &[]).await;
    assert_eq!(child.record.backend, BackendId::new(S::ID));
    assert_eq!(started_with(&world, &child).await, "first task");
    if let Some(delay) = &slowed {
        std::fs::remove_file(delay).expect("let the child's hooks run at speed");
    }
    let (model, effort) = choice(backend.as_ref());
    assert_eq!(child.run.model, model);
    assert_eq!(child.run.effort, effort.as_ref().map(effort_word));
    let unattended = backend.unattended_mode().map(|mode| {
        serde_json::to_value(mode)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    });
    assert_eq!(world.row_text(child.id(), "permission_mode"), unattended);

    world
        .until("the child to read its terminal", &child, |run| {
            run.listening.then_some(())
        })
        .await;
    parent
        .agents(
            "agents_send",
            json!({ "child": "kid", "text": "second task" }),
        )
        .await
        .done();
    world
        .until("the child to take the text sent to it", &child, |run| {
            run.prompts
                .iter()
                .any(|prompt| is_line(prompt, "second task"))
                .then_some(())
        })
        .await;
    // The child reports to its parent through its own floti-agents tools,
    // which is news on every backend; a turn's end alone is news only where
    // a pass happens to see the turn at work.
    let report = json!({ "state": "done", "text": "all done" });
    parent
        .agents(
            "agents_send",
            json!({ "child": "kid", "text": format!("/mcp floti-agents agents_report {report}") }),
        )
        .await
        .done();
    // Each wait answers the news it has; the parent waits again, as a parent
    // does, until its child's report is among it.
    let deadline = tokio::time::Instant::now() + PATIENCE;
    let mut heard = Vec::new();
    while !heard
        .iter()
        .any(|news: &Value| news.to_string().contains("all done"))
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the child's report within {PATIENCE:?}; heard {heard:?}"
        );
        heard.push(
            parent
                .agents("agents_wait", json!({ "children": ["kid"] }))
                .await
                .done(),
        );
    }

    parent
        .agents("agents_stop", json!({ "child": "kid" }))
        .await
        .done();
    world.gone(&child).await;
    eventually("the child's row to end", || {
        (world.row_text(child.id(), "status").as_deref() != Some("running")).then_some(())
    })
    .await;
    host.stop(HostStopReason::Stop).await;
}

/// The task `child` was started with, once its fake has recorded it: a fake
/// records its run when it starts and the task it was given after that, so
/// a run read as soon as the child is known may not hold it yet.
async fn started_with<S: Subject>(world: &World<S>, child: &Session) -> String {
    world
        .until(
            "the child to record the task it was started with",
            child,
            |run| run.opening_prompt.clone(),
        )
        .await
}

// ---------------------------------------------------------------------------
// A model and an effort, and the tested range
// ---------------------------------------------------------------------------

/// `effort` as a launch and the agents' own options spell it.
fn effort_word(effort: &EffortLevel) -> String {
    effort.as_str().to_owned()
}

/// A launch in `folder` named `name` that names no agent.
fn plain_launch<S: Subject>(world: &World<S>, folder: &Path, name: &str) -> LaunchSessionRequest {
    let mut request = world.launch_request(folder, name, BRIEFED, PermissionMode::Manual);
    request.agent = None;
    request
}

/// A model and an effort the backend offers reach its agent, spelled as its
/// own options take them, from each place a launch takes them: the
/// launcher's choice, a profile and a Floti agent. Where the backend has a
/// model that lacks one of its levels, the launcher choosing that model with
/// that level launches the model with no effort (the host narrows a
/// launcher's choice to what the model takes); a profile or an agent giving
/// that pair is refused before anything starts, in a sentence naming both.
pub async fn model_and_effort<S: Subject>() {
    let world = World::<S>::new();
    let backend = world.backend();
    let (model, effort) = choice(backend.as_ref());
    if model.is_none() && effort.is_none() {
        return skipped::<S>("a model and an effort", "it offers neither");
    }
    let host = world.host().await;
    let folder = world.project("choices");
    let reached = |session: &Session, from: &str| {
        assert_eq!(session.run.model, model, "the model from {from}");
        assert_eq!(
            session.run.effort,
            effort.as_ref().map(effort_word),
            "the effort from {from}"
        );
    };

    let mut chosen = plain_launch(&world, &folder, "chosen");
    chosen.chosen = Some(LaunchChoices {
        model: model.clone(),
        effort: effort.clone(),
    });
    reached(&world.launch(chosen).await, "the launcher");

    let profile = world.profile_choosing(
        "choosing",
        &world.work.clone(),
        model.as_deref(),
        effort.clone(),
    );
    let mut profiled = plain_launch(&world, &folder, "profiled");
    profiled.profile_id = Some(profile);
    reached(&world.launch(profiled).await, "a profile");

    let as_agent = world.launch_request(&folder, "as agent", CHOOSING, PermissionMode::Manual);
    reached(&world.launch(as_agent).await, "a Floti agent");

    match lacking(backend.as_ref()) {
        None => skipped::<S>(
            "an effort a model lacks",
            "every model it offers takes every level it has",
        ),
        Some((narrow, level)) => {
            // Refused by name, and nothing started, from wherever the pair
            // comes.
            let refused = async |request: LaunchSessionRequest, from: &str| {
                let runs = world.subject.runs().len();
                let answer = world
                    .client()
                    .await
                    .request::<SessionLaunch>(&request)
                    .await;
                let said = format!("{answer:?}");
                assert!(answer.is_err(), "refused from {from}: {said}");
                assert!(
                    said.contains(&narrow) && said.contains(&effort_word(&level)),
                    "{from}: {said}"
                );
                assert_eq!(
                    world.subject.runs().len(),
                    runs,
                    "nothing started from {from}"
                );
            };
            // The launcher's pair is narrowed: the model, and no effort, as
            // nothing under it gives one the model takes.
            let mut chosen = plain_launch(&world, &folder, "narrowed");
            chosen.chosen = Some(LaunchChoices {
                model: Some(narrow.clone()),
                effort: Some(level.clone()),
            });
            let launched = world
                .client()
                .await
                .request::<SessionLaunch>(&chosen)
                .await
                .expect("it launches");
            let said = launched.warnings.join(" ");
            assert!(said.contains(&effort_word(&level)), "{said}");
            let narrowed = world.session_of(launched.session, &[]).await;
            assert_eq!(narrowed.run.model.as_deref(), Some(narrow.as_str()));
            assert_eq!(narrowed.run.effort, None, "the effort the model lacks");

            let profile = world.profile_choosing(
                "lacking",
                &world.work.clone(),
                Some(&narrow),
                Some(level.clone()),
            );
            let mut profiled = plain_launch(&world, &folder, "refused by its profile");
            profiled.profile_id = Some(profile);
            refused(profiled, "a profile").await;

            let as_agent =
                world.launch_request(&folder, "refused as agent", LACKING, PermissionMode::Manual);
            refused(as_agent, "a Floti agent").await;
        }
    }
    host.stop(HostStopReason::Stop).await;
}

/// An agent that reports a version past its backend's tested range is
/// launched with no warning about the version, and runs.
pub async fn untested_version<S: Subject>() {
    let world = World::<S>::new();
    let Some(range) = world.backend().tested_range() else {
        return skipped::<S>(
            "a version outside the tested range",
            "it has no tested range",
        );
    };
    let past = range.below.to_string();
    world.subject.report_version(&past);
    let host = world.host().await;
    let launched = world
        .client()
        .await
        .request::<SessionLaunch>(&plain_launch(
            &world,
            &world.project("untested"),
            "untested",
        ))
        .await
        .unwrap_or_else(|err| panic!("{} launches past its range: {err:?}", S::ID));
    assert!(
        !launched
            .warnings
            .iter()
            .any(|warning| warning.contains(&past) || warning.contains("tested")),
        "{:?}",
        launched.warnings
    );
    world.session_of(launched.session, &[]).await;
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// A message the child reads late
// ---------------------------------------------------------------------------

/// A parent's child that has taken its task and is in a turn held open
/// (`/busy hold`), and that child.
async fn child_in_a_held_turn<S: Subject>(world: &World<S>, name: &str) -> (Session, Session) {
    let parent = world
        .start(world.request(&world.project(name), "parent"))
        .await;
    parent
        .agents(
            "agents_start",
            json!({ "task": "first task", "name": "kid", "backend": S::ID }),
        )
        .await
        .done();
    let child = world.child_of(&parent, "kid", &[]).await;
    world
        .until("the child to read its terminal", &child, |run| {
            run.listening.then_some(())
        })
        .await;
    parent
        .agents(
            "agents_send",
            json!({ "child": "kid", "text": "/busy hold" }),
        )
        .await
        .done();
    world
        .until("the child to begin the held turn", &child, |run| {
            run.received
                .iter()
                .any(|line| is_line(line, "/busy hold"))
                .then_some(())
        })
        .await;
    (parent, child)
}

/// A parent whose agent keeps a long call open waits on its child in one call,
/// for as long as the child works. A message for the parent ends the wait and is
/// its next turn, and so does a person's key. The agent's stop key leaves no
/// wait behind: the news that comes after it goes to the next one.
pub async fn wait_that_holds_up_a_turn<S: Subject>() {
    let world = World::<S>::new();
    if !world.backend().tool_support().keeps_long_calls {
        return skipped::<S>(
            "a wait that holds up a turn",
            "it does not keep a long call open",
        );
    }
    let host = world.host().await;
    let (parent, child) = child_in_a_held_turn(&world, "waited on").await;
    let mut client = world.client().await;
    client.subscribe_on(ACTIVITY, "session:activity").await;
    let answered = async |at: usize, why: &str| {
        world
            .until(
                &format!("the wait to be answered at {why}"),
                &parent,
                |run| run.tool_calls.get(at)?.text.clone(),
            )
            .await
    };
    let wait = async || {
        let at = world.reread(&parent).tool_calls.len();
        world
            .type_line(&parent, r#"/mcp floti-agents agents_wait {"for":"all"}"#)
            .await;
        world
            .until("the wait to be called", &parent, |run| {
                run.tool_calls.get(at).map(drop)
            })
            .await;
        at
    };

    let at = wait().await;
    client
        .request::<SessionEnqueue>(&EnqueueMessageRequest {
            host_session_id: parent.id(),
            text: "how is it going".into(),
            pictures: Vec::new(),
            once: None,
        })
        .await
        .expect("the message is queued");
    let said = answered(at, "a message").await;
    assert!(
        said.contains("A message waits for your turn to end"),
        "{said}"
    );
    assert!(said.contains("Still working: kid."), "{said}");
    world
        .until("the message to be the next turn", &parent, |run| {
            run.prompts
                .iter()
                .any(|prompt| is_line(prompt, "how is it going"))
                .then_some(())
        })
        .await;

    let at = wait().await;
    // A key typed before the host has the wait does not end it, so a person
    // keeps typing until it is answered.
    let deadline = std::time::Instant::now() + PATIENCE;
    let said = loop {
        world.press(&parent, "x\x7f").await;
        if let Some(said) = world.reread(&parent).tool_calls[at].text.clone() {
            break said;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "a key did not end the wait within {PATIENCE:?}"
        );
    };
    assert!(said.contains("typed into your terminal"), "{said}");

    let at = wait().await;
    let interrupts = world.reread(&parent).interrupts;
    // The agent notes its call before the host has read that it is in a turn,
    // and until then there is none to stop and nothing is pressed.
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        let stopped = client
            .request::<SessionInterrupt>(&SessionInterruptRequest {
                host_session_id: parent.id(),
            })
            .await
            .expect("an agent with a stop key");
        if stopped.interrupted {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the host knew of no turn within {PATIENCE:?}"
        );
    }
    world
        .until("the stop key to end the turn", &parent, |run| {
            (run.interrupts > interrupts).then_some(())
        })
        .await;
    assert_eq!(world.reread(&parent).tool_calls[at].text, None);
    world.type_line(&child, "/idle all done").await;
    let at = wait().await;
    let said = answered(at, "news after a stop").await;
    assert!(said.contains("kid"), "{said}");
    assert!(!said.contains("Nothing new"), "{said}");
    host.stop(HostStopReason::Stop).await;
}

/// Waits until `child` has taken `text` as its last turn, and says that the
/// hold made it read the paste and its submit key together: otherwise the
/// scenario did not test what it means to. The key read with the paste is a
/// line break at its end, so the turn is compared without trailing ones.
async fn took_after_one_read<S: Subject>(world: &World<S>, child: &Session, text: &str) -> Run {
    // Waited on here rather than through `until`, so that a child that never
    // takes the turn says what reached it.
    let deadline = tokio::time::Instant::now() + PATIENCE;
    let run = loop {
        let run = world.reread(child);
        if run
            .prompts
            .last()
            .is_some_and(|line| line.trim_end() == text)
        {
            break run;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the child to take {text:?} as a turn within {PATIENCE:?}; pastes {:?}, submit keys {:?}, received {:?}, prompts {:?}",
            run.pastes,
            run.submit_keys,
            run.received,
            run.prompts
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    assert!(
        run.pastes.contains(&(text.to_owned(), true)),
        "the paste and its submit key were not read together: {:?}",
        run.pastes
    );
    run
}

/// A message queued behind a turn is typed the moment the turn ends; a child
/// a loaded machine has not yet scheduled reads the paste and its submit key
/// in one read, and the message is still its next turn, whole.
pub async fn message_read_late<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    let (parent, child) = child_in_a_held_turn(&world, "read-late").await;
    let text = "first line\nsecond line";
    let hold = world.subject.reading_hold();
    std::fs::write(&hold, "").expect("hold the child's reading");
    parent
        .agents("agents_send", json!({ "child": "kid", "text": text }))
        .await
        .done();
    world.type_line(&child, "/idle").await;
    world.typed(&child, text).await;
    world.held(&hold).await;
    std::fs::remove_file(&hold).expect("let the child read");

    let run = took_after_one_read(&world, &child, text).await;
    assert_eq!(
        run.prompts
            .iter()
            .filter(|line| line.trim_end() == text)
            .count(),
        1
    );
    host.stop(HostStopReason::Stop).await;
}

/// A message that interrupts a turn is typed after the stop key, while the
/// child is still on its way back to its prompt; read there with its submit
/// key, it is still the child's next turn, whole.
pub async fn interrupt_read_late<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    let (parent, child) = child_in_a_held_turn(&world, "interrupt-late").await;
    let hold = world.subject.reading_hold();
    std::fs::write(&hold, "").expect("hold the child's reading");
    let sent = parent
        .agents(
            "agents_send",
            json!({ "child": "kid", "text": "do this instead", "interrupt": true }),
        )
        .await
        .done();
    assert_eq!(sent["interrupted"], true, "{sent}");
    world.typed(&child, "do this instead").await;
    world.held(&hold).await;
    std::fs::remove_file(&hold).expect("let the child read");

    let run = took_after_one_read(&world, &child, "do this instead").await;
    assert_eq!(run.interrupts, 1);
    host.stop(HostStopReason::Stop).await;
}

/// A child whose status comes from its hook is idle as soon as its turn-end
/// hook says so, before the agent is back at its prompt; a message typed
/// then is read with its submit key, and is still the child's next turn.
pub async fn message_behind_a_slow_turn_end_hook<S: Subject>() {
    let world = World::<S>::new();
    let Some(hold) = world.subject.turn_end_hook_hold() else {
        skipped::<S>(
            "a message behind a slow turn-end hook",
            "its status does not come from its hook",
        );
        return;
    };
    let host = world.host().await;
    let (parent, child) = child_in_a_held_turn(&world, "slow-hook").await;
    let text = "after the slow hook";
    std::fs::write(&hold, "").expect("hold the child's turn-end hook");
    parent
        .agents("agents_send", json!({ "child": "kid", "text": text }))
        .await
        .done();
    world.type_line(&child, "/idle").await;
    world.typed(&child, text).await;
    world.held(&hold).await;
    std::fs::remove_file(&hold).expect("let the hook end");

    took_after_one_read(&world, &child, text).await;
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// A workspace's instructions and skills
// ---------------------------------------------------------------------------

/// The heading of the first section Floti adds for a session given
/// floti-sessions, after everything else a launch is given.
const FLOTI_GUIDE: &str = "# This session's title";

/// A session as [`BRIEFED`] in `project`, from a profile that composes
/// `overlays` in, and the run its fake recorded.
async fn launch_briefed<S: Subject>(
    world: &World<S>,
    project: &Path,
    overlays: &[PathBuf],
) -> (LaunchedSession, Run) {
    let profile = world.profile("layers", project, overlays);
    let mut client = world.client().await;
    let launched = client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            cwd: text(project),
            project_path: None,
            name: Some("layers".to_owned()),
            profile_id: Some(profile),
            permission_mode: None,
            resume: None,
            backend: Some(BackendId::new(S::ID)),
            agent: Some(BRIEFED.to_owned()),
            chosen: None,
            cols: 80,
            rows: 24,
        })
        .await
        .unwrap_or_else(|err| panic!("{} launches: {err:?}", S::ID));
    assert_eq!(launched.session.backend.as_str(), S::ID);
    let session = world.session_of(launched.session.clone(), &[]).await;
    (launched, session.run)
}

/// Every file and its bytes under `root`, links listed and not followed.
fn tree_state(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut state = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if is_link(&path) {
                state.push((path, None));
            } else if path.is_dir() {
                pending.push(path);
            } else {
                state.push((path.clone(), Some(std::fs::read(&path).unwrap())));
            }
        }
    }
    state.sort();
    state
}

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// A skill `name` under `root`'s `<shape>/skills`, and its `SKILL.md`.
fn skill(root: &Path, shape: &str, name: &str, description: &str) -> PathBuf {
    let file = root.join(shape).join("skills").join(name).join("SKILL.md");
    write(
        &file,
        &format!("---\nname: {name}\ndescription: {description}\n---\n\nThe steps.\n"),
    );
    file
}

/// The workspace's instruction files, a project composed in beside it and the
/// repository's own each reach the agent once, outermost first, then the
/// agent's body, then Floti's own guide; the workspace's files are left as
/// they were.
pub async fn workspace_instructions<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    // A workspace with a repository under it, and a project of its own
    // elsewhere composed in beside it.
    let workspace = world.folder("my workspace");
    write(&workspace.join("CLAUDE.md"), "# workspace claude rules\n");
    write(&workspace.join("AGENTS.md"), "# workspace agents rules\n");
    let repo = world.folder("my workspace/repos/acme app");
    write(&repo.join("AGENTS.md"), "# repo agents rules\n");
    write(&repo.join("CLAUDE.md"), "# repo claude rules\n");
    let elsewhere = world.folder("shared tools");
    write(&elsewhere.join("AGENTS.md"), "# tools agents rules\n");
    let before = [&workspace, &elsewhere].map(|folder| tree_state(folder));

    let (_launched, run) =
        launch_briefed(&world, &repo, &[workspace.clone(), elsewhere.clone()]).await;
    let text = &run.instructions;
    let at = |part: &str| {
        assert_eq!(
            text.matches(part).count(),
            1,
            "{} is given {part} once: {text}",
            S::ID
        );
        text.find(part).unwrap()
    };
    let composed = at("# workspace claude rules");
    let workspace_rules = composed.max(at("# workspace agents rules"));
    let tools = at("# tools agents rules");
    let repo_rules = at("# repo claude rules").min(at("# repo agents rules"));
    let body = at(BODY);
    let guide = at(FLOTI_GUIDE);
    // An agent that orders its walk and the launch folder itself is held
    // only to the order within Floti's composed text.
    let in_order = if S::ORDERS_ITS_OWN_INSTRUCTIONS {
        composed < tools && tools < body && body < guide
    } else {
        workspace_rules < repo_rules && tools < body && repo_rules < body && body < guide
    };
    assert!(in_order, "{}'s instructions out of order: {text}", S::ID);
    assert_eq!(
        before,
        [&workspace, &elsewhere].map(|folder| tree_state(folder))
    );
    host.stop(HostStopReason::Stop).await;
}

/// The skills in the workspace's and the project's `.agents/skills` are each
/// usable by name, reaching the real `SKILL.md`: from folders of the launch's
/// own that link to them, or from the skill index, with what each is for.
pub async fn workspace_skills<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    artifacts_switched(&world, false).await;
    let workspace = world.folder("my workspace");
    let plan = skill(&workspace, ".agents", "plan", "Plan a change first.");
    let repo = world.folder("my workspace/repos/acme app");
    let ship = skill(&repo, ".agents", "ship", "Ship what is done.");
    let before = tree_state(&workspace);

    let (launched, run) = launch_briefed(&world, &repo, std::slice::from_ref(&workspace)).await;
    let expected = BTreeMap::from([
        ("plan".to_owned(), resolved(&plan)),
        ("ship".to_owned(), resolved(&ship)),
    ]);
    assert_eq!(run.skills, expected, "{}: {run:?}", S::ID);
    if run.skill_folders.is_empty() {
        // As the index, with what each skill is for.
        assert!(run.instructions.contains("Plan a change first."), "{run:?}");
        assert!(run.instructions.contains("Ship what is done."), "{run:?}");
    } else {
        // As folders of the launch's own, one for each folder that has
        // skills (the workspace and the repository), each a link to the
        // real skills.
        assert_eq!(run.skill_folders.len(), 2, "{run:?}");
        for folder in &run.skill_folders {
            // The agent is handed the host's spelling of its data folder;
            // the temporary folder may be reached through a link (macOS's
            // `/var`) or a short name (Windows' `RUNNER~1`), so both sides
            // are compared resolved.
            assert!(
                resolved(folder).starts_with(resolved(&world.dirs.data)),
                "{folder:?}"
            );
            let skills = folder.join("skills");
            assert!(is_link(&skills), "{} is a link", skills.display());
        }
    }
    assert!(launched.not_taken.is_empty(), "{launched:?}");
    if world.backend().hook().is_some() {
        // The skill and what lies beside it, by each path the agent may name.
        let sandboxed = world
            .backend()
            .capabilities()
            .sandbox_runs_workspace_actions;
        let mut given = vec![plan.clone(), plan.with_file_name("steps.md")];
        given.extend(
            run.skill_folders
                .iter()
                .map(|folder| folder.join("skills").join("plan").join("SKILL.md"))
                .filter(|file| file.is_file()),
        );
        let session = Session {
            record: launched.session.clone(),
            run: run.clone(),
        };
        for file in given {
            let (answer, became) = act(&world, &session, "read", &text(&file)).await;
            assert_eq!(became, Becomes::Ran, "{}: {}", S::ID, file.display());
            // A sandbox that reads without asking has nothing to be answered.
            assert!(
                answer == "allow" || (sandboxed && answer == "none"),
                "{}: {}: {answer}",
                S::ID,
                file.display()
            );
        }
        let beside = text(&workspace.join("notes.md"));
        let (answer, _) = act(&world, &session, "read", &beside).await;
        assert_ne!(answer, "allow", "{}", S::ID);
    }
    assert_eq!(tree_state(&workspace), before);
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// The skill Floti ships
// ---------------------------------------------------------------------------

/// Every folder called `name` under `root`, links not followed.
fn folders_called(name: &str, root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if entry.file_name() == name {
                found.push(path);
            } else if !is_link(&path) && path.is_dir() {
                pending.push(path);
            }
        }
    }
    found
}

/// Switches the artifact tools, as Settings > Agents > Session permissions does.
async fn artifacts_switched<S: Subject>(world: &World<S>, on: bool) {
    let mut client = world.client().await;
    client
        .request::<WriteSettings>(&HostSettingsPatch {
            artifacts: Some(on),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("the settings are written");
}

/// With the artifacts family on, a session started in a plain folder with no
/// profile, a child of it and that child resumed each have the skill by name,
/// written in their own launch folder, the same text; its agent reads it
/// unasked in the strictest mode; and nothing of it is written anywhere else,
/// the project and the agent's own config among it.
pub async fn artifacts_skill<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    let project = world.project("plain work");
    write(&project.join("notes.txt"), "notes\n");
    let before = tree_state(&project);
    let has = |session: &Session| {
        let file = session
            .run
            .skills
            .get(ARTIFACTS)
            .unwrap_or_else(|| panic!("{} has no skill: {:?}", S::ID, session.run))
            .clone();
        let own = session.run.launch_dir.as_deref().map(resolved);
        assert!(
            own.is_none_or(|own| file.starts_with(own)),
            "{} is in the session's own launch folder",
            file.display()
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), ARTIFACTS_SKILL);
        assert!(file.with_file_name("starter.html").is_file());
        file
    };

    let parent = world.start(world.request(&project, "parent")).await;
    has(&parent);

    // Read as the agent reads its skills, in the mode that refuses whatever
    // no rule allows.
    let strict = world
        .launch(world.launch_request(&project, "strict", RULED, PermissionMode::DontAsk))
        .await;
    let file = has(&strict);
    if world.backend().hook().is_some() {
        let (_, became) = act(&world, &strict, "read", &text(&file)).await;
        assert_eq!(became, Becomes::Ran, "{}", S::ID);
    }

    parent
        .agents(
            "agents_start",
            json!({ "task": "first task", "name": "kid", "backend": S::ID }),
        )
        .await
        .done();
    let child = world.child_of(&parent, "kid", &[]).await;
    has(&child);

    if world
        .backend()
        .capabilities()
        .features
        .contains(&BackendFeature::Resume)
    {
        const SAID: &str = "remember this";
        let conversation = child.record.conversation_id.clone().unwrap();
        // Its task may still be being typed in, and what is typed now would
        // join it.
        assert_eq!(started_with(&world, &child).await, "first task");
        world.type_line(&child, SAID).await;
        eventually("the turn to be kept", || {
            world.subject.kept(&conversation, SAID).then_some(())
        })
        .await;
        parent
            .agents("agents_stop", json!({ "child": "kid" }))
            .await
            .done();
        world.gone(&child).await;
        eventually("the child's row to end", || {
            (world.row_text(child.id(), "status").as_deref() != Some("running")).then_some(())
        })
        .await;
        parent
            .agents("agents_start", json!({ "task": "go on", "resume": "kid" }))
            .await
            .done();
        let again = world.child_of(&parent, "kid", &[&child.run]).await;
        assert!(again.run.resumed, "{:?}", again.run);
        has(&again);
    }

    assert_eq!(tree_state(&project), before);
    let written = folders_called(ARTIFACTS, world.dirs.root());
    assert!(!written.is_empty());
    assert!(
        written
            .iter()
            .all(|path| path.starts_with(&world.dirs.data)),
        "{written:?}"
    );
    host.stop(HostStopReason::Stop).await;
}

/// The next artifact `window` is asked to open: for which session, its id and
/// its version.
async fn artifact_opened(window: &mut TestClient) -> (u64, String, u32) {
    let call: AgentDesktopToolCall = window_call(window, DESKTOP_CALLS).await;
    assert_eq!(call.tool, "desktop_open");
    match from_payload(&call.arguments).expect("what to open") {
        DesktopOpen::Artifact { id, version } => (call.session, id, version),
        other => panic!("an artifact, not {other:?}"),
    }
}

/// The agent publishes a page from its own folder without being asked, which
/// opens in the window; it finds it, reads a section, changes a copy and
/// publishes that. A session on another agent changes it again, and the first
/// is refused a change of the version before. A session planning is given no
/// copy. Switched off, the family is gone from the running session and from
/// the next, its skill with it.
pub async fn artifacts_across_sessions<S: Subject>() {
    let world = World::<S>::new();
    let claude = ClaudeCode::new(&world.dirs);
    let on_claude = S::ID == ClaudeCode::ID;
    let beside = if on_claude {
        Vec::new()
    } else {
        vec![claude.backend()]
    };
    let host = world.host_with(beside).await;
    let mut window = TestClient::connect(&world.endpoint, WINDOW).await;
    window
        .subscribe_quietly(DESKTOP_CALLS, AgentDesktopCalls::NAME)
        .await;
    // Once this is answered, the window's subscription is in.
    window
        .request::<SessionList>(&())
        .await
        .expect("the sessions are listed");

    let folder = world.project("reports");
    let repo = GitRepo::init(&folder);
    let long = |name: &str| {
        format!(
            "## {name}\n\n{}\n\n",
            format!("{name} is told. ").repeat(300)
        )
    };
    write(
        &folder.join("sync.md"),
        &format!("# Sync\n\n{}{}", long("Pull"), long("Push")),
    );
    let maker = world.start(world.request(&folder, "maker")).await;
    world
        .type_line(
            &maker,
            "/mcp floti-artifacts artifact_publish {\"path\":\"sync.md\"}",
        )
        .await;
    let said = world
        .until("the publish to be answered", &maker, |run| {
            run.tool_calls.first()?.text.clone()
        })
        .await;
    let id = said
        .strip_prefix("Published ")
        .and_then(|rest| rest.strip_suffix(", version 1."))
        .unwrap_or_else(|| panic!("{}: {said}", S::ID))
        .to_owned();
    assert_eq!(
        artifact_opened(&mut window).await,
        (maker.id(), id.clone(), 1)
    );

    let found = maker
        .artifacts("artifact_find", json!({ "text": "push" }))
        .await
        .unwrap();
    assert_eq!(found, format!("{id} Sync (v1, now)"));
    let outline = maker
        .artifacts("artifact_read", json!({ "id": id }))
        .await
        .unwrap();
    assert!(outline.contains("3. Push ("), "{outline}");
    let section = maker
        .artifacts("artifact_read", json!({ "id": id, "section": "3" }))
        .await
        .unwrap();
    assert!(section.contains("Push is told."), "{section}");
    assert!(!section.contains("Pull"), "{section}");

    // Each change is of a copy in the session's own folder.
    let change = async |session: &Session, folder: &Path, version: u32| {
        let copy = session
            .artifacts("artifact_edit", json!({ "id": id }))
            .await
            .unwrap();
        let path = copy
            .strip_suffix(&format!(", version {version}"))
            .unwrap_or_else(|| panic!("{copy}"));
        assert!(Path::new(path).starts_with(folder), "{copy}");
        let source = std::fs::read_to_string(path).unwrap();
        write(
            Path::new(path),
            &format!("{source}\nBy {}.\n", session.record.name),
        );
        session
            .artifacts(
                "artifact_publish",
                json!({ "path": path, "id": id, "from": version }),
            )
            .await
            .unwrap()
    };
    assert_eq!(
        change(&maker, &folder, 1).await,
        format!("Published {id}, version 2.")
    );
    artifact_opened(&mut window).await;

    // Git is told of the copy's folder by the edit, and of a page made there
    // by its publish.
    let hidden = |repo: &GitRepo| !repo.git(&["status", "--porcelain"]).contains(".floti");
    assert!(hidden(&repo));

    let theirs = world.project("their work");
    let repo = GitRepo::init(&theirs);
    let mut request = world.request(&theirs, "other");
    let other = if on_claude {
        world.start(request).await
    } else {
        request.backend = Some(BackendId::new(ClaudeCode::ID));
        world.start_on(&claude, request).await
    };
    write(&theirs.join(".floti/artifacts/plan/index.md"), "# Plan\n");
    assert!(!hidden(&repo));
    other
        .artifacts(
            "artifact_publish",
            json!({ "path": ".floti/artifacts/plan/index.md" }),
        )
        .await
        .unwrap();
    assert!(hidden(&repo));
    artifact_opened(&mut window).await;
    assert_eq!(
        change(&other, &theirs, 2).await,
        format!("Published {id}, version 3.")
    );
    assert_eq!(
        artifact_opened(&mut window).await,
        (other.id(), id.clone(), 3)
    );
    let refused = maker
        .artifacts(
            "artifact_publish",
            json!({ "path": "sync.md", "id": id, "from": 2 }),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("newest version is 3"), "{refused}");

    if world.backend().hook().is_some() {
        let plans = world.project("plans");
        let planner = world
            .launch(world.launch_request(&plans, "planner", RULED, PermissionMode::Plan))
            .await;
        let refused = planner
            .artifacts("artifact_edit", json!({ "id": id }))
            .await
            .unwrap_err();
        assert!(refused.contains("mode"), "{}: {refused}", S::ID);
        assert!(!plans.join(".floti").exists());
    }

    // With the sessions' views switched off nothing opens: the next to open
    // is what is published once they are on again.
    let views = async |window: &mut TestClient, on: bool| {
        window
            .request::<WriteSettings>(&HostSettingsPatch {
                desktop_mcp: Some(on),
                ..HostSettingsPatch::default()
            })
            .await
            .expect("the settings are written");
    };
    views(&mut window, false).await;
    maker
        .artifacts("artifact_publish", json!({ "path": "sync.md" }))
        .await
        .unwrap();
    views(&mut window, true).await;
    maker
        .artifacts("artifact_publish", json!({ "path": "sync.md", "id": id }))
        .await
        .unwrap();
    assert_eq!(
        artifact_opened(&mut window).await,
        (maker.id(), id.clone(), 4)
    );

    let (url, token) = maker.route(ARTIFACTS);
    assert_eq!(status_of(&url, &token).await, 200);
    artifacts_switched(&world, false).await;
    assert_eq!(status_of(&url, &token).await, 404);
    let without = world.start(world.request(&folder, "without")).await;
    assert!(!without.run.servers.contains_key(ARTIFACTS));
    assert!(!without.run.skills.contains_key(ARTIFACTS));
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// The agent titles its session
// ---------------------------------------------------------------------------

/// The agent calls `session_title` and the session's title, as a window
/// lists it, is the one asked for. A name the person gave the session stays its
/// name: the agent's next title is kept beside it, never in its place.
pub async fn agent_titles_its_session<S: Subject>() {
    let world = World::<S>::new();
    let host = world.host().await;
    let mut window = world.client().await;
    window.subscribe_on(ACTIVITY, "session:activity").await;
    let session = world
        .start(world.request(&world.project("titled"), "titled"))
        .await;

    let titled = agent_titles(
        &world,
        &mut window,
        &session,
        "Agents page: edit and delete",
    )
    .await;
    assert_eq!(titled.label, None, "{titled:?}");
    assert_eq!(
        titled.name, session.record.name,
        "the name is never rewritten"
    );

    let renamed = window
        .request::<SessionRename>(&RenameSessionRequest {
            id: session.id(),
            label: Some("Mine".into()),
        })
        .await
        .expect("the session is renamed");
    assert_eq!(renamed.label.as_deref(), Some("Mine"));
    let titled = agent_titles(&world, &mut window, &session, "Agents page: tests").await;
    assert_eq!(titled.label.as_deref(), Some("Mine"), "{titled:?}");
    host.stop(HostStopReason::Stop).await;
}

/// Has `session`'s agent call `session_title` with `title`, and answers the
/// session's row once `window` has heard of the title and lists it.
async fn agent_titles<S: Subject>(
    world: &World<S>,
    window: &mut TestClient,
    session: &Session,
    title: &str,
) -> SessionRecord {
    let at = world.reread(session).tool_calls.len();
    let arguments = json!({ "title": title });
    world
        .type_line(
            session,
            &format!("/mcp floti-sessions session_title {arguments}"),
        )
        .await;
    let called = world
        .until("floti-sessions to answer session_title", session, |run| {
            let call = run.tool_calls.get(at)?;
            call.is_error.is_some().then(|| call.clone())
        })
        .await;
    assert_eq!(
        (called.server.as_str(), called.tool.as_str()),
        ("floti-sessions", "session_title")
    );
    assert_eq!(called.is_error, Some(false), "{called:?}");
    assert_eq!(
        called.text.as_deref(),
        Some(format!("Titled this session: {title}").as_str())
    );
    // A window lists the sessions again when it hears of their activity;
    // the title has to be in the listing that follows some publication.
    let deadline = std::time::Instant::now() + PATIENCE;
    let mut listed = Vec::new();
    loop {
        let row = window
            .request::<SessionList>(&())
            .await
            .expect("the sessions are listed")
            .into_iter()
            .find(|row| row.id == session.id())
            .expect("the session's row");
        if row.title.as_deref() == Some(title) {
            return row;
        }
        listed.push(row.title);
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match window.next(left).await {
            Some(Message::Event(event)) if event.subscription == ACTIVITY => {}
            Some(_) => {}
            None => panic!(
                "{} never listed the title {title:?}; listed {listed:?}",
                S::ID
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Sessions message each other
// ---------------------------------------------------------------------------

/// Sessions started on their own, each in its own folder, message each other
/// in both directions: two on the backend, and, where it is not Claude Code,
/// each of them and one on Claude Code beside it. Each text arrives as the
/// recipient's next turn under the line naming its sender, and a send that
/// waits answers that it was delivered.
pub async fn peers_message_each_other<S: Subject>() {
    let world = World::<S>::new();
    let claude = ClaudeCode::new(&world.dirs);
    let on_claude = S::ID == ClaudeCode::ID;
    let beside = if on_claude {
        Vec::new()
    } else {
        vec![claude.backend()]
    };
    let host = world.host_with(beside).await;
    let mut sessions = vec![
        world
            .start(world.request(&world.project("peer alpha"), "alpha"))
            .await,
        world
            .start(world.request(&world.project("peer beta"), "beta"))
            .await,
    ];
    let mut pairs = vec![(0, 1), (1, 0)];
    if !on_claude {
        let mut request = world.request(&world.project("peer gamma"), "gamma");
        request.backend = Some(BackendId::new(ClaudeCode::ID));
        sessions.push(world.start_on(&claude, request).await);
        pairs.extend([(0, 2), (2, 0), (1, 2), (2, 1)]);
    }
    // The run of session `index`, read again by its own backend's fake.
    let reread = |index: usize| {
        if index == 2 {
            world.reread_on(&claude, &sessions[index])
        } else {
            world.reread(&sessions[index])
        }
    };
    for index in 0..sessions.len() {
        eventually("the session to read its terminal", || {
            reread(index).listening.then_some(())
        })
        .await;
    }
    for (from, to) in pairs {
        let (sender, recipient) = (&sessions[from], &sessions[to]);
        let text = format!("from {} to {}", sender.record.name, recipient.record.name);
        let sent = sender
            .sessions(
                "sessions_send",
                json!({ "session": recipient.id(), "text": text, "wait": true }),
            )
            .await;
        assert!(!sent.failed, "{} {from} to {to}: {sent:?}", S::ID);
        assert!(
            sent.blocks[0].starts_with(&format!(
                "Delivered to {} (session {})",
                recipient.record.name,
                recipient.id()
            )),
            "{} {from} to {to}: {sent:?}",
            S::ID
        );
        let attributed = format!(
            "Message from {} (session {}), another agent session, not your user:\n\n{text}",
            sender.record.name,
            sender.id()
        );
        eventually("the recipient to take the message", || {
            reread(to)
                .prompts
                .iter()
                .any(|prompt| prompt.trim_end() == attributed)
                .then_some(())
        })
        .await;
        assert_eq!(reread(to).interrupts, 0);
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// A session reads another's conversation
// ---------------------------------------------------------------------------

/// A session reads the conversation of one it did not start, an answer at a
/// time to its beginning, while that runs, once it has ended and as a past
/// session found by what was said in it. One whose agent keeps no record that
/// Floti reads is said to have none.
pub async fn conversation_read_by_another<S: Subject>() {
    let world = World::<S>::new();
    let recorded = world.backend().live_conversations().is_some();
    let host = world.host().await;
    let session = world
        .start(world.request(&world.project("spoken"), "spoken"))
        .await;
    let reader = world
        .start(world.request(&world.project("reading"), "reading"))
        .await;
    if !recorded {
        let read = reader
            .sessions("session_read", json!({ "session": session.id() }))
            .await;
        assert!(read.failed, "{read:?}");
        assert!(read.blocks[0].contains("keeps no conversation"), "{read:?}");
        host.stop(HostStopReason::Stop).await;
        return;
    }

    // More than two answers hold, with what the agent says to each.
    let said: Vec<String> = (0..4)
        .map(|n| format!("saying{n} {}zebra{n}", "word ".repeat(1_400)))
        .collect();
    let mut client = Reader::follow(&world, &session).await;
    for text in &said {
        client.enqueue(text).await;
        client.said(text).await;
    }
    let number = json!({ "session": session.id() });
    reads_to_the_beginning(&reader, &number, &said).await;

    world.close(&session).await;
    world.gone(&session).await;
    reads_to_the_beginning(&reader, &number, &said).await;

    let mut window = world.client().await;
    window.request::<HistoryRefresh>(&()).await.unwrap();
    let found = reader
        .sessions("sessions_history", json!({ "search": "zebra2" }))
        .await;
    assert!(!found.failed, "{found:?}");
    assert!(found.blocks[0].contains("zebra2"), "{found:?}");
    let past = found.blocks[0]
        .split("past ")
        .filter_map(|after| after.split_whitespace().next())
        .find(|word| word.len() == 10 && word.chars().all(|c| c.is_ascii_hexdigit()))
        .unwrap_or_else(|| panic!("no handle in {found:?}"));
    let past = json!({ "past": past });
    reads_to_the_beginning(&reader, &past, &said).await;

    // The place a text is in, and the part that place reads.
    let mut asked = past.clone();
    asked["search"] = json!("ZEBRA1");
    let places = reader.sessions("session_read", asked).await;
    assert!(places.blocks[0].contains("zebra1"), "{places:?}");
    let (_, place) = places.blocks[0]
        .split_once("(read it with before \"")
        .expect("a place");
    let mut asked = past.clone();
    asked["before"] = json!(place.split('"').next().unwrap());
    let there = reader.sessions("session_read", asked).await;
    assert!(there.blocks[0].contains(&said[1]), "{there:?}");
    host.stop(HostStopReason::Stop).await;
}

/// `reader` reads the conversation `of` names from its end to its beginning,
/// and finds each of `said` in it once, in order.
async fn reads_to_the_beginning(reader: &Session, of: &Value, said: &[String]) {
    let mut asked = of.clone();
    let mut pages = Vec::new();
    loop {
        let read = reader.sessions("session_read", asked.clone()).await;
        assert!(!read.failed, "{read:?}");
        let (head, part) = read.blocks[0].split_once("\n\n").expect("a head");
        assert!(head.contains("\nFile: "), "{head}");
        pages.push(part.to_owned());
        let Some((_, place)) = head.split_once("pass before \"") else {
            assert!(head.contains("This is its beginning."), "{head}");
            break;
        };
        asked["before"] = json!(place.split('"').next().unwrap());
    }
    assert!(pages.len() > 1, "read in one answer");
    pages.reverse();
    let whole = pages.join("\n\n");
    let mut rest = whole.as_str();
    for text in said {
        let user = rest
            .match_indices("**User** ")
            .find(|(at, _)| {
                rest[*at..]
                    .split_once('\n')
                    .is_some_and(|(_, told)| told.trim_start().starts_with(text))
            })
            .unwrap_or_else(|| panic!("{} is not next in {whole}", &text[..8]))
            .0;
        rest = &rest[user + text.len()..];
    }
}
