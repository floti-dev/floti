//! A host whose one backend is the backend under test, and what a scenario
//! does with it: start sessions, type into them, read what their fake did.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::agent_definitions::{AgentDefinition, DefinitionSource, FixedDefinitions};
use floti_host::platform::process_tree::{Native as NativeTree, ProcessTree};
use floti_host::platform::socket::Endpoint;
use floti_host::server::{HostConfig, HostRun};
use floti_host::session::LAUNCH_DIR_ENV;
use floti_host::testkit::{
    PATIENCE, RunningHost, TestClient, TestDirs, eventually, path_without_agents,
};
use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::common::SessionRecord;
use floti_protocol::channels::sessions::EffortLevel;
use floti_protocol::channels::sessions::{
    CloseSessionRequest, LaunchSessionRequest, SessionClose, SessionLaunch, SessionList,
    SessionStart, StartSessionRequest,
};
use floti_protocol::{BackendId, Knowable};
use serde_json::{Value, json};

use super::http::{Called, call};
use super::subject::{Run, Subject, resolved};

pub const TERMINAL: &[&str] = &["terminal"];

/// The Floti agent with rules of its own: one command allowed and one denied.
pub const RULED: &str = "ruled";
pub const RULED_ALLOWS: &str = "Bash(git status:*)";
pub const RULED_DENIES: &str = "Bash(rm:*)";

/// The Floti agent with a body.
pub const BRIEFED: &str = "briefed";
pub const BODY: &str = "Answer in one line.";

/// The Floti agent that gives the backend under test the model and effort
/// [`choice`] picks.
pub const CHOOSING: &str = "choosing";

/// The Floti agent that gives the backend under test a model and an effort
/// that model lacks, where [`lacking`] finds one.
pub const LACKING: &str = "lacking";

/// A model the backend offers and a level it has that the model does not
/// take, where it has one.
pub fn lacking(backend: &dyn AgentBackend) -> Option<(String, EffortLevel)> {
    backend.models().into_iter().find_map(|model| {
        let takes = backend.efforts_of(&model);
        backend
            .efforts()
            .into_iter()
            .find(|level| !takes.contains(level))
            .map(|level| (model, level))
    })
}

/// A model the backend offers and an effort that model takes, each where
/// the backend has any: its first model, and that model's highest level.
pub fn choice(backend: &dyn AgentBackend) -> (Option<String>, Option<EffortLevel>) {
    let model = backend.models().into_iter().next();
    let efforts = model
        .as_deref()
        .map_or_else(|| backend.efforts(), |model| backend.efforts_of(model));
    (model, efforts.last().cloned())
}

/// The stream a scenario types into a session on.
const TYPING: u64 = 1;

/// A host on `S`, with the agents above and a workspace profile whose folder
/// holds the projects sessions start in.
pub struct World<S: Subject> {
    pub subject: S,
    pub endpoint: Endpoint,
    /// The workspace profile's folder, which Floti tracks.
    pub work: PathBuf,
    /// Last: fields drop in order.
    pub dirs: TestDirs,
}

impl<S: Subject> World<S> {
    pub fn new() -> Self {
        let dirs = TestDirs::new();
        Self {
            subject: S::new(&dirs),
            endpoint: dirs.endpoint(),
            work: resolved(&dirs.folder("workspace")),
            dirs,
        }
    }

    /// The backend under test, as the scenarios ask it what it has.
    /// The backend under test, with the choices it reads from its agent
    /// read.
    pub fn backend(&self) -> Arc<dyn AgentBackend> {
        let backend = self.subject.backend();
        backend.read_choices_ahead();
        backend.choices_read_within(PATIENCE);
        backend
    }

