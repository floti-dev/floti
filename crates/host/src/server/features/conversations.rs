//! What a client that reads a session without drawing its terminal follows
//! and does: `session:conversation` and `conversation:before`, what was said
//! in it, and `session:messages`, `session:enqueue`, `session:sendNow` and
//! `session:cancelQueued`, the texts clients queued for it, and
//! `session:interrupt`, which stops its turn, and `session:answerPrompt`,
//! which answers the prompt it waits on. `conversation:picture` answers a
//! picture a block names, and `session:picture` takes one for a text to come.
//!
//! **A conversation comes from the agent's own records**, read by
//! [`crate::conversation`], and never from the session's screen. Which one a
//! session is in is what its row says, which the activity pass keeps true
//! when the session moves (`/clear`, a resume, a fork); a move is told as a
//! `reset`. A session with none yet, and one whose records could not be read
//! or whose agent keeps none Floti reads, are told apart, and neither as an
//! empty conversation.
//!
//! **A picture** is asked for by its block and place, never by a path: the
//! host finds it again in the record, where the followed conversation already
//! knows it is, and else by reading the record once.
//!
//! **A queued text** waits in the host's own queue
//! (`hosted/children/client.rs`), behind what was sent before it and under
//! the same gates.
//!
//! `session:tasks`, what the agent has running in the background, is served
//! from here too and looked at in [`super::background`], as are
//! `session:changes` and `session:fileEdits`, the files the session and those
//! below it changed, in [`super::changed_files`].
//!
//! These are for the user's own clients. An agent reads a conversation with
//! `session_read` (`server/session_tools/reading.rs`), from the same records.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

use floti_protocol::ClientChannels;
use floti_protocol::channel::Router;
use floti_protocol::channels::sessions::{
    AnsweredPrompt, CancelledMessage, ClientMessage, ConversationBefore, ConversationEvent,
    ConversationPicture, ConversationPictureRequest, ConversationSnapshot, ConversationState,
    EnqueuedMessage, HostSessionKey, InterruptedSession, ModelUse, PicturePiece, ReceivedPicture,
    SentNow, SessionAnswerPrompt, SessionCancelQueued, SessionChangedFiles, SessionConversation,
    SessionEnqueue, SessionFileEdits, SessionInterrupt, SessionMessages, SessionPicture,
    SessionSendNow, SessionTasks,
};
use tokio::runtime::Handle;
use tokio::sync::Notify;

use super::background::Tasks;
use super::blocking::{BlockingRoutes, Keyed};
use super::changed_files::{ChangedBySession, ChangedFilesOf};
use super::{Caller, Feature, FeatureContext};
use crate::agent::AgentBackend;
use crate::agent::live::Background;
use crate::agent::pictures::PictureAt;
use crate::conversation::{self, Change, Found, Readings, RecordStamp, RecordWatch, Tail};
use crate::server::hosted::{ConversationSource, Hosted};
use crate::server::topics::{Followed, Topics};
use crate::session::ClientId;

pub(crate) struct Conversations {
    hosted: Arc<Hosted>,
    conversations: Arc<Topics<Records>>,
    messages: Arc<Topics<Messages>>,
    tasks: Arc<Topics<Tasks>>,
    changed: Arc<ChangedBySession>,
    changed_files: Arc<Topics<ChangedFilesOf>>,
    /// The texts queued and taken back, the turns stopped and the prompts
    /// answered, in the order they were routed for each session.
    queued: Keyed<u64>,
}

impl Conversations {
    /// Serves the channels and starts the task that looks at the queued texts
    /// as they move. Call it from inside a Tokio runtime.
    pub fn new(context: &FeatureContext) -> Self {
        let hosted = Arc::clone(&context.hosted);
        let conversations = Topics::serve(&context.events, Records(Arc::clone(&hosted)));
        let messages = Topics::serve(&context.events, Messages(Arc::clone(&hosted)));
        let tasks = Topics::serve(
            &context.events,
            Tasks {
                hosted: Arc::clone(&hosted),
                conversations: Arc::clone(&conversations),
            },
        );
        let changed = Arc::new(ChangedBySession {
            store: hosted.ledger().shared_store(),
            backends: hosted.backends().to_vec(),
            home: context.workspace.run.home.clone(),
            followed: {
                let conversations = Arc::clone(&conversations);
                Box::new(move |session, conversation, held| {
                    conversations.peek(session, |topic| topic.changes(conversation, held))
                })
            },
            readings: Arc::clone(hosted.readings()),
            reading: Mutex::default(),
            now: Box::new(Instant::now),
        });
        let changed_files = Topics::serve(&context.events, ChangedFilesOf(Arc::clone(&changed)));
        hosted.readings().watch_over();
        let mut settled = hosted.messages_settled();
        let mut moments = hosted.queue_moments();
        let waking = Arc::downgrade(&messages);
        tokio::spawn(async move {
            loop {
                let moved = tokio::select! {
                    moved = settled.changed() => moved,
                    moved = moments.changed() => moved,
                };
                let (Ok(()), Some(messages)) = (moved, waking.upgrade()) else {
                    return;
                };
                messages.wake_all();
            }
        });
        Self {
            hosted,
            conversations,
            messages,
            tasks,
            changed,
            changed_files,
            queued: Keyed::default(),
        }
    }
}

