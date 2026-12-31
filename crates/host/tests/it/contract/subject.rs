//! What the suite asks of a backend under test: the backend itself, and its
//! fake's run logs read into one shape.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::testkit::{HookRun, TestDirs};
use floti_protocol::channels::common::SessionRecord;

/// A backend under test and the fake CLI it runs.
pub trait Subject: Send + Sync + Sized + 'static {
    /// The backend's id, as a launch names it.
    const ID: &'static str;

    /// Whether its agent starts its session at the first prompt rather than
    /// at launch: its start hook runs, and names the conversation, only once
    /// it is given a turn.
    const STARTS_AT_FIRST_PROMPT: bool = false;

    /// The key that allows what it asks, once.
    const ALLOWS: &'static str = "y";

    /// The key that declines what it asks.
    const DECLINES: &'static str = "n";

    /// Whether its agent puts what its own walk finds and what the launch
    /// folder gives it in an order of its own, which Floti does not set:
    /// only the order within Floti's composed text is then Floti's.
    const ORDERS_ITS_OWN_INSTRUCTIONS: bool = false;

    /// The line that has its agent begin another conversation under the same
    /// process, where its fake has one.
    const BEGINS_ANOTHER: Option<&'static str> = None;

    /// What its fake's `/task` can start in the background, for an agent
    /// whose records say what runs there and what has ended.
    const RECORDS_TASKS: &'static [&'static str] = &[];

    /// Whether they name the file a command there writes to.
    const RECORDS_OUTPUT: bool = false;

    /// Whether its agent has a to-do list, which its records then hold.
    const RECORDS_TODOS: bool = true;

    /// The prompt to give the session `record` is, as a person would, so its
    /// agent starts: `None` for an agent that starts at launch, or one given
    /// its first prompt already.
    fn first_prompt(_record: &SessionRecord) -> Option<&'static str> {
        None
    }

    /// The backend and its fake, keeping the fake's state in `dirs`.
    fn new(dirs: &TestDirs) -> Self;

    /// The backend, as the host is given it.
    fn backend(&self) -> Arc<dyn AgentBackend>;

    /// Every run its fake has recorded, oldest first.
    fn runs(&self) -> Vec<Run>;

    /// Whether `conversation` is kept where a resume reopens it from, holding
    /// the turn `line`: an agent that writes its conversation only as turns
    /// are taken has to have written it before it is ended.
    fn kept(&self, conversation: &str, line: &str) -> bool;

    /// The file that, while it exists, keeps the fake from reading its
    /// terminal from the moment it is next idle at its prompt, as a loaded
    /// machine does: what is typed meanwhile arrives in one read.
    fn reading_hold(&self) -> PathBuf;

    /// The file that, while it exists, keeps the fake inside a turn-end hook
    /// that has already told its status, or `None` for a backend whose
    /// status does not come from its hook.
    fn turn_end_hook_hold(&self) -> Option<PathBuf>;

    /// The file that, while it exists, keeps the fake in a tool call it has
    /// reported it is working on, before any hook of that call, or `None` for
    /// a backend that does not both report its status and have its prompts
    /// shown.
    fn tool_hold(&self) -> Option<PathBuf>;

    /// The file that, holding a number of milliseconds, keeps the fake that
    /// much longer in each hook run after the hook has told the host what it
    /// had to, or `None` for a fake that cannot be slowed so.
    fn hook_delay(&self) -> Option<PathBuf>;

    /// Makes the fake report `version` when it is asked its own, from its
    /// next start. Only a backend with a tested range is asked.
    fn report_version(&self, version: &str);
}

/// One run of a fake, in Floti's terms, whichever fake it was.
#[derive(Debug, Clone, Default)]
pub struct Run {
    /// This run's alone, where a later run can have its pid.
    pub id: String,
    pub pid: u32,
    /// The agent's own id for its conversation.
    pub conversation: String,
    /// The folder it ran in.
    pub cwd: PathBuf,
    /// Whether it reopened a conversation.
    pub resumed: bool,
    pub opening_prompt: Option<String>,
    /// Every line typed at its prompt.
    pub received: Vec<String>,
    /// Each line it took as a turn, in the order the turns ran.
    pub prompts: Vec<String>,
    /// Each line submitted while a turn of its own was running, which it
    /// took as a turn only once that turn was over.
    pub queued: Vec<String>,
    /// Each of those it read during that turn instead.
    pub joined: Vec<String>,
    /// Each bracketed paste it took: the text, and whether the submit key
    /// arrived in the same read.
    pub pastes: Vec<(String, bool)>,
    /// The key that submitted each of `received`.
    pub submit_keys: Vec<String>,
    /// How many times its stop key ended a turn.
    pub interrupts: u64,
    /// Whether it reads its terminal yet.
    pub listening: bool,
    /// The model it was started on, as its own option names it.
    pub model: Option<String>,
    /// The effort it was started with, as its own option spells it.
    pub effort: Option<String>,
    /// Every instruction it ends up with, in the order it gets them.
    pub instructions: String,
    /// Each skill it can use by name, and the `SKILL.md` that name reaches.
    pub skills: BTreeMap<String, PathBuf>,
    /// Every folder it was pointed at for the launch to read skills from.
    pub skill_folders: Vec<PathBuf>,
    /// The tool servers it loaded, by name: URL and bearer token.
    pub servers: BTreeMap<String, (String, String)>,
    /// Each agent tool it called, in order.
    pub tool_calls: Vec<ToolCalled>,
    /// Each of its own tools it was asked to use, in order.
    pub actions: Vec<Acted>,
    /// The launch folder it was told of, where the launch gives it one.
    pub launch_dir: Option<PathBuf>,
    /// Each hook event it ran, in order.
    pub hook_events: Vec<String>,
    /// Every run of its hook, by the agent's own names of its events.
    pub hooks: Vec<HookRun>,
}

/// One agent tool a run called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCalled {
    pub server: String,
    pub tool: String,
    /// `None` until it is answered.
    pub is_error: Option<bool>,
    pub text: Option<String>,
}

/// One of a run's own tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acted {
    pub kind: String,
    pub target: String,
    /// What its hook answered: `allow`, `ask`, `deny`, or `none`.
    pub answer: Option<String>,
    /// `ran`, `refused`, `allowed` (by a person) or `declined`.
    pub outcome: Option<String>,
    /// Whether the agent asked a person, at its hook's ask or on its own.
    pub asked: bool,
}

pub use crate::common::paths::resolved;

/// The fake CLI `script` in `test/fake-agents`, with links resolved.
pub fn fake_script(script: &str) -> PathBuf {
    resolved(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("test")
            .join("fake-agents")
            .join(script),
    )
}