    fn config(&self, beside: Vec<Arc<dyn AgentBackend>>) -> HostConfig {
        HostConfig {
            run: HostRun {
                node: Some(floti_host::testkit::node().to_path_buf()),
                ..HostRun::default()
            },
            folders: self.dirs.folders(),
            endpoint: self.endpoint.clone(),
            backends: std::iter::once(self.subject.backend())
                .chain(beside)
                .collect(),
            inherited_env: std::env::vars_os()
                .filter(|(key, _)| {
                    let key = key.to_string_lossy();
                    ![
                        "SHELL",
                        "HOME",
                        "USERPROFILE",
                        "LOCALAPPDATA",
                        "PATH",
                        LAUNCH_DIR_ENV,
                    ]
                    .iter()
                    .any(|name| key.eq_ignore_ascii_case(name))
                })
                .chain([
                    (OsString::from("SHELL"), OsString::from("/bin/sh")),
                    (OsString::from("PATH"), path_without_agents()),
                    (
                        OsString::from("HOME"),
                        self.dirs.home.clone().into_os_string(),
                    ),
                    (
                        OsString::from("USERPROFILE"),
                        self.dirs.home.clone().into_os_string(),
                    ),
                    (
                        OsString::from("LOCALAPPDATA"),
                        self.dirs.local_app_data().into_os_string(),
                    ),
                ])
                .collect(),
        }
    }

    /// A host that serves once this returns, with the workspace tracked.
    pub async fn host(&self) -> RunningHost {
        self.host_with(Vec::new()).await
    }

    /// [`World::host`] with `beside` among its backends, after the one under
    /// test.
    pub async fn host_with(&self, beside: Vec<Arc<dyn AgentBackend>>) -> RunningHost {
        let backend = [BackendId::new(S::ID)];
        let mut ruled = AgentDefinition::new(RULED, backend.clone());
        ruled.allowed_tools = vec![RULED_ALLOWS.to_owned()];
        ruled.disallowed_tools = vec![RULED_DENIES.to_owned()];
        let mut briefed = AgentDefinition::new(BRIEFED, backend.clone());
        briefed.instructions = BODY.to_owned();
        let mut choosing = AgentDefinition::new(CHOOSING, backend.clone());
        let under_test = self.backend();
        let (model, effort) = choice(under_test.as_ref());
        if let Some(model) = model {
            choosing.models.insert(S::ID.to_owned(), model);
        }
        if let Some(effort) = effort {
            choosing.efforts.insert(S::ID.to_owned(), effort);
        }
        let mut definitions = vec![ruled, briefed, choosing];
        if let Some((model, level)) = lacking(under_test.as_ref()) {
            let mut agent = AgentDefinition::new(LACKING, backend);
            agent.models.insert(S::ID.to_owned(), model);
            agent.efforts.insert(S::ID.to_owned(), level);
            definitions.push(agent);
        }
        let source: Arc<dyn DefinitionSource> = Arc::new(FixedDefinitions(definitions));
        let config = self.config(beside);
        let (host, ()) = RunningHost::start_with(config, move |host| host.use_agents(source));
        // A client is welcomed once the host serves.
        drop(self.client().await);
        self.profile("workspace", &self.work.clone(), &[]);
        host
    }

    pub async fn client(&self) -> TestClient {
        TestClient::connect(&self.endpoint, TERMINAL).await
    }

    /// A folder in the workspace, which Floti tracks, with a space in its
    /// name.
    pub fn project(&self, name: &str) -> PathBuf {
        resolved(&self.dirs.folder(&format!("workspace/{name}")))
    }

    /// A folder of the test's tree, outside the workspace.
    pub fn folder(&self, name: &str) -> PathBuf {
        resolved(&self.dirs.folder(name))
    }

    fn db(&self) -> rusqlite::Connection {
        let db =
            rusqlite::Connection::open(self.dirs.data.join("floti.db")).expect("open floti.db");
        db.busy_timeout(PATIENCE)
            .expect("wait for the host's writes");
        db
    }

    /// A saved profile at `root` that composes `overlays` in, as the
    /// profiles editor writes one.
    pub fn profile(&self, name: &str, root: &Path, overlays: &[PathBuf]) -> u64 {
        let db = self.db();
        db.execute(
            "INSERT INTO profiles (name, root, overlays, access) VALUES (?1, ?2, ?3, '[]')",
            rusqlite::params![
                name,
                text(root),
                json!(overlays.iter().map(|path| text(path)).collect::<Vec<_>>()).to_string(),
            ],
        )
        .expect("insert a profile");
        u64::try_from(db.last_insert_rowid()).unwrap()
    }