impl Feature for Conversations {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let hosted = || Arc::clone(&self.hosted);
        router
            .handle_blocking::<ConversationBefore, _>(move |request| {
                let hosted = hosted();
                move || {
                    let ConversationSource {
                        backend,
                        conversation,
                        readings,
                        ..
                    } = source(&hosted, request.host_session_id)?;
                    let gone = || {
                        "The session's conversation no longer holds that message. Read it again from its end."
                            .to_owned()
                    };
                    let backend = backend.ok_or_else(|| {
                        "Floti cannot read this session's conversation.".to_owned()
                    })?;
                    conversation::page(
                        &readings,
                        &backend,
                        &conversation.ok_or_else(gone)?,
                        &request.before,
                        usize::try_from(request.limit).unwrap_or(usize::MAX),
                    )
                    .map_err(|err| err.to_string())?
                    .ok_or_else(gone)
                }
            })
            .handle_blocking::<SessionFileEdits, _>(move |request| {
                let changed = Arc::clone(&self.changed);
                let files = Arc::clone(&self.changed_files);
                move || {
                    changed.edits(&request, |page| {
                        files.peek(request.host_session_id, |listing| Some(page(listing)))
                    })
                }
            })
            .handle_blocking::<ConversationPicture, _>(move |request| {
                let hosted = hosted();
                let conversations = Arc::clone(&self.conversations);
                move || {
                    let followed = |conversation: &str| {
                        conversations.peek(request.host_session_id, |topic| {
                            topic.picture(conversation, &request)
                        })
                    };
                    let credentials: Vec<PathBuf> = hosted
                        .backends()
                        .iter()
                        .flat_map(|backend| backend.credential_paths())
                        .collect();
                    let source = source(&hosted, request.host_session_id)?;
                    picture(source, &request, followed, &credentials)
                }
            })
            // In turn with the message that names it.
            .handle_keyed::<SessionPicture, _, _, _>(&self.queued, move |request| {
                let hosted = hosted();
                ([request.host_session_id], move || {
                    hosted
                        .picture_from_client(&request)
                        .map(|received_bytes| ReceivedPicture { received_bytes })
                })
            })
            .handle_keyed::<SessionEnqueue, _, _, _>(&self.queued, move |request| {
                let hosted = hosted();
                ([request.host_session_id], move || {
                    hosted
                        .enqueue_from_client(
                            request.host_session_id,
                            &request.text,
                            &request.pictures,
                            request.once.as_ref(),
                        )
                        .map(|message_id| EnqueuedMessage { message_id })
                })
            })
            .handle_keyed::<SessionCancelQueued, _, _, _>(&self.queued, move |request| {
                let hosted = hosted();
                ([request.host_session_id], move || {
                    hosted
                        .cancel_from_client(request.host_session_id, request.message_id)
                        .map(|cancelled| CancelledMessage { cancelled })
                })
            })
            // It waits on the terminal between its keys. A client that knows
            // the message's id has been told that it is queued. The task goes on
            // where the client leaves, so that nothing is left half typed.
            .handle_later::<SessionSendNow>(move |request| {
                let hosted = hosted();
                let runtime = Handle::try_current()
                    .map_err(|_| "This is served only inside the host's runtime.".to_owned())?;
                let sent = runtime.spawn(async move {
                    hosted
                        .send_now_from_client(request.host_session_id, request.message_id)
                        .await
                });
                Ok(Box::pin(async move {
                    sent.await
                        .map_err(|_| "The host stopped before the message was sent.".to_owned())?
                        .map(|sent| SentNow { sent })
                }))
            })
            .handle_keyed::<SessionInterrupt, _, _, _>(&self.queued, move |request| {
                let hosted = hosted();
                ([request.host_session_id], move || {
                    hosted
                        .interrupt_from_client(request.host_session_id, true)
                        .map(|interrupted| InterruptedSession { interrupted })
                })
            })
            .handle_keyed::<SessionAnswerPrompt, _, _, _>(&self.queued, move |request| {
                let hosted = hosted();
                ([request.host_session_id], move || {
                    hosted
                        .answer_from_client(
                            request.host_session_id,
                            &request.prompt_id,
                            request.answer,
                        )
                        .map(|()| AnsweredPrompt {})
                })
            });
    }

    fn subscriptions_changed(&self, client: ClientId, channels: &ClientChannels<'_>) {
        let sessions =
            |keys: Vec<HostSessionKey>| keys.into_iter().map(|key| key.host_session_id).collect();
        self.conversations
            .follow(client, sessions(channels.keys::<SessionConversation>()));
        self.messages
            .follow(client, sessions(channels.keys::<SessionMessages>()));
        self.tasks
            .follow(client, sessions(channels.keys::<SessionTasks>()));
        self.changed_files
            .follow(client, sessions(channels.keys::<SessionChangedFiles>()));
    }

    fn client_left(&self, client: ClientId) {
        self.conversations.follow(client, Default::default());
        self.messages.follow(client, Default::default());
        self.tasks.follow(client, Default::default());
        self.changed_files.follow(client, Default::default());
    }
}

