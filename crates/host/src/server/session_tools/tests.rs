//! The family on a world made here. What it says about real sessions, over
//! the listener, is `tests/it/agent_tools.rs`'s.

use std::sync::Mutex;

use floti_protocol::BackendId;
use floti_protocol::channels::sessions::{
    ArchiveMessage, ArchiveRole, BackgroundSession, HistoryMatchLine, SessionActivity,
};
use serde_json::json;

use super::*;
use crate::session::SessionId;

/// A machine with one hosted session, 5150, whose listing is ready only once
/// the test says so, the titles set on its rows, by row, and the messages
/// sent, by sender, each delivered.
struct World {
    ready: Mutex<bool>,
    /// Listed after 5150.
    outside: Vec<LiveSession>,
    titles: Mutex<Vec<(u64, String)>>,
    sent: Mutex<Vec<(u64, SendPeer)>>,
    notified: Mutex<Vec<(u64, String, bool)>>,
    /// Why a notification is not sent, if it is not.
    unsent: Mutex<Option<Unsent>>,
    /// What each share comes to, and every one asked for.
    becomes: Mutex<ShareLink>,
    shared: Mutex<Vec<(u64, ShareOf, LinkWish)>>,
    /// The past sessions, the session number each runs as, and what was done
    /// to one, by whom.
    past: Vec<(PastSession, Option<u64>)>,
    /// Whose conversation was read, each.
    read: Mutex<Vec<ReadOf>>,
    done: Mutex<Vec<(u64, String)>>,
    /// What the host shares, and what a profile or a workspace is refused for.
    shares: SharesState,
    refused: Option<&'static str>,
}

impl World {
    fn new(ready: bool) -> Self {
        Self {
            ready: Mutex::new(ready),
            outside: Vec::new(),
            titles: Mutex::new(Vec::new()),
            sent: Mutex::new(Vec::new()),
            notified: Mutex::new(Vec::new()),
            unsent: Mutex::new(None),
            becomes: Mutex::new(ShareLink::Off),
            shared: Mutex::new(Vec::new()),
            past: Vec::new(),
            read: Mutex::new(Vec::new()),
            done: Mutex::new(Vec::new()),
            shares: SharesState::default(),
            refused: None,
        }
    }
}

impl World {
    fn session() -> LiveSession {
        LiveSession {
            host_session_id: Some(7),
            backend: BackendId::claude_code(),
            pid: 5150,
            registered: true,
            cwd: Some("/work/alpha".into()),
            name: Some("alpha".into()),
            activity: Some(SessionActivity::Idle),
            waiting_for: None,
            message: None,
            status_since_ms: Some(1_000),
            version: Some("2.1.300".into()),
            entrypoint: Some("cli".into()),
            started_at_ms: Some(1_000),
            conversation_id: Some("conversation-of-alpha".into()),
            background: None,
            key: Some("5150".into()),
            shared_process: None,
            details_pending: None,
        }
    }

    /// A session started outside Floti whose pid is a process its agent
    /// shares, keyed by `thread`.
    fn shared(thread: &str) -> LiveSession {
        LiveSession {
            host_session_id: None,
            backend: BackendId::new("codex"),
            pid: 21016,
            registered: true,
            cwd: None,
            name: None,
            activity: None,
            waiting_for: None,
            message: None,
            status_since_ms: None,
            version: Some("0.177.3".into()),
            entrypoint: Some("cli".into()),
            started_at_ms: Some(1_500),
            conversation_id: Some(thread.into()),
            background: None,
            key: Some(thread.into()),
            shared_process: Some(true),
            details_pending: Some(true),
        }
    }
}

impl SessionsWorld for World {
    fn overview(&self) -> Option<SessionsOverview> {
        lock(&self.ready).then(|| SessionsOverview {
            sessions: std::iter::once(Self::session())
                .chain(self.outside.iter().cloned())
                .collect(),
            read_at_ms: 2_000,
        })
    }

    fn facts_for(&self, host_session_id: u64) -> Option<HostedSessionFacts> {
        (host_session_id == 7).then(|| HostedSessionFacts {
            host_session_id,
            branch: Some("main".into()),
            profile: None,
            overlays: Vec::new(),
            started_at_ms: Some(1_000),
        })
    }