    /// A saved profile at `root` that gives `model` and `effort`, as the
    /// profiles editor writes one.
    pub fn profile_choosing(
        &self,
        name: &str,
        root: &Path,
        model: Option<&str>,
        effort: Option<EffortLevel>,
    ) -> u64 {
        let db = self.db();
        let effort = effort.map(|effort| {
            serde_json::to_value(effort)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned()
        });
        // Each is kept under the backend it is for, as the editor saves it.
        let keyed = |value: Option<String>| {
            serde_json::to_string(
                &value
                    .map(|value| (S::ID.to_owned(), value))
                    .into_iter()
                    .collect::<std::collections::BTreeMap<_, _>>(),
            )
            .unwrap()
        };
        db.execute(
            "INSERT INTO profiles (name, root, overlays, access, models, efforts) \
             VALUES (?1, ?2, '[]', '[]', ?3, ?4)",
            rusqlite::params![
                name,
                text(root),
                keyed(model.map(str::to_owned)),
                keyed(effort)
            ],
        )
        .expect("insert a profile");
        u64::try_from(db.last_insert_rowid()).unwrap()
    }

    /// What a client asks to start a session named `name` on `S` in `folder`.
    pub fn request(&self, folder: &Path, name: &str) -> StartSessionRequest {
        StartSessionRequest {
            cwd: text(folder),
            cols: 80,
            rows: 24,
            name: Some(name.to_owned()),
            backend: Some(BackendId::new(S::ID)),
            ..StartSessionRequest::default()
        }
    }

    /// What a client asks to launch a session named `name` on `S` in
    /// `folder` as the agent `agent`, in `mode`: the launch that applies the
    /// agent's definition, its rules among it.
    pub fn launch_request(
        &self,
        folder: &Path,
        name: &str,
        agent: &str,
        mode: PermissionMode,
    ) -> LaunchSessionRequest {
        LaunchSessionRequest {
            cwd: text(folder),
            project_path: None,
            name: Some(name.to_owned()),
            profile_id: None,
            permission_mode: Some(mode),
            resume: None,
            backend: Some(BackendId::new(S::ID)),
            agent: Some(agent.to_owned()),
            chosen: None,
            cols: 80,
            rows: 24,
        }
    }

    /// A session launched by a client that is gone once it has launched, and
    /// the run its fake recorded.
    pub async fn launch(&self, request: LaunchSessionRequest) -> Session {
        let mut client = self.client().await;
        let launched = client
            .request::<SessionLaunch>(&request)
            .await
            .unwrap_or_else(|err| panic!("{} launches a session: {err:?}", S::ID));
        drop(client);
        self.session_of(launched.session, &[]).await
    }

    /// A session started by a client that is gone once it has started, and
    /// the run its fake recorded.
    pub async fn start(&self, request: StartSessionRequest) -> Session {
        let mut client = self.client().await;
        let record = client
            .request::<SessionStart>(&request)
            .await
            .unwrap_or_else(|err| panic!("{} starts a session: {err:?}", S::ID));
        drop(client);
        self.session_of(record, &[]).await
    }

    /// A session started on `other`, another backend this world's host has
    /// beside the one under test, by a client that is gone once it has
    /// started, and the run `other`'s fake recorded.
    pub async fn start_on<P: Subject>(&self, other: &P, request: StartSessionRequest) -> Session {
        let mut client = self.client().await;
        let record = client
            .request::<SessionStart>(&request)
            .await
            .unwrap_or_else(|err| panic!("{} starts a session: {err:?}", P::ID));
        drop(client);
        let first = P::first_prompt(&record);
        self.session_in(|| other.runs(), record, &[], first).await
    }

    /// The session `record` is, once its fake has recorded a run other than
    /// those in `seen`.
    pub async fn session_of(&self, record: SessionRecord, seen: &[&Run]) -> Session {
        let first = S::first_prompt(&record);
        self.session_in(|| self.subject.runs(), record, seen, first)
            .await
    }