/// Where session `session`'s conversation is read, with no backend where it
/// keeps no records Floti reads.
///
/// # Errors
///
/// A sentence when there is no such session, or its row cannot be read.
pub(super) fn source(hosted: &Hosted, session: u64) -> Result<ConversationSource, String> {
    let mut source = hosted.conversation_of(session)?;
    source.backend = source
        .backend
        .filter(|backend| backend.live_conversations().is_some());
    Ok(source)
}

/// The piece `request` asks for of a picture in the conversation `source`
/// names. `followed` finds the picture where that conversation is followed;
/// where it does not, the record is read for it.
///
/// # Errors
///
/// A sentence when the conversation holds no such picture, or it cannot be
/// read.
fn picture(
    source: ConversationSource,
    request: &ConversationPictureRequest,
    followed: impl FnOnce(&str) -> Option<(PathBuf, PictureAt)>,
    credentials: &[PathBuf],
) -> Result<PicturePiece, String> {
    let gone = || "The session's conversation no longer holds that picture.".to_owned();
    let backend = source
        .backend
        .ok_or_else(|| "Floti cannot read this session's conversation.".to_owned())?;
    let conversation = source.conversation.ok_or_else(gone)?;
    let (record, at) = match followed(&conversation) {
        Some(found) => found,
        None => {
            let (block, index) = (&request.block_id, index_of(request));
            conversation::picture_in(&source.readings, &backend, &conversation, block, index)
                .map_err(|err| conversation::without_path(&err))?
                .ok_or_else(gone)?
        }
    };
    conversation::picture::piece(&record, &at, request.offset, credentials)
}

fn index_of(request: &ConversationPictureRequest) -> usize {
    usize::try_from(request.index).unwrap_or(usize::MAX)
}

/// The conversation of each session followed.
pub(super) struct Records(Arc<Hosted>);

/// One session's conversation, as it was at the last look.
pub(super) struct Followee {
    session: u64,
    tail: Option<Tail>,
    /// Watches the record the tail reads, or for one to appear.
    watch: Option<RecordWatch>,
    wake: Arc<Notify>,
    state: ConversationState,
    /// The model and context as its agent recorded them last.
    recorded: ModelUse,
    /// The same with the size they count against, as its clients were told.
    using: ModelUse,
    /// What [`Tail::counted_stamp`] was when that was counted.
    counted_at: Option<(u64, Option<SystemTime>)>,
}

impl Followee {
    fn new(session: u64, wake: &Arc<Notify>) -> Self {
        Self {
            session,
            tail: None,
            watch: None,
            wake: Arc::clone(wake),
            state: ConversationState::None,
            recorded: ModelUse::default(),
            using: ModelUse::default(),
            counted_at: None,
        }
    }