    fn measure(&self) -> PassFuture<'_> {
        Box::pin(async { Vec::new() })
    }

    fn set_title(&self, host_session_id: u64, title: &str) -> Result<String, String> {
        let title = crate::session::session_title(title)?;
        lock(&self.titles).push((host_session_id, title.clone()));
        Ok(title)
    }

    fn cancel(
        &self,
        sender: u64,
        session: u64,
        message: i64,
    ) -> Result<(String, TakeBack), String> {
        lock(&self.done).push((sender, format!("cancel {message} to {session}")));
        let became = if message == 31 {
            TakeBack::Taken
        } else {
            TakeBack::NotTheirs
        };
        Ok(("alpha".to_owned(), became))
    }

    fn past(&self, _: &PastQuery) -> Result<(Vec<PastSession>, u32), String> {
        let found: Vec<PastSession> = self.past.iter().map(|(past, _)| past.clone()).collect();
        let total = u32::try_from(found.len()).expect("few");
        Ok((found, total))
    }

    fn conversation(
        &self,
        of: &ReadOf,
        keep: &dyn Fn(&ConversationBlock) -> String,
    ) -> Result<Recorded, String> {
        lock(&self.read).push(of.clone());
        let said = reading::archived(ArchiveMessage {
            uuid: "b1".to_owned(),
            role: ArchiveRole::User,
            at: 1_000,
            text: "count the seconds".to_owned(),
            thinking: false,
        });
        Ok(Recorded {
            name: "alpha".to_owned(),
            backend: "claude-code".to_owned(),
            kept: Kept::Archive,
            parts: vec![(said.id.clone(), keep(&said))],
        })
    }

    fn past_conversations(&self, children: bool) -> Result<Vec<String>, String> {
        Ok(self
            .past
            .iter()
            .filter(|(past, _)| children || past.parent.is_none())
            .map(|(past, _)| past.conversation.clone())
            .collect())
    }

    fn runs_as(&self, conversation: &str) -> Result<Option<u64>, String> {
        Ok(self
            .past
            .iter()
            .find(|(past, _)| past.conversation == conversation)
            .and_then(|(_, running)| *running))
    }

    fn resume(&self, me: u64, conversation: &str) -> Result<OwnResumed, String> {
        lock(&self.done).push((me, format!("resume {conversation}")));
        let running = self.runs_as(conversation)?;
        Ok(OwnResumed {
            session: running.unwrap_or(40),
            folder: "/work/alpha".to_owned(),
            already_running: running.is_some(),
        })
    }

    fn rename_past(&self, me: u64, conversation: &str, name: &str) -> Result<String, String> {
        lock(&self.done).push((me, format!("rename {conversation} {name}")));
        Ok(name.to_owned())
    }

    fn rename_running(&self, me: u64, session: u64, name: &str) -> Result<String, String> {
        self.make(me, format!("rename {session} {name}"))?;
        Ok(name.to_owned())
    }

    fn end(&self, me: u64, session: u64) -> Result<(String, bool), String> {
        self.make(me, format!("end {session}"))?;
        Ok(("alpha".to_owned(), session == 7))
    }

    fn stop_turn(&self, me: u64, session: u64) -> Result<(String, bool), String> {
        self.make(me, format!("stop the turn of {session}"))?;
        Ok(("alpha".to_owned(), session == 7))
    }

    fn stop_background(
        &self,
        me: u64,
        _: &str,
        request: &BackgroundSessionRequest,
    ) -> Result<(), String> {
        self.make(me, format!("end job {}", request.job_id))
    }

    fn level(&self, _: u64) -> Result<(String, SessionNotifyLevel), String> {
        Ok(("alpha".to_owned(), notified_at(None)))
    }

    fn set_level(
        &self,
        me: u64,
        session: u64,
        level: Option<NotifyLevel>,
    ) -> Result<(String, SessionNotifyLevel), String> {
        self.make(me, format!("level {session} {level:?}"))?;
        Ok(("alpha".to_owned(), notified_at(level)))
    }

    fn projects(&self, rescan: bool) -> Result<Vec<CachedProject>, String> {
        lock(&self.done).push((0, format!("projects {rescan}")));
        Ok(Vec::new())
    }

    fn profiles(&self) -> Result<Vec<Profile>, String> {
        Ok(vec![profile("Release")])
    }

    fn save_profile(&self, me: u64, wish: &ProfileWish) -> Result<(Profile, bool), String> {
        self.make(me, format!("save {}", wish.name))?;
        Ok((profile(&wish.name), wish.folder.is_some()))
    }

    fn delete_profile(&self, me: u64, name: &str) -> Result<String, String> {
        self.make(me, format!("delete {name}"))?;
        Ok(name.to_owned())
    }

    fn make_workspace(
        &self,
        me: u64,
        folder: &str,
        template: Option<String>,
    ) -> Result<CreateWorkspaceOutcome, String> {
        self.make(me, format!("workspace {folder} {template:?}"))?;
        Ok(CreateWorkspaceOutcome {
            path: Some(folder.to_owned()),
            created: Vec::new(),
            problems: template
                .iter()
                .map(|name| format!("{name} has no file a."))
                .collect(),
            roots: Vec::new(),
        })
    }

    fn shared(&self) -> SharesState {
        self.shares.clone()
    }

    fn family(&self, sender: u64) -> Vec<u64> {
        vec![sender, 8]
    }

    fn send(&self, sender: u64, request: SendPeer) -> SendFuture<'_> {
        let session = request.session;
        lock(&self.sent).push((sender, request.clone()));
        Box::pin(async move {
            Ok(PeerSent {
                session,
                name: "alpha".into(),
                state: PeerState::Delivered {
                    during_turn: request.now,
                },
            })
        })
    }

    fn notify(&self, sender: u64, text: String, asked: bool) -> Result<(), Unsent> {
        if let Some(why) = *lock(&self.unsent) {
            return Err(why);
        }
        lock(&self.notified).push((sender, text, asked));
        Ok(())
    }

    fn share(&self, sender: u64, of: ShareOf, wish: LinkWish) -> ShareFuture<'_> {
        lock(&self.shared).push((sender, of, wish));
        let became = lock(&self.becomes).clone();
        Box::pin(async move { became })
    }

    fn holds(&self, _sender: u64, _shell: bool) -> bool {
        false
    }
}

impl World {
    /// Notes what `me` made, unless the test has it refused.
    fn make(&self, me: u64, what: String) -> Result<(), String> {
        lock(&self.done).push((me, what));
        self.refused.map_or(Ok(()), |why| Err(why.to_owned()))
    }
}

/// `level` as somebody chose it, or the default, every response.
fn notified_at(level: Option<NotifyLevel>) -> SessionNotifyLevel {
    SessionNotifyLevel {
        level: level.unwrap_or(NotifyLevel::Every),
        is_default: level.is_none(),
        default_level: NotifyLevel::Every,
    }
}