    /// The session `record` is, once the fake whose runs `runs` reads has
    /// recorded a run other than those in `seen`.
    async fn session_in(
        &self,
        runs: impl Fn() -> Vec<Run>,
        mut record: SessionRecord,
        seen: &[&Run],
        first_prompt: Option<&str>,
    ) -> Session {
        let is_new = |run: &Run| seen.iter().all(|before| before.id != run.id);
        // An agent that picks its own conversation names it once it starts,
        // through its hook; the row learns it then. One that starts only at
        // its first prompt is given that prompt first.
        let conversation = match record.conversation_id.clone() {
            Some(conversation) => conversation,
            None => {
                if let Some(line) = first_prompt {
                    // Typed once the agent reads its terminal, as a person
                    // would: keys that reach a Unix terminal before the
                    // agent makes it raw are cooked by its line discipline,
                    // and Enter arrives as a newline that submits nothing.
                    eventually("the agent to read its terminal", || {
                        runs()
                            .into_iter()
                            .find(|run| {
                                run.listening
                                    && is_new(run)
                                    && run.launch_dir.as_deref().is_some_and(|folder| {
                                        record.argv.iter().any(|arg| Path::new(arg) == folder)
                                    })
                            })
                            .map(|_| ())
                    })
                    .await;
                    self.press_into(record.id, &format!("{line}\r")).await;
                }
                let named = eventually("the agent to name its conversation", || {
                    self.row_text(record.id, "last_claude_session_id")
                })
                .await;
                record.conversation_id = Some(named.clone());
                named
            }
        };
        // An agent records its run as it starts and what it reads as it reads
        // it. It listens once it has read everything.
        let run = eventually("the agent to have read what it starts with", || {
            runs()
                .into_iter()
                .rev()
                .find(|run| run.listening && run.conversation == conversation && is_new(run))
        })
        .await;
        Session { record, run }
    }

    /// The run `session` was read from, read again.
    pub fn reread(&self, session: &Session) -> Run {
        Self::reread_in(&self.subject.runs(), session)
    }

    /// The run `session` was read from, read again from the runs `other`'s
    /// fake recorded: a session started with [`Self::start_on`].
    pub fn reread_on<P: Subject>(&self, other: &P, session: &Session) -> Run {
        Self::reread_in(&other.runs(), session)
    }

    fn reread_in(runs: &[Run], session: &Session) -> Run {
        runs.iter()
            .find(|run| run.pid == session.run.pid)
            .cloned()
            .expect("the run's log")
    }

    /// Polls `session`'s run until `check` finds something in it.
    pub async fn until<T>(
        &self,
        what: &str,
        session: &Session,
        check: impl Fn(&Run) -> Option<T>,
    ) -> T {
        eventually(what, || check(&self.reread(session))).await
    }

    /// Types `line` at `session`'s prompt and waits until it took it.
    pub async fn type_line(&self, session: &Session, line: &str) {
        let before = self.reread(session).received.len();
        self.press(session, &format!("{line}\r")).await;
        self.until(&format!("{} to take {line:?}", S::ID), session, |run| {
            (run.received.len() > before).then_some(())
        })
        .await;
    }

    /// Types `keys` into `session` as they are.
    pub async fn press(&self, session: &Session, keys: &str) {
        self.press_into(session.id(), keys).await;
    }

    /// Types `keys` into the session numbered `id` as they are.
    async fn press_into(&self, id: u64, keys: &str) {
        let mut client = self.client().await;
        client.attach(TYPING, id).await;
        client.type_into(TYPING, keys.as_bytes()).await;
        // Messages are handled in order: once this is answered, the keys
        // are in.
        client
            .request::<SessionList>(&())
            .await
            .expect("the sessions are listed");
    }

    /// Every session the host has a row for.
    pub async fn sessions(&self) -> Vec<SessionRecord> {
        self.client()
            .await
            .request::<SessionList>(&())
            .await
            .expect("the sessions are listed")
    }