    /// Looks at the conversation `source` names: the events that lead to what
    /// it is now.
    fn look(&mut self, source: Result<ConversationSource, String>) -> Vec<ConversationEvent> {
        let before = (self.state, self.conversation());
        let launched = (source.as_ref())
            .map(|source| source.launched.clone())
            .unwrap_or_default();
        let (state, found) = match source {
            Ok(ConversationSource {
                backend: Some(backend),
                conversation: Some(conversation),
                readings,
                ..
            }) => self.read(&readings, &backend, conversation),
            Ok(ConversationSource { backend, .. }) => {
                self.tail = None;
                let state = match backend {
                    Some(_) => ConversationState::None,
                    None => ConversationState::Unknown,
                };
                (state, Found::Same)
            }
            Err(why) => (self.unknown(&why), Found::Same),
        };
        self.state = state;
        self.watch_record();
        let recorded = self.read_tail().map(Tail::using).unwrap_or_default();
        // Taken before it is read, so that a change meanwhile is read again.
        let counted_at = self
            .read_tail()
            .and_then(|tail| tail.counted_stamp(&launched));
        // Its settings are read again at what it records, not at every look.
        let using = match self.read_tail() {
            Some(_)
                if matches!(found, Found::Same)
                    && recorded == self.recorded
                    && counted_at == self.counted_at =>
            {
                self.using.clone()
            }
            Some(tail) => tail.counted(&launched),
            None => ModelUse::default(),
        };
        self.recorded = recorded;
        self.counted_at = counted_at;
        let changed_use = (using != self.using).then(|| using.clone());
        self.using = using;
        if before != (self.state, self.conversation()) {
            return vec![self.reset()];
        }
        let mut events: Vec<ConversationEvent> = match found {
            Found::Same | Found::NoRecord => Vec::new(),
            Found::Afresh => return vec![self.reset()],
            Found::More { new, changed } => conversation::in_messages(new)
                .into_iter()
                .map(|blocks| ConversationEvent::Append {
                    blocks,
                    using: None,
                })
                .chain(
                    changed
                        .into_iter()
                        .map(|block| ConversationEvent::Update { block }),
                )
                .collect(),
        };
        if changed_use.is_some() {
            match events.first_mut() {
                Some(ConversationEvent::Append { using, .. }) => *using = changed_use,
                _ => events.push(ConversationEvent::Append {
                    blocks: Vec::new(),
                    using: changed_use,
                }),
            }
        }
        events
    }

    /// The tail, where the conversation could be read.
    fn read_tail(&self) -> Option<&Tail> {
        self.tail
            .as_ref()
            .filter(|_| self.state == ConversationState::Ready)
    }

    fn read(
        &mut self,
        readings: &Readings,
        backend: &Arc<dyn AgentBackend>,
        conversation: String,
    ) -> (ConversationState, Found) {
        let tail = match &mut self.tail {
            Some(tail) if tail.conversation_id() == conversation => tail,
            tail => tail.insert(readings.follow(backend, conversation)),
        };
        if self.watch.as_ref().is_some_and(RecordWatch::appeared) {
            tail.look_again();
        }
        match tail.read_latest() {
            Ok(Found::NoRecord) => (ConversationState::None, Found::NoRecord),
            Ok(found) => {
                // Its latest blocks are told now, and the rest as a reset.
                tail.read_the_rest(&self.wake);
                (ConversationState::Ready, found)
            }
            Err(err) => (self.unknown(&conversation::without_path(&err)), Found::Same),
        }
    }

    /// The conversation could not be read, for the reason `why`, which the
    /// log is told once.
    fn unknown(&self, why: &str) -> ConversationState {
        if self.state != ConversationState::Unknown {
            log_line!(
                "floti host: session {}'s conversation could not be read: {why}",
                self.session
            );
        }
        ConversationState::Unknown
    }

    /// Where the picture `request` asks for is, where this is conversation
    /// `conversation` and it holds it.
    fn picture(
        &self,
        conversation: &str,
        request: &ConversationPictureRequest,
    ) -> Option<(PathBuf, PictureAt)> {
        let tail = self.tail.as_ref()?;
        (tail.conversation_id() == conversation)
            .then(|| tail.picture(&request.block_id, index_of(request)))?
    }

    /// What conversation `conversation` says runs in the background, as
    /// [`Tail::background`] answers it, where this is that one and the whole
    /// of it was read.
    pub(super) fn background(&self, conversation: &str) -> Option<Option<Vec<Background>>> {
        let tail = self.tail.as_ref()?;
        (tail.conversation_id() == conversation && tail.is_whole()).then(|| match self.state {
            ConversationState::Ready => tail.background(),
            ConversationState::None => Some(Vec::new()),
            ConversationState::Unknown => None,
        })
    }

    /// What conversation `conversation` changed in files and the record that
    /// says so, where this is that one and the whole of it was read. The inner one is
    /// `None` where that is the record as it was at `held`.
    pub(super) fn changes(
        &self,
        conversation: &str,
        held: Option<&RecordStamp>,
    ) -> Option<Option<(RecordStamp, Vec<Change>)>> {
        let tail = self.read_tail().filter(|tail| tail.is_whole())?;
        let stamp = tail.stamp()?;
        (tail.conversation_id() == conversation)
            .then(|| (Some(&stamp) != held).then(|| (stamp, tail.changes())))
    }

    /// The conversation it is told to be in: none where nothing is recorded.
    fn conversation(&self) -> Option<String> {
        self.tail
            .as_ref()
            .filter(|_| self.state != ConversationState::None)
            .map(|tail| tail.conversation_id().to_owned())
    }