fn profile(name: &str) -> Profile {
    serde_json::from_value(json!({
        "id": 3,
        "name": name,
        "root": "/work/app",
        "overlays": ["/work/tools"],
        "access": [],
        "permissionMode": "plan",
        "agent": null,
        "mcp": [],
        "openingPrompt": null,
        "pinnedOrder": null,
        "createdAt": "",
        "updatedAt": "",
        "sessionAgents": false,
        "pi": { "extensions": ["npm:pi-notes"], "tools": ["+grep", "-bash"] },
        "models": { "codex": "gpt" },
        "efforts": {}
    }))
    .expect("a profile")
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a call answered: whether it failed, and its text.
async fn ask(
    tools: &SessionTools,
    session: Option<i64>,
    tool: &str,
    arguments: Value,
) -> (bool, String) {
    let caller = Caller {
        grant: crate::agent_tools::GrantId::for_tests(0),
        session: session.map(SessionId),
        shell: false,
    };
    let Value::Object(arguments) = arguments else {
        panic!("arguments are an object");
    };
    let result = tools.call(caller, tool, arguments).await;
    let text = result
        .content
        .iter()
        .filter_map(|block| block.as_text().map(|text| text.text.clone()))
        .collect::<Vec<_>>()
        .join("\n");
    (result.is_error.unwrap_or(false), text)
}

#[tokio::test(flavor = "multi_thread")]
async fn s24_a_tool_called_before_the_listing_is_ready_says_to_try_again_and_works_once_it_is() {
    let tools = SessionTools::new();
    // Before the host has given it anything to read.
    for tool in [SESSIONS_LIST, SESSION_DETAIL] {
        let (failed, text) = ask(&tools, Some(7), tool, json!({})).await;
        assert!(failed, "{text}");
        assert!(
            text.contains("still starting up. Try again in a moment."),
            "{text}"
        );
    }

    // Given a world whose listing cannot be read yet.
    let world = Arc::new(World::new(false));
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    for (tool, arguments) in [
        (SESSIONS_LIST, json!({})),
        (SESSION_DETAIL, json!({})),
        (SESSION_DETAIL, json!({ "pid": 5150 })),
    ] {
        let (failed, text) = ask(&tools, Some(7), tool, arguments).await;
        assert!(failed, "{text}");
        assert!(text.contains("Try again in a moment."), "{text}");
    }

    // Once it is, the same session's tools answer.
    *lock(&world.ready) = true;
    let (failed, listing) = ask(&tools, Some(7), SESSIONS_LIST, json!({})).await;
    assert!(!failed, "{listing}");
    assert!(
        listing.starts_with("1 agent session running on this machine, 1 of them hosted by Floti."),
        "{listing}"
    );
    assert!(
        listing.contains("  \"alpha\"  (this session)\n    pid          5150\n"),
        "{listing}"
    );
    let (failed, detail) = ask(&tools, Some(7), SESSION_DETAIL, json!({})).await;
    assert!(!failed, "{detail}");
    assert!(
        detail.starts_with("session ")
            && detail.contains("  \"alpha\"  (this session)\n\npid          5150\n"),
        "{detail}"
    );
    assert!(!detail.contains("conversation-of-alpha"), "{detail}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pid_that_is_not_a_whole_number_is_a_failed_call_and_one_that_is_no_number_is_the_callers()
 {
    let tools = SessionTools::new();
    tools.answer_from(Arc::new(World::new(true)));
    let (failed, text) = ask(&tools, Some(7), SESSION_DETAIL, json!({ "pid": 51.5 })).await;
    assert!(failed && text.contains("whole number"), "{text}");
    let (failed, text) = ask(&tools, Some(7), SESSION_DETAIL, json!({ "pid": -3 })).await;
    assert!(failed && text.contains("whole number"), "{text}");
    let (failed, text) = ask(&tools, Some(7), SESSION_DETAIL, json!({ "pid": "5150" })).await;
    assert!(
        !failed && text.contains("  \"alpha\"  (this session)\n\npid          5150\n"),
        "{text}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s20_a_token_whose_session_is_not_live_marks_no_session_and_has_no_own_detail() {
    let tools = SessionTools::new();
    tools.answer_from(Arc::new(World::new(true)));
    // A session the listing does not have, and a token not tied to one yet.
    for session in [Some(99), None] {
        let (failed, listing) = ask(&tools, session, SESSIONS_LIST, json!({})).await;
        assert!(!failed, "{listing}");
        assert!(
            listing.contains("  \"alpha\"\n    pid          5150\n"),
            "{listing}"
        );
        assert!(!listing.contains("(this session)"), "{listing}");

        let (failed, detail) = ask(&tools, session, SESSION_DETAIL, json!({})).await;
        assert!(failed, "{detail}");
        assert_eq!(detail, NO_LIVE_SESSION);

        // Another session is still answered by its pid, unmarked.
        let (failed, other) = ask(&tools, session, SESSION_DETAIL, json!({ "pid": 5150 })).await;
        assert!(!failed, "{other}");
        assert!(
            other.starts_with("session ") && other.contains("  \"alpha\"\n\npid          5150\n"),
            "{other}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_sharing_a_process_are_named_by_handle_never_by_their_key_and_not_by_that_pid() {
    const ONE: &str = "01a2b3c4-0000-7000-8000-00000000000a";
    const TWO: &str = "01a2b3c4-0000-7000-8000-00000000000b";
    let tools = SessionTools::new();
    let mut world = World::new(true);
    world.outside = vec![World::shared(ONE), World::shared(TWO)];
    tools.answer_from(Arc::new(world));

    let (failed, listing) = ask(&tools, Some(7), SESSIONS_LIST, json!({})).await;
    assert!(!failed, "{listing}");
    // A thread id is a conversation id: never said.
    assert!(
        !listing.contains(ONE) && !listing.contains(TWO),
        "{listing}"
    );
    assert_eq!(
        listing
            .matches("pid          21016 - a process codex shares between its sessions, not this session's own")
            .count(),
        2,
        "{listing}"
    );
    assert!(
        listing.contains("working in   not recorded yet - its agent records the folder from the session's first message on"),
        "{listing}"
    );
    let handles: Vec<String> = listing
        .split("\n\n")
        .filter(|block| block.contains("21016"))
        .map(|block| {
            block
                .strip_prefix("session ")
                .and_then(|rest| rest.split_whitespace().next())
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(handles.len(), 2);
    assert_ne!(handles[0], handles[1]);

    for handle in &handles {
        let (failed, detail) = ask(
            &tools,
            Some(7),
            SESSION_DETAIL,
            json!({ "session": handle }),
        )
        .await;
        assert!(!failed, "{detail}");
        assert!(
            detail.starts_with(&format!("session {handle}  (unnamed)\n")),
            "{detail}"
        );
        assert!(!detail.contains(ONE) && !detail.contains(TWO), "{detail}");
    }
    let (failed, text) = ask(&tools, Some(7), SESSION_DETAIL, json!({ "pid": 21016 })).await;
    assert!(failed, "{text}");
    assert!(
        text.contains("pid 21016 is a process codex shares between 2 of its sessions"),
        "{text}"
    );
    let (failed, text) = ask(
        &tools,
        Some(7),
        SESSION_DETAIL,
        json!({ "session": "0000000000" }),
    )
    .await;
    assert!(
        failed && text.contains("No agent session 0000000000"),
        "{text}"
    );
}

#[test]
fn the_instructions_and_sessions_send_say_when_to_message_another_session_and_keep_the_limits() {
    let table: Value =
        serde_json::from_str(include_str!("../session_tools.json")).expect("the table is JSON");
    let when = "When the user asks you to message, brief or ask another session, or your work needs another session’s help, call sessions_send.";
    let instructions = table["instructions"].as_str().expect("instructions");
    assert!(instructions.contains(when), "{instructions}");
    assert!(
        instructions.contains("never over a person’s typing and never into a dialog"),
        "{instructions}"
    );
    let send = table["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|tool| tool["name"] == "sessions_send")
        .expect("sessions_send is listed");
    let description = send["description"].as_str().expect("description");
    assert!(
        description.starts_with(
            "Use this when the user asks you to message, brief or ask another session, or when your work needs another session’s help."
        ),
        "{description}"
    );
    for limit in [
        "never typed over a person’s typing or into a permission prompt or dialog",
        "nothing interrupts it",
        "Read what it says to it with session_read",
    ] {
        assert!(description.contains(limit), "{limit} in {description}");
    }
}

#[test]
fn the_family_is_todays_floti_sessions_at_its_route_from_the_shared_table_and_off_until_switched() {
    let tools = SessionTools::new();
    assert_eq!(tools.name(), "floti-sessions");
    assert_eq!(tools.name(), SESSIONS_FAMILY);
    assert_eq!(tools.route(), "/mcp/sessions");
    let table: Value =
        serde_json::from_str(include_str!("../session_tools.json")).expect("the table is JSON");
    assert_eq!(tools.instructions(), table["instructions"]);
    assert!(!tools.is_on());
    tools.switch(true);
    assert!(tools.is_on());
    // Listed exactly as the table says, with no annotation.
    let listed: Vec<Value> = tools
        .tools()
        .iter()
        .map(|tool| serde_json::to_value(tool).expect("a tool is JSON"))
        .collect();
    assert_eq!(Value::Array(listed), table["tools"]);
    // What a launch does without asking, each a rule of its own, as the tool
    // and as the command; sessions_list and session_detail ask.
    assert_eq!(
        tools.allowed_tools(),
        [
            SESSION_TITLE,
            SESSIONS_SEND,
            NOTIFY_USER,
            SHARE_LINK,
            SHARE_STOP,
            SESSION_READ,
            SESSIONS_HISTORY,
            SESSIONS_RESUME,
            SESSIONS_RENAME,
            SESSION_STOP,
            SESSION_LEVEL,
            PROJECTS_LIST,
            PROFILES,
            WORKSPACE_CREATE
        ]
    );
    assert_eq!(
        tools.allowed_commands(),
        [
            "floti session title",
            "floti session send",
            "floti session notify",
            "floti session share",
            "floti session unshare",
            "floti session read",
            "floti session history",
            "floti session resume",
            "floti session rename",
            "floti session stop",
            "floti session level",
            "floti session projects",
            "floti session profiles",
            "floti session workspace"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_send_sends_as_the_tokens_session_to_the_number_asked_and_waits_only_when_asked() {
    let tools = SessionTools::new();
    let world = Arc::new(World::new(true));
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);

    let (failed, text) = ask(
        &tools,
        Some(9),
        SESSIONS_SEND,
        // A sender named in an argument the schema does not declare is not
        // read: the sender comes from the token alone.
        json!({ "session": 7, "text": "the launcher work is merged", "from": 8 }),
    )
    .await;
    assert!(!failed, "{text}");
    assert_eq!(
        text,
        "Delivered to alpha (session 7): typed into its terminal as its next turn, under a line naming you as the sender."
    );
    let (failed, _) = ask(
        &tools,
        Some(9),
        SESSIONS_SEND,
        json!({ "session": 7, "text": "and wait", "wait": true }),
    )
    .await;
    assert!(!failed);
    let (failed, text) = ask(
        &tools,
        Some(9),
        SESSIONS_SEND,
        json!({ "session": 7, "text": "stop there", "now": true }),
    )
    .await;
    assert!(!failed, "{text}");
    assert!(text.contains("during its turn in progress"), "{text}");
    assert_eq!(
        *lock(&world.sent),
        vec![
            (
                9,
                SendPeer {
                    session: 7,
                    text: "the launcher work is merged".into(),
                    now: false,
                    patience: None,
                }
            ),
            (
                9,
                SendPeer {
                    session: 7,
                    text: "and wait".into(),
                    now: false,
                    // An agent that cannot wait in the background is held up
                    // only briefly.
                    patience: Some(SHORT_PATIENCE),
                }
            ),
            (
                9,
                SendPeer {
                    session: 7,
                    text: "stop there".into(),
                    now: true,
                    patience: None,
                }
            ),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_send_refuses_a_missing_number_or_text_and_a_token_with_no_session() {
    let tools = SessionTools::new();
    let world = Arc::new(World::new(true));
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    for (arguments, says) in [
        (json!({ "text": "hello" }), "session number"),
        (
            json!({ "session": "seven", "text": "hello" }),
            "session number",
        ),
        (json!({ "session": -7, "text": "hello" }), "session number"),
        (json!({ "session": 7 }), "Give the text"),
        (json!({ "session": 7, "text": 5 }), "Give the text"),
        (
            json!({ "session": 7, "text": "hello", "now": "yes" }),
            "now is true or false",
        ),
    ] {
        let (failed, text) = ask(&tools, Some(9), SESSIONS_SEND, arguments).await;
        assert!(failed && text.contains(says), "{text}");
    }
    let (failed, text) = ask(
        &tools,
        None,
        SESSIONS_SEND,
        json!({ "session": 7, "text": "hello" }),
    )
    .await;
    assert!(failed, "{text}");
    assert_eq!(text, NO_LIVE_SESSION);
    assert!(lock(&world.sent).is_empty());
}

/// A session that ran and is not running, one that runs, and one nobody
/// titled.
fn world_with_a_past() -> World {
    let past = |conversation: &str, title: &str, running| {
        (
            PastSession {
                conversation: conversation.to_owned(),
                title: title.to_owned(),
                folder: "/work/alpha".to_owned(),
                last_at: 1_000,
                backend: "claude-code".to_owned(),
                agent: None,
                resumable: true,
                parent: None,
                matches: Vec::new(),
                match_count: 0,
            },
            running,
        )
    };
    let mut child = past("conversation-child", "count the seconds", None);
    child.0.parent = Some("conversation-ended".to_owned());
    child.0.matches = vec![HistoryMatchLine {
        uuid: "b1".to_owned(),
        at: 1_000,
        text: "count\nthe seconds".to_owned(),
    }];
    child.0.match_count = 3;
    World {
        past: vec![
            past("conversation-ended", "Billing export", None),
            past("conversation-live", "Search", Some(12)),
            child,
        ],
        ..World::new(true)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn past_sessions_are_listed_by_handle_with_what_was_found_in_each() {
    let tools = SessionTools::new();
    tools.answer_from(Arc::new(world_with_a_past()) as Arc<dyn SessionsWorld>);
    let (failed, text) = ask(&tools, Some(9), SESSIONS_HISTORY, json!({})).await;
    assert!(!failed, "{text}");
    let handle = HANDLES.of_past("conversation-ended");
    assert!(
        text.contains(&format!("past {handle}  \"Billing export\"\n  /work/alpha")),
        "{text}"
    );
    assert!(text.contains("runs now, session number 12"), "{text}");
    assert!(
        text.contains("another session's agent, can be resumed\n    1970-01-01T00:00:01.000Z  count the seconds\n    and 2 more"),
        "{text}"
    );
    assert!(!text.contains("conversation-"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_is_read_by_a_number_a_listed_handle_or_a_past_one() {
    let tools = SessionTools::new();
    let outside = LiveSession {
        host_session_id: None,
        key: Some("elsewhere".to_owned()),
        ..World::session()
    };
    let world = Arc::new(World {
        outside: vec![outside.clone()],
        ..world_with_a_past()
    });
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    for (arguments, of) in [
        (json!({ "session": 40 }), ReadOf::Session(40)),
        (
            json!({ "session": HANDLES.of(&World::session()) }),
            ReadOf::Session(7),
        ),
        (
            json!({ "session": HANDLES.of(&outside) }),
            ReadOf::Elsewhere(Box::new(outside.clone())),
        ),
        // An agent's child is read as any other.
        (
            json!({ "past": HANDLES.of_past("conversation-child") }),
            ReadOf::Past("conversation-child".to_owned()),
        ),
    ] {
        let (failed, text) = ask(&tools, Some(9), SESSION_READ, arguments).await;
        assert!(!failed, "{text}");
        assert!(
            text.ends_with("**User** 1970-01-01T00:00:01Z\ncount the seconds"),
            "{text}"
        );
        assert_eq!(lock(&world.read).pop(), Some(of));
    }
    for (arguments, says) in [
        (json!({}), "Give session"),
        (json!({ "session": "0123456789" }), "0123456789"),
        (
            json!({ "past": "0123456789" }),
            "No past session has that handle",
        ),
    ] {
        let (failed, text) = ask(&tools, Some(9), SESSION_READ, arguments).await;
        assert!(failed && text.contains(says), "{text}");
    }
    assert!(lock(&world.read).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_past_session_is_resumed_and_renamed_by_its_handle_for_the_tokens_session() {
    let tools = SessionTools::new();
    let world = Arc::new(world_with_a_past());
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    let ended = HANDLES.of_past("conversation-ended");
    let live = HANDLES.of_past("conversation-live");

    let resume = json!({ "past": format!("past {ended}") });
    let (failed, text) = ask(&tools, Some(9), SESSIONS_RESUME, resume.clone()).await;
    assert!(!failed && text.contains("session number 40"), "{text}");
    let (failed, text) = ask(&tools, Some(9), SESSIONS_RESUME, json!({ "past": live })).await;
    assert!(
        !failed && text.contains("runs already, as session number 12"),
        "{text}"
    );
    let (failed, text) = ask(
        &tools,
        Some(9),
        SESSIONS_RENAME,
        json!({ "past": ended, "name": " Billing " }),
    )
    .await;
    assert!(!failed && text.contains("Renamed to Billing"), "{text}");
    // One that runs is named where it runs, and an agent's child is resumed as
    // any other.
    let running = json!({ "past": live, "name": "Find" });
    let (failed, text) = ask(&tools, Some(9), SESSIONS_RENAME, running).await;
    assert!(
        !failed && text.contains("Renamed session 12 to Find"),
        "{text}"
    );
    // A handle alone names a past session where none that runs has it.
    let alone = json!({ "session": ended, "name": "Exports" });
    let (failed, text) = ask(&tools, Some(9), SESSIONS_RENAME, alone).await;
    assert!(!failed && text.contains("Renamed to Exports"), "{text}");
    let child = json!({ "past": HANDLES.of_past("conversation-child") });
    let (failed, text) = ask(&tools, Some(9), SESSIONS_RESUME, child).await;
    assert!(!failed && text.contains("session number 40"), "{text}");
    let done = || lock(&world.done).clone();
    let made = [
        (9, "resume conversation-ended".to_owned()),
        (9, "resume conversation-live".to_owned()),
        (9, "rename conversation-ended Billing".to_owned()),
        (9, "rename 12 Find".to_owned()),
        (9, "rename conversation-ended Exports".to_owned()),
        (9, "resume conversation-child".to_owned()),
    ];
    assert_eq!(done(), made);

    for (caller, tool, arguments, says) in [
        (
            Some(9),
            SESSIONS_RESUME,
            json!({ "past": "0123456789" }),
            "No past session has that handle",
        ),
        (Some(9), SESSIONS_RESUME, json!({}), "Give the past session"),
        (
            Some(9),
            SESSIONS_RENAME,
            json!({ "past": ended }),
            "Give the new name",
        ),
        (None, SESSIONS_RESUME, resume, NO_LIVE_SESSION),
    ] {
        let (failed, text) = ask(&tools, caller, tool, arguments).await;
        assert!(failed && text.contains(says), "{text}");
    }
    assert_eq!(done(), made);
}

#[tokio::test(flavor = "multi_thread")]
async fn any_session_is_renamed_stopped_and_given_a_notification_level_for_the_tokens_session() {
    let tools = SessionTools::new();
    let outside = LiveSession {
        host_session_id: None,
        key: Some("elsewhere".to_owned()),
        ..World::session()
    };
    let job = LiveSession {
        background: Some(BackgroundSession {
            job_id: "j1".to_owned(),
            attached: false,
        }),
        key: Some("job".to_owned()),
        name: Some("nightly".to_owned()),
        ..outside.clone()
    };
    let world = Arc::new(World {
        outside: vec![outside.clone(), job.clone()],
        ..World::new(true)
    });
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    let (alpha, outside, job) = (
        HANDLES.of(&World::session()),
        HANDLES.of(&outside),
        HANDLES.of(&job),
    );
    for (tool, arguments, says, did) in [
        (
            SESSIONS_RENAME,
            json!({ "session": 7, "name": "Billing" }),
            "Renamed session 7 to Billing.",
            Some("rename 7 Billing"),
        ),
        (
            SESSIONS_RENAME,
            json!({ "session": alpha, "name": "Exports" }),
            "Renamed session 7 to Exports.",
            Some("rename 7 Exports"),
        ),
        (
            SESSION_STOP,
            json!({ "session": alpha }),
            "Ended alpha (session 7).",
            Some("end 7"),
        ),
        (
            SESSION_STOP,
            json!({ "session": 12, "what": "session" }),
            "alpha (session 12) had ended already.",
            Some("end 12"),
        ),
        (
            SESSION_STOP,
            json!({ "session": 7, "what": "turn" }),
            "Stopped the turn of alpha (session 7).",
            Some("stop the turn of 7"),
        ),
        (
            SESSION_STOP,
            json!({ "session": 12, "what": "turn" }),
            "Nothing was stopped: alpha (session 12) is in no turn, or waits on a prompt that the user answers.",
            Some("stop the turn of 12"),
        ),
        (
            SESSION_STOP,
            json!({ "session": job, "what": "background" }),
            "Ended nightly, which ran in the background.",
            Some("end job j1"),
        ),
        (
            SESSION_LEVEL,
            json!({}),
            "alpha (session 9): every, the default.",
            None,
        ),
        (
            SESSION_LEVEL,
            json!({ "session": 7, "level": "needsMe" }),
            "alpha (session 7): needsMe.",
            Some("level 7 Some(NeedsMe)"),
        ),
        (
            SESSION_LEVEL,
            json!({ "session": 7, "level": "default" }),
            "alpha (session 7): every, the default.",
            Some("level 7 None"),
        ),
    ] {
        let (failed, text) = ask(&tools, Some(9), tool, arguments).await;
        assert_eq!((failed, text.as_str()), (false, says));
        let done = lock(&world.done).pop();
        assert_eq!(done, did.map(|did| (9, did.to_owned())));
    }
    for (caller, tool, arguments, says) in [
        (Some(9), SESSION_STOP, json!({}), "Give session"),
        (
            Some(9),
            SESSION_STOP,
            json!({ "session": 7, "what": "all" }),
            "what is session, turn or background",
        ),
        (
            Some(9),
            SESSION_STOP,
            json!({ "session": outside }),
            "Floti did not start that session",
        ),
        (
            Some(9),
            SESSION_STOP,
            json!({ "session": 7, "what": "background" }),
            "does not run that session in the background",
        ),
        (
            Some(9),
            SESSION_LEVEL,
            json!({ "session": 7, "level": "loud" }),
            "level is every, needsMe, off or default",
        ),
        (None, SESSION_STOP, json!({ "session": 7 }), NO_LIVE_SESSION),
        (None, SESSION_LEVEL, json!({}), NO_LIVE_SESSION),
    ] {
        let (failed, text) = ask(&tools, caller, tool, arguments).await;
        assert!(failed && text.contains(says), "{text}");
    }
    assert!(lock(&world.done).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_queued_message_is_taken_back_by_its_number() {
    let tools = SessionTools::new();
    let world = Arc::new(World::new(true));
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    let cancel = |message: Value| json!({ "session": 7, "cancel": message });
    let (failed, text) = ask(&tools, Some(9), SESSIONS_SEND, cancel(json!(31))).await;
    assert!(!failed && text.contains("Took back message 31"), "{text}");
    let (failed, text) = ask(&tools, Some(9), SESSIONS_SEND, cancel(json!(32))).await;
    assert!(
        failed && text.contains("not one you sent alpha (session 7)"),
        "{text}"
    );
    let both = json!({ "session": 7, "cancel": 31, "text": "x" });
    let (failed, _) = ask(&tools, Some(9), SESSIONS_SEND, both).await;
    let (unread, _) = ask(&tools, Some(9), SESSIONS_SEND, cancel(json!("last"))).await;
    assert!(failed && unread);
    let now = json!({ "session": 7, "cancel": 31, "now": true });
    let (failed, text) = ask(&tools, Some(9), SESSIONS_SEND, now).await;
    assert!(failed && text.contains("not with cancel"), "{text}");
    assert!(lock(&world.sent).is_empty());
    assert_eq!(
        *lock(&world.done),
        [
            (9, "cancel 31 to 7".to_owned()),
            (9, "cancel 32 to 7".to_owned())
        ]
    );
}

#[test]
fn a_sender_reads_whether_its_message_was_delivered_or_is_queued_why_and_why_a_wait_ended() {
    let queued = |ahead, cut| PeerSent {
        session: 12,
        name: "agnostic".into(),
        state: PeerState::Queued {
            id: 31,
            ahead,
            why: crate::server::hosted::Hold::Person,
            cut,
        },
    };
    let said = describe_sent(&queued(0, None));
    assert_eq!(
        said,
        "Queued for agnostic (session 12), as message 31: a person has typed in agnostic's terminal since its last turn, and their keys come first. It is typed in once that session can take a turn, never over a person's typing or into a dialog. Pass wait true to hold until it is delivered."
    );
    let said = describe_sent(&queued(2, Some(WaitCut::PersonTyped)));
    assert!(
        said.starts_with(
            "Queued for agnostic (session 12) behind 2 messages sent to it before, as message 31:"
        ),
        "{said}"
    );
    assert!(said.contains("a person typed to you"), "{said}");
    let said = describe_sent(&queued(1, Some(WaitCut::Patience(SHORT_PATIENCE))));
    assert!(said.contains("behind 1 message sent"), "{said}");
    assert!(said.contains("not delivered within 30 seconds"), "{said}");
    let said = describe_sent(&queued(0, Some(WaitCut::Patience(HELD_PATIENCE))));
    assert!(said.contains("not delivered within 15 minutes"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn session_title_titles_the_callers_own_row_and_reads_no_session_named_in_its_arguments() {
    let tools = SessionTools::new();
    let world = Arc::new(World::new(true));
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);

    let (failed, text) = ask(
        &tools,
        Some(7),
        SESSION_TITLE,
        // A session named in an argument the schema does not declare is not
        // read: which session is titled comes from the token alone.
        json!({ "title": "  Agents page: edit and delete agents ", "pid": 5150, "id": 8 }),
    )
    .await;
    assert!(!failed, "{text}");
    assert_eq!(
        text,
        "Titled this session: Agents page: edit and delete agents"
    );
    let (failed, text) = ask(
        &tools,
        Some(9),
        SESSION_TITLE,
        json!({ "title": "Other work" }),
    )
    .await;
    assert!(!failed, "{text}");
    assert_eq!(
        *lock(&world.titles),
        vec![
            (7, "Agents page: edit and delete agents".to_owned()),
            (9, "Other work".to_owned()),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn session_title_refuses_a_title_it_cannot_keep_and_a_token_with_no_session() {
    let tools = SessionTools::new();
    let world = Arc::new(World::new(true));
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);

    for (arguments, says) in [
        (json!({}), "Give the title as text"),
        (json!({ "title": 5 }), "Give the title as text"),
        (json!({ "title": "one\ntwo" }), "one line"),
        (json!({ "title": "x".repeat(61) }), "at most 60"),
    ] {
        let (failed, text) = ask(&tools, Some(7), SESSION_TITLE, arguments).await;
        assert!(failed && text.contains(says), "{text}");
    }
    let (failed, text) = ask(&tools, None, SESSION_TITLE, json!({ "title": "Mine" })).await;
    assert!(failed, "{text}");
    assert_eq!(text, NO_LIVE_SESSION);
    assert!(lock(&world.titles).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_is_asked_for_as_the_tokens_session_and_answers_the_link_or_what_to_do() {
    let tools = SessionTools::new();
    let world = Arc::new(World::new(true));
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    let known = |phase| ShareLink::Known(phase, None);
    let shared = ShareLink::Known(SharePhase::Shared, Some("https://a:5173".into()));
    for (tool, became, failed, says) in [
        (
            SHARE_LINK,
            shared.clone(),
            false,
            "https://a:5173 opens port 5173",
        ),
        (
            SHARE_LINK,
            ShareLink::Off,
            true,
            "turn it on with desktop_set",
        ),
        (
            SHARE_LINK,
            ShareLink::Problem("No.".into()),
            true,
            "now. No.",
        ),
        (
            SHARE_LINK,
            ShareLink::Refused("Never.".into()),
            true,
            "Never.",
        ),
        (
            SHARE_LINK,
            known(SharePhase::Refused),
            true,
            "its allowed hosts",
        ),
        (
            SHARE_LINK,
            known(SharePhase::Debugger),
            true,
            "never shared",
        ),
        (
            SHARE_LINK,
            known(SharePhase::Starting),
            true,
            "Ask again once",
        ),
        (
            SHARE_STOP,
            known(SharePhase::Stopped),
            false,
            "is not shared.",
        ),
        (
            SHARE_STOP,
            ShareLink::Off,
            true,
            "could not be stopped. Sharing is off.",
        ),
        (
            SHARE_STOP,
            ShareLink::Problem("No.".into()),
            true,
            "could not be stopped. No.",
        ),
        (SHARE_STOP, shared, true, "still shared"),
    ] {
        *lock(&world.becomes) = became;
        // A session named in an argument is not read.
        let (is_error, text) =
            ask(&tools, Some(7), tool, json!({ "port": 5173, "session": 9 })).await;
        assert!(is_error == failed && text.contains(says), "{tool}: {text}");
        let asked = lock(&world.shared).pop();
        let wish = if tool == SHARE_LINK {
            LinkWish::Tailnet
        } else {
            LinkWish::Stop
        };
        assert_eq!(asked, Some((7, ShareOf::Port(5173), wish)));
    }
    // A public link is one the agent has to say is public.
    let public = json!({ "port": 5173, "public": true });
    for (became, failed, says) in [
        (
            ShareLink::Known(SharePhase::Shared, Some("https://a".into())),
            false,
            "anyone with the link can open it",
        ),
        (known(SharePhase::Refused), true, "its allowed hosts"),
        (known(SharePhase::Failed), true, "Ask again to try"),
        (known(SharePhase::Debugger), true, "never shared"),
        (ShareLink::Off, true, "turn it on with desktop_set"),
        (
            ShareLink::CalledOff,
            true,
            "called off: nothing is made public later",
        ),
        (
            ShareLink::Refused("See https://b".into()),
            true,
            "https://b",
        ),
    ] {
        *lock(&world.becomes) = became;
        let (is_error, text) = ask(&tools, Some(7), SHARE_LINK, public.clone()).await;
        assert!(is_error == failed && text.contains(says), "{text}");
        assert_eq!(
            lock(&world.shared).pop(),
            Some((7, ShareOf::Port(5173), LinkWish::Public))
        );
    }
    let unclear = json!({ "port": 5173, "public": "yes" });
    let (failed, text) = ask(&tools, Some(7), SHARE_LINK, unclear).await;
    assert!(failed && text.contains("true or false"), "{text}");
    lock(&world.shared).clear();
    for arguments in [
        json!({ "public": true }),
        json!({ "port": 0 }),
        json!({ "port": 70000 }),
    ] {
        let (failed, text) = ask(&tools, Some(7), SHARE_LINK, arguments).await;
        assert!(failed && text.contains("Give the port in port"), "{text}");
    }
    let (failed, text) = ask(&tools, None, SHARE_LINK, json!({ "port": 1 })).await;
    assert!(failed && text == NO_LIVE_SESSION, "{text}");
    assert!(lock(&world.shared).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_artifact_is_shared_by_its_id_in_place_of_a_port() {
    let tools = SessionTools::new();
    let world = Arc::new(World::new(true));
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    let shared = ShareLink::Known(SharePhase::Shared, Some("https://a/k7/".into()));
    let (tailnet, public) = (
        json!({ "artifact": "a1" }),
        json!({ "artifact": "a1", "public": true }),
    );
    for (tool, arguments, became, wish, failed, says) in [
        (
            SHARE_LINK,
            &tailnet,
            shared.clone(),
            LinkWish::Tailnet,
            false,
            "https://a/k7/ opens the newest version of a1 on any device on the user's tailnet",
        ),
        (
            SHARE_LINK,
            &public,
            shared.clone(),
            LinkWish::Public,
            false,
            "anyone with the link can open it",
        ),
        (
            SHARE_LINK,
            &public,
            ShareLink::CalledOff,
            LinkWish::Public,
            true,
            "nothing is made public later",
        ),
        (
            SHARE_LINK,
            &tailnet,
            ShareLink::Off,
            LinkWish::Tailnet,
            true,
            "turn it on with desktop_set",
        ),
        (
            SHARE_LINK,
            &tailnet,
            ShareLink::Known(SharePhase::Failed, None),
            LinkWish::Tailnet,
            true,
            "goes on trying",
        ),
        (
            SHARE_STOP,
            &tailnet,
            ShareLink::Stopped,
            LinkWish::Stop,
            false,
            "a1 is not shared any more",
        ),
        (
            SHARE_STOP,
            &tailnet,
            ShareLink::NotShared,
            LinkWish::Stop,
            false,
            "a1 was not shared",
        ),
        (
            SHARE_STOP,
            &tailnet,
            ShareLink::Refused("There is no artifact a1.".into()),
            LinkWish::Stop,
            true,
            "There is no artifact a1.",
        ),
        (
            SHARE_STOP,
            &tailnet,
            shared,
            LinkWish::Stop,
            true,
            "may still be shared",
        ),
    ] {
        *lock(&world.becomes) = became;
        let (is_error, text) = ask(&tools, Some(7), tool, arguments.clone()).await;
        assert!(is_error == failed && text.contains(says), "{tool}: {text}");
        let asked = lock(&world.shared).pop();
        assert_eq!(asked, Some((7, ShareOf::Artifact("a1".to_owned()), wish)));
    }
    for unclear in [
        json!({ "artifact": "a1", "port": 5173 }),
        json!({ "artifact": " " }),
        json!({ "artifact": 4 }),
    ] {
        let (failed, text) = ask(&tools, Some(7), SHARE_LINK, unclear).await;
        assert!(
            failed && text.contains("Give either port, or artifact"),
            "{text}"
        );
    }
    assert!(lock(&world.shared).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn notify_user_sends_the_callers_text_or_says_why_not_and_what_to_do() {
    let tools = SessionTools::new();
    let world = Arc::new(World::new(true));
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    let notify = |arguments| ask(&tools, Some(7), NOTIFY_USER, arguments);

    let (failed, text) = notify(json!({ "text": " All done.\n", "session": 9 })).await;
    assert!(!failed, "{text}");
    assert_eq!(text, "Sent to the user's phone.");
    let longest = "é".repeat(NOTIFY_MAX);
    assert!(!notify(json!({ "text": longest, "asked": true })).await.0);
    let sent = [(7, "All done.".to_owned(), false), (7, longest, true)];
    assert_eq!(*lock(&world.notified), sent);

    for (arguments, says) in [
        (json!({}), "Give the notification in text"),
        (json!({ "text": " " }), "Give the notification in text"),
        (
            json!({ "text": "x".repeat(301) }),
            "at most 300. Keep it to what the user needs to know.",
        ),
    ] {
        let (failed, text) = notify(arguments).await;
        assert!(failed && text.contains(says), "{text}");
    }
    for (why, says) in [
        (Unsent::NoSession, NO_LIVE_SESSION),
        (Unsent::Off, "notifications are off for this session"),
        (Unsent::NoPhone, "no phone is set up"),
        (Unsent::AtComputer, "send it again with asked"),
        (Unsent::TooMany(59_001), "Try again in 60 seconds"),
        (Unsent::TooMany(3_540_001), "Try again in 60 minutes"),
    ] {
        *lock(&world.unsent) = Some(why);
        let (failed, text) = notify(json!({ "text": "x" })).await;
        assert!(failed && text.contains(says), "{text}");
    }
    let (failed, text) = ask(&tools, None, NOTIFY_USER, json!({ "text": "x" })).await;
    assert!(failed && text == NO_LIVE_SESSION, "{text}");
}

#[test]
fn notify_users_description_puts_what_the_user_said_before_its_own_rule() {
    let tools = SessionTools::new().tools();
    let tool = tools.iter().find(|tool| tool.name == NOTIFY_USER);
    let said = tool.and_then(|tool| tool.description.clone()).unwrap();
    let at = |words: &str| {
        said.find(words)
            .unwrap_or_else(|| panic!("{words}: {said}"))
    };
    let user =
        at("when they have told you when to notify them, do exactly that, as often as they asked");
    assert!(user < at("Only where they have said nothing"), "{said}");
}

#[test]
fn a_session_is_told_floti_is_still_starting_or_has_no_live_session_for_its_token() {
    assert!(STILL_STARTING.starts_with("Floti cannot answer that right now"));
    assert!(NO_LIVE_SESSION.starts_with("Floti has no live session for this token"));
}

/// The family over `world`, and what is asked of it.
fn over(world: World) -> (Arc<World>, SessionTools) {
    let world = Arc::new(world);
    let tools = SessionTools::new();
    tools.switch(true);
    tools.answer_from(Arc::clone(&world) as Arc<dyn SessionsWorld>);
    (world, tools)
}

#[tokio::test(flavor = "multi_thread")]
async fn profiles_are_listed_with_what_they_set_and_saved_or_deleted_for_the_tokens_session() {
    let (world, tools) = over(World::new(true));
    let (failed, said) = ask(&tools, Some(7), PROFILES, json!({})).await;
    assert_eq!(
        (failed, said.as_str()),
        (
            false,
            "Release (/work/app): mode plan; model gpt on codex; overlays /work/tools; Pi extensions npm:pi-notes; Pi tools +grep, -bash; agents false"
        )
    );
    let new = json!({ "save": { "name": "New", "folder": "app", "mode": "plan" } });
    let (failed, said) = ask(&tools, Some(7), PROFILES, new).await;
    assert!(
        !failed && said.starts_with("Made the profile.\nNew ("),
        "{said}"
    );
    let change = json!({ "save": { "name": "Release", "effort": "high" } });
    let (failed, said) = ask(&tools, Some(7), PROFILES, change).await;
    assert!(
        !failed && said.starts_with("Changed the profile."),
        "{said}"
    );
    let (failed, said) = ask(&tools, Some(7), PROFILES, json!({ "delete": " Release " })).await;
    assert!(!failed && said.contains("Undo"), "{said}");
    assert_eq!(
        *lock(&world.done),
        [
            (7, "save New".to_owned()),
            (7, "save Release".to_owned()),
            (7, "delete Release".to_owned())
        ]
    );

    for (arguments, says) in [
        (json!({ "save": { "name": " " } }), "name"),
        (json!({ "save": { "name": "A", "color": "x" } }), "color"),
        (
            json!({ "save": { "name": "A" }, "delete": "A" }),
            "not both",
        ),
        (json!({ "delete": "" }), "name of a profile"),
    ] {
        let (failed, said) = ask(&tools, Some(7), PROFILES, arguments).await;
        assert!(failed && said.contains(says), "{said}");
    }
    assert!(
        ask(&tools, None, PROFILES, json!({ "delete": "A" }))
            .await
            .0
    );
    assert_eq!(lock(&world.done).len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workspace_is_made_where_it_was_asked_for_or_says_why_not() {
    let (world, tools) = over(World::new(true));
    let (failed, said) = ask(
        &tools,
        Some(7),
        WORKSPACE_CREATE,
        json!({ "folder": "/work/new" }),
    )
    .await;
    assert_eq!(
        (failed, said.as_str()),
        (false, "Made the workspace /work/new.")
    );
    let (failed, said) = ask(
        &tools,
        Some(7),
        WORKSPACE_CREATE,
        json!({ "folder": "/work/b", "template": "api" }),
    )
    .await;
    assert!(!failed && said.contains("api has no file a."), "{said}");
    assert!(ask(&tools, Some(7), WORKSPACE_CREATE, json!({})).await.0);
    assert!(
        ask(&tools, None, WORKSPACE_CREATE, json!({ "folder": "/a" }))
            .await
            .0
    );
    assert_eq!(lock(&world.done).len(), 2);

    let (_, tools) = over(World {
        refused: Some("Only the user adds one."),
        ..World::new(true)
    });
    let (failed, said) = ask(&tools, Some(7), WORKSPACE_CREATE, json!({ "folder": "/x" })).await;
    assert!(failed && said.contains("Only the user adds one."), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn share_link_with_nothing_to_share_lists_the_familys_links_and_no_other_sessions() {
    let port = |session: u64, port: u16| {
        json!({
            "source": { "kind": "sessionPort", "session": session, "port": port },
            "scope": "tailnet",
            "phase": "shared",
            "address": format!("https://pc:{port}"),
            "askedBy": null,
            "public": null
        })
    };
    let shares = serde_json::from_value(json!({
        "on": true,
        "problem": null,
        "shares": [port(8, 5173), port(9, 4000)],
        "artifacts": [{
            "artifact": "a1",
            "tailnet": null,
            "public": {
                "phase": "starting",
                "address": null,
                "askedBy": "agent",
                "problem": null,
                "allowAt": null,
                "settling": true
            }
        }]
    }))
    .expect("shares");
    let (world, tools) = over(World {
        shares,
        ..World::new(true)
    });
    let (failed, said) = ask(&tools, Some(7), SHARE_LINK, json!({})).await;
    assert_eq!(
        (failed, said.as_str()),
        (
            false,
            "port 5173, on the tailnet: https://pc:5173\nartifact a1, for anyone with the link: not up yet"
        )
    );
    assert!(lock(&world.shared).is_empty(), "nothing was shared");

    let (_, tools) = over(World::new(true));
    let (_, said) = ask(&tools, Some(7), SHARE_LINK, json!({})).await;
    assert_eq!(said, SHARING_OFF);
}