    /// The newest child `parent` started under `name`, once its fake has
    /// recorded a run other than those in `seen`: a resume adds
    /// a row under the same name.
    pub async fn child_of(&self, parent: &Session, name: &str, seen: &[&Run]) -> Session {
        let id: i64 = self
            .db()
            .query_row(
                "SELECT id FROM sessions WHERE parent_session_id = ?1 AND child_name = ?2                  ORDER BY id DESC LIMIT 1",
                rusqlite::params![i64::try_from(parent.id()).unwrap(), name],
                |row| row.get(0),
            )
            .unwrap_or_else(|err| panic!("{name} is no child of {}: {err}", parent.record.name));
        let id = u64::try_from(id).unwrap();
        let record = self
            .sessions()
            .await
            .into_iter()
            .find(|row| row.id == id)
            .expect("the child's row");
        self.session_of(record, seen).await
    }

    /// What the row of session `id` holds in `column`, as text.
    pub fn row_text(&self, id: u64, column: &str) -> Option<String> {
        self.db()
            .query_row(
                &format!("SELECT CAST({column} AS TEXT) FROM sessions WHERE id = ?1"),
                [i64::try_from(id).unwrap()],
                |row| row.get(0),
            )
            .unwrap_or_else(|err| panic!("read {column} of session {id}: {err}"))
    }

    /// Waits until a fake has met the hold on its reading in `hold`.
    pub async fn held(&self, hold: &Path) {
        let mut met = hold.as_os_str().to_owned();
        met.push(".held");
        eventually(&format!("{} to hold its reading", S::ID), || {
            Path::new(&met).exists().then_some(())
        })
        .await;
    }

    /// Waits until the host has typed the message `text` into child
    /// `child`, paste and submit key both.
    pub async fn typed(&self, child: &Session, text: &str) {
        eventually(&format!("the host to type {text:?}"), || {
            self.db()
                .query_row(
                    "SELECT 1 FROM agent_messages WHERE child_session_id = ?1 AND text = ?2 \
                     AND delivered_at IS NOT NULL",
                    rusqlite::params![i64::try_from(child.id()).unwrap(), text],
                    |_| Ok(()),
                )
                .ok()
        })
        .await;
    }

    /// Ends `session` as Floti's End does, and waits until its process is
    /// gone.
    pub async fn close(&self, session: &Session) {
        self.client()
            .await
            .request::<SessionClose>(&CloseSessionRequest {
                id: session.id(),
                force: true,
            })
            .await
            .expect("the session closes");
        self.gone(session).await;
    }

    /// Waits until `session`'s process is gone.
    pub async fn gone(&self, session: &Session) {
        let pid = session.run.pid;
        eventually(&format!("{} run {pid} to end", S::ID), || {
            (NativeTree.is_alive(pid) == Knowable::Known(false)).then_some(())
        })
        .await;
    }
}

/// A session and the run its fake recorded.
#[derive(Debug, Clone)]
pub struct Session {
    pub record: SessionRecord,
    pub run: Run,
}

impl Session {
    pub fn id(&self) -> u64 {
        self.record.id
    }

    /// The URL and token of the tool family `family` it was given.
    pub fn route(&self, family: &str) -> (String, String) {
        self.run
            .servers
            .get(family)
            .cloned()
            .unwrap_or_else(|| panic!("no {family} among {:?}", self.run.servers.keys()))
    }

    /// One call of the agents family's `tool`, with this session's token.
    pub async fn agents(&self, tool: &str, arguments: Value) -> Called {
        let (url, token) = self.route("floti-agents");
        call(&url, &token, tool, arguments).await
    }

    /// One call of the artifacts family's `tool`, with this session's token:
    /// its text, or why it was refused.
    pub async fn artifacts(&self, tool: &str, arguments: Value) -> Result<String, String> {
        let (url, token) = self.route("floti-artifacts");
        let called = call(&url, &token, tool, arguments).await;
        let said = called.blocks.concat();
        if called.failed { Err(said) } else { Ok(said) }
    }

    /// One call of the sessions family's `tool`, with this session's token.
    pub async fn sessions(&self, tool: &str, arguments: Value) -> Called {
        let (url, token) = self.route("floti-sessions");
        call(&url, &token, tool, arguments).await
    }
}

pub fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