    fn watch_record(&mut self) {
        let on = self.tail.as_ref().and_then(Tail::watched);
        if self.watch.as_ref().map(RecordWatch::on) != on.as_ref() {
            self.watch = on.map(|on| RecordWatch::start(on, Arc::clone(&self.wake)));
        }
    }

    fn reset(&self) -> ConversationEvent {
        ConversationEvent::Reset {
            snapshot: self.snapshot(),
        }
    }

    fn snapshot(&self) -> ConversationSnapshot {
        let tail = self.read_tail();
        let latest = tail.map(Tail::latest).unwrap_or_default();
        ConversationSnapshot {
            state: self.state,
            conversation_id: self.conversation(),
            blocks: latest.blocks,
            has_earlier: latest.has_earlier,
            before: latest.before,
            using: Some(self.using.clone()).filter(|using| *using != ModelUse::default()),
        }
    }
}

impl Records {
    /// Has `using` name a local model as people do, where its agent recorded
    /// the id.
    fn name(&self, using: &mut Option<ModelUse>) {
        if let Some(model) = using.as_mut().and_then(|using| using.model.as_mut()) {
            *model = self.0.model_shown(std::mem::take(model));
        }
    }
}

impl Followed for Records {
    type Channel = SessionConversation;
    type Topic = Followee;

    fn open(&self, session: u64, wake: &Arc<Notify>) -> Result<Followee, String> {
        self.0.conversation_of(session)?;
        Ok(Followee::new(session, wake))
    }

    fn look(&self, topic: &mut Followee) -> Result<Vec<ConversationEvent>, String> {
        let mut events = topic.look(source(&self.0, topic.session));
        for event in &mut events {
            match event {
                ConversationEvent::Reset { snapshot } => self.name(&mut snapshot.using),
                ConversationEvent::Append { using, .. } => self.name(using),
                _ => {}
            }
        }
        Ok(events)
    }

    fn snapshot(&self, topic: &Followee) -> ConversationSnapshot {
        let mut snapshot = topic.snapshot();
        self.name(&mut snapshot.using);
        snapshot
    }
}

/// The texts clients queued for each session followed.
struct Messages(Arc<Hosted>);

impl Followed for Messages {
    type Channel = SessionMessages;
    type Topic = (u64, Vec<ClientMessage>);

    fn open(&self, session: u64, _wake: &Arc<Notify>) -> Result<Self::Topic, String> {
        self.0.conversation_of(session)?;
        Ok((session, Vec::new()))
    }

    fn look(&self, (session, told): &mut Self::Topic) -> Result<Vec<Vec<ClientMessage>>, String> {
        let now = self.0.client_messages(*session)?;
        if now == *told {
            return Ok(Vec::new());
        }
        told.clone_from(&now);
        Ok(vec![now])
    }

    fn snapshot(&self, (_, told): &Self::Topic) -> Vec<ClientMessage> {
        told.clone()
    }
}

#[cfg(test)]
mod tests {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    use floti_protocol::channels::sessions::{ContextUse, ConversationBlock};
    use serde_json::json;

    use super::*;
    use crate::agent::launch_folder::{ContextTold, write_context};
    use crate::agent::live::LaunchedWith;
    use crate::agent::{ClaudeCodeBackend, claude_code::ClaudeCodeSettings};
    use crate::platform::process_tree::Native as NativeTree;
    use crate::testkit::pictures::png;
    use crate::testkit::{FakeAgent, TestDirs};

    struct Fixture {
        backend: Arc<dyn AgentBackend>,
        readings: Arc<Readings>,
        projects: PathBuf,
        launched: LaunchedWith,
        _dirs: TestDirs,
    }

    impl Fixture {
        fn new() -> Self {
            let dirs = TestDirs::new();
            let config_dir = dirs.home.join(".claude");
            let projects = config_dir.join("projects");
            std::fs::create_dir_all(projects.join("p")).unwrap();
            // What its hook was told, so that nothing of this computer's own
            // environment is read.
            let folder = dirs.data.join("launch");
            std::fs::create_dir_all(&folder).unwrap();
            write_context(&folder, ContextTold::default()).unwrap();
            let launched = LaunchedWith {
                cwd: dirs.home.join("work"),
                argv: Vec::new(),
                folder: Some(folder),
            };
            let settings = ClaudeCodeSettings {
                search_first: Vec::new(),
                program: "claude".into(),
                leading_args: Vec::new(),
                config_dir,
                pass_config_dir: true,
                sign_in_var: None,
            };
            Self {
                backend: Arc::new(ClaudeCodeBackend::new(settings, Arc::new(NativeTree))),
                readings: Arc::default(),
                projects,
                launched,
                _dirs: dirs,
            }
        }

        fn say(&self, conversation: &str, text: &str) {
            self.record(conversation, text, json!(text));
        }

        fn record(&self, conversation: &str, uuid: &str, content: serde_json::Value) {
            self.row(
                conversation,
                &json!({
                    "type": "user", "uuid": uuid, "timestamp": "2026-10-09T08:53:20.000Z",
                    "message": { "content": content },
                }),
            );
        }

        fn row(&self, conversation: &str, row: &serde_json::Value) {
            use std::io::Write as _;
            let file = self
                .projects
                .join("p")
                .join(format!("{conversation}.jsonl"));
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)
                .unwrap();
            writeln!(file, "{row}").unwrap();
        }

        fn look(&self, topic: &mut Followee, conversation: Option<&str>) -> Vec<ConversationEvent> {
            topic.look(Ok(ConversationSource {
                backend: Some(Arc::clone(&self.backend)),
                conversation: conversation.map(str::to_owned),
                runs_since: Some(0),
                launched: self.launched.clone(),
                readings: Arc::clone(&self.readings),
            }))
        }
    }

    fn ids(blocks: &[ConversationBlock]) -> Vec<&str> {
        blocks.iter().map(|block| block.id.as_str()).collect()
    }

    /// The one event `events` is, a reset: its state, conversation and
    /// blocks.
    fn reset(events: &[ConversationEvent]) -> (ConversationState, Option<&str>, Vec<&str>) {
        let [ConversationEvent::Reset { snapshot }] = events else {
            panic!("one reset, not {events:?}");
        };
        (
            snapshot.state,
            snapshot.conversation_id.as_deref(),
            ids(&snapshot.blocks),
        )
    }

    const ONE: &str = "0b9e2f6a-1c1d-4a57-9d2e-5c0f3a7b8d10";
    const TWO: &str = "0b9e2f6a-1c1d-4a57-9d2e-5c0f3a7b8d11";

    #[test]
    fn a_session_with_nothing_recorded_is_none_then_its_blocks_come_one_by_one() {
        let fx = Fixture::new();
        let mut topic = Followee::new(1, &Arc::new(Notify::new()));
        assert_eq!(fx.look(&mut topic, None), []);
        assert_eq!(topic.snapshot().state, ConversationState::None);
        // It has an id before its agent writes the first prompt.
        assert_eq!(fx.look(&mut topic, Some(ONE)), []);
        assert_eq!(topic.snapshot().conversation_id, None);

        fx.say(ONE, "a");
        assert_eq!(
            reset(&fx.look(&mut topic, Some(ONE))),
            (ConversationState::Ready, Some(ONE), vec!["a:0"])
        );
        fx.say(ONE, "b");
        let events = fx.look(&mut topic, Some(ONE));
        let [ConversationEvent::Append { blocks, .. }] = &events[..] else {
            panic!("one append, not {events:?}");
        };
        assert_eq!(ids(blocks), ["b:0"]);
        assert_eq!(ids(&topic.snapshot().blocks), ["a:0", "b:0"]);
    }

    #[tokio::test]
    async fn a_long_conversation_is_told_from_its_end_and_then_with_what_came_before() {
        let fx = Fixture::new();
        // Of a record over 4 MB the end is read first.
        let long = "word ".repeat(2_000);
        for n in 0..500 {
            fx.record(ONE, &format!("u{n}"), json!(long));
        }
        let wake = Arc::new(Notify::new());
        let mut topic = Followee::new(1, &wake);
        let told = fx.look(&mut topic, Some(ONE));
        let (_, _, latest) = reset(&told);
        assert_eq!(latest.last(), Some(&"u499:0"));
        let snapshot = topic.snapshot();
        assert!(snapshot.has_earlier);
        assert_eq!(snapshot.before, None, "it is not known yet");
        assert_eq!(topic.background(ONE), None, "nor what runs");
        assert!(topic.changes(ONE, None).is_none());
        // A phone is given fewer, and no count of those alone.
        let on_phone = conversation::last_of(snapshot, 30);
        assert_eq!((on_phone.blocks.len(), on_phone.before), (30, None));

        // What watches the record wakes it too.
        while !topic.tail.as_ref().is_some_and(Tail::is_whole) {
            let woken = tokio::time::timeout(crate::testkit::PATIENCE, wake.notified());
            woken.await.expect("the whole record is read");
        }
        let again = fx.look(&mut topic, Some(ONE));
        assert_eq!(reset(&again).2, latest);
        assert!(topic.snapshot().before.is_some());
        assert!(topic.background(ONE).is_some());
        assert_eq!(fx.look(&mut topic, Some(ONE)), []);
    }

    #[test]
    fn the_model_and_context_are_told_with_the_snapshot_then_only_as_they_change() {
        let fx = Fixture::new();
        let answer = |uuid: &str, model: &str, tokens: u64| {
            fx.row(
                ONE,
                &json!({
                    "type": "assistant", "uuid": uuid, "timestamp": "2026-10-09T08:53:20.000Z",
                    "message": {
                        "model": model, "usage": { "input_tokens": tokens },
                        "content": [{ "type": "text", "text": uuid }],
                    },
                }),
            );
        };
        let using = |model: &str, tokens: u64, window: u64| ModelUse {
            model: Some(model.to_owned()),
            context: Some(ContextUse {
                tokens,
                window: Some(window),
            }),
        };
        let mut topic = Followee::new(1, &Arc::new(Notify::new()));
        fx.say(ONE, "a");
        fx.look(&mut topic, Some(ONE));
        assert_eq!(topic.snapshot().using, None);

        answer("b", "claude-opus-5", 320_000);
        let now = using("claude-opus-5", 320_000, 400_000);
        let events = fx.look(&mut topic, Some(ONE));
        let [
            ConversationEvent::Append {
                blocks,
                using: told,
            },
        ] = &events[..]
        else {
            panic!("one append, not {events:?}");
        };
        assert_eq!((ids(blocks), told.as_ref()), (vec!["b:0"], Some(&now)));
        assert_eq!(topic.snapshot().using, Some(now));

        // Not again while they are the same.
        answer("c", "claude-opus-5", 320_000);
        let events = fx.look(&mut topic, Some(ONE));
        let [ConversationEvent::Append { using: None, .. }] = &events[..] else {
            panic!("one append with no change, not {events:?}");
        };

        // A compaction says nothing in the conversation.
        fx.row(
            ONE,
            &json!({
                "type": "system", "subtype": "compact_boundary", "uuid": "d",
                "compactMetadata": { "preTokens": 320_000, "postTokens": 30_000 },
            }),
        );
        assert_eq!(
            fx.look(&mut topic, Some(ONE)),
            [ConversationEvent::Append {
                blocks: Vec::new(),
                using: Some(using("claude-opus-5", 30_000, 400_000)),
            }]
        );
        // A size set since is read at the next answer.
        let settings = fx.projects.with_file_name("settings.json");
        std::fs::write(settings, r#"{ "autoCompactWindow": 500000 }"#).unwrap();
        assert_eq!(fx.look(&mut topic, Some(ONE)), []);
        answer("f", "claude-opus-5", 30_000);
        fx.look(&mut topic, Some(ONE));
        let set = using("claude-opus-5", 30_000, 500_000);
        assert_eq!(topic.snapshot().using, Some(set));
        // Another conversation has its own.
        fx.say(TWO, "e");
        fx.look(&mut topic, Some(TWO));
        assert_eq!(topic.snapshot().using, None);
    }

    #[test]
    fn a_picture_is_found_where_it_is_followed_and_where_it_is_not() {
        let fx = Fixture::new();
        fx.say(ONE, "a");
        let whole = png(8, 6);
        fx.record(
            ONE,
            "b",
            json!([
                { "type": "text", "text": "look" },
                { "type": "image", "source": { "type": "base64", "data": BASE64_STANDARD.encode(&whole) } },
            ]),
        );
        let mut topic = Followee::new(1, &Arc::new(Notify::new()));
        fx.look(&mut topic, Some(ONE));
        let asked = |block: &str, index: u32, offset: u64| ConversationPictureRequest {
            host_session_id: 1,
            block_id: block.to_owned(),
            index,
            offset,
        };
        let source = |conversation: &str| ConversationSource {
            backend: Some(Arc::clone(&fx.backend)),
            conversation: Some(conversation.to_owned()),
            runs_since: Some(0),
            launched: LaunchedWith::default(),
            readings: Arc::clone(&fx.readings),
        };
        let answer = |request: &ConversationPictureRequest, follows: bool| {
            let followed = |conversation: &str| {
                let found = topic.picture(conversation, request);
                assert!(found.is_some() || request.block_id != "b:0" || request.index > 0);
                found.filter(|_| follows)
            };
            picture(source(ONE), request, followed, &[])
        };
        for follows in [true, false] {
            let piece = answer(&asked("b:0", 0, 3), follows).unwrap();
            assert_eq!(piece.media_type, "image/png");
            assert_eq!(piece.total_bytes, whole.len() as u64);
            assert_eq!(piece.body.0, whole[3..]);
            for (block, index) in [("b:0", 1), ("a:0", 0), ("../b:0", 0)] {
                let refused = answer(&asked(block, index, 0), follows).unwrap_err();
                assert!(refused.contains("no longer holds"), "{refused}");
            }
        }
        // A session that moved on shows none of the conversation it left.
        assert_eq!(topic.picture(TWO, &asked("b:0", 0, 0)), None);
    }

    /// Pi writes how full its context is beside the record, after the turn.
    #[test]
    fn a_context_the_agent_tells_beside_its_record_is_told_as_it_changes() {
        let dirs = TestDirs::new();
        let pi = crate::testkit::FakePi::install(&dirs);
        let kept = pi.agent_dir().join("sessions");
        std::fs::create_dir_all(&kept).unwrap();
        let said = json!({
            "type": "message", "id": "a", "parentId": null,
            "timestamp": "2026-12-26T10:00:00.000Z",
            "message": { "role": "user", "content": "go" },
        });
        std::fs::write(
            kept.join(format!("2026-12-26T10-00-00-000Z_{ONE}.jsonl")),
            format!("{said}\n"),
        )
        .unwrap();
        let launch = dirs.folder("launch");
        let note = |tokens: u64| {
            let note = json!({
                "version": 1, "sessionId": ONE, "contextTokens": tokens,
                "contextWindow": 1000, "commands": [],
            });
            std::fs::write(launch.join("pi.json"), note.to_string()).unwrap();
        };
        let backend: Arc<dyn AgentBackend> = Arc::new(pi.backend());
        let readings = Arc::default();
        let mut topic = Followee::new(1, &Arc::new(Notify::new()));
        let mut look = || {
            topic.look(Ok(ConversationSource {
                backend: Some(Arc::clone(&backend)),
                conversation: Some(ONE.to_owned()),
                runs_since: Some(0),
                launched: LaunchedWith {
                    folder: Some(launch.clone()),
                    ..LaunchedWith::default()
                },
                readings: Arc::clone(&readings),
            }))
        };
        note(5);
        assert_eq!(look().len(), 1);
        assert_eq!(look(), []);
        note(250);
        assert_eq!(
            look(),
            [ConversationEvent::Append {
                blocks: Vec::new(),
                using: Some(ModelUse {
                    model: None,
                    context: Some(ContextUse {
                        tokens: 250,
                        window: Some(1000),
                    }),
                }),
            }]
        );
        assert_eq!(look(), []);
    }

    #[test]
    fn a_session_that_moves_to_another_conversation_is_told_it_as_a_reset() {
        let fx = Fixture::new();
        let mut topic = Followee::new(1, &Arc::new(Notify::new()));
        fx.say(ONE, "a");
        fx.look(&mut topic, Some(ONE));
        assert_eq!(
            reset(&fx.look(&mut topic, Some(TWO))),
            (ConversationState::None, None, vec![])
        );
        fx.say(TWO, "b");
        assert_eq!(
            reset(&fx.look(&mut topic, Some(TWO))),
            (ConversationState::Ready, Some(TWO), vec!["b:0"])
        );
        assert_eq!(
            reset(&fx.look(&mut topic, Some(ONE))),
            (ConversationState::Ready, Some(ONE), vec!["a:0"])
        );
    }

    #[test]
    fn records_that_cannot_be_read_and_an_agent_with_none_are_unknown_never_empty() {
        let fx = Fixture::new();
        let mut topic = Followee::new(1, &Arc::new(Notify::new()));
        // The records' folder is a file: it cannot be listed.
        std::fs::remove_dir_all(&fx.projects).unwrap();
        std::fs::write(&fx.projects, "").unwrap();
        assert_eq!(
            reset(&fx.look(&mut topic, Some(ONE))),
            (ConversationState::Unknown, Some(ONE), vec![])
        );
        assert_eq!(fx.look(&mut topic, Some(ONE)), [], "told once");
        std::fs::remove_file(&fx.projects).unwrap();
        std::fs::create_dir_all(fx.projects.join("p")).unwrap();
        fx.say(ONE, "a");
        assert_eq!(
            reset(&fx.look(&mut topic, Some(ONE))),
            (ConversationState::Ready, Some(ONE), vec!["a:0"])
        );

        let silent: Arc<dyn AgentBackend> =
            Arc::new(FakeAgent::new("agent", &TestDirs::new()).backend([""]));
        assert!(silent.live_conversations().is_none());
        assert_eq!(
            reset(&topic.look(Ok(ConversationSource {
                backend: None,
                conversation: Some(ONE.to_owned()),
                runs_since: Some(0),
                launched: LaunchedWith::default(),
                readings: Arc::default(),
            }))),
            (ConversationState::Unknown, None, vec![])
        );
        assert_eq!(topic.look(Err("no store".to_owned())), []);
    }
}
