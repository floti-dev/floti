//! A workspace's layers reaching every full backend through the host: the
//! portable layer (instructions and `.agents/skills`) the same way on each,
//! and each agent's own parts to that agent alone. Driven against the fake
//! `claude` (`test/fake-agents/claude-code.mjs`) and the other fake
//! (`test/fake-agents/other-agent.mjs`), never a real agent.
//!
//! Every scenario takes the backend as a parameter and runs once for each of
//! [`BACKENDS`]; what differs by backend is only how its fake shows what it
//! was given ([`Given`]) and the parts its adapter declares as its own.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use floti_host::agent::AgentBackend;
use floti_host::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
use floti_host::agent_definitions::{AgentDefinition, DefinitionSource, FixedDefinitions};
use floti_host::platform::links::is_link;
use floti_host::platform::process_tree::Native as NativeTree;
use floti_host::platform::socket::Endpoint;
use floti_host::server::HostConfig;
use floti_host::testkit::{OtherAgent, PATIENCE, RunningHost, TestClient, TestDirs};
use floti_protocol::channels::common::SessionStatus;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::{LaunchSessionRequest, LaunchedSession, SessionLaunch};
use floti_protocol::{BackendId, ProtocolVersion, WorkspacePart};
use serde_json::{Value, json};

const TERMINAL: &[&str] = &["terminal"];

const CLAUDE: &str = "claude-code";
const OTHER: &str = "other-agent";

/// Every full backend the scenarios run on.
const BACKENDS: [&str; 2] = [CLAUDE, OTHER];

/// The Floti agent every scenario runs as, with a body on both backends.
const AGENT: &str = "briefed";
const BODY: &str = "Answer in one line.";

/// The heading of the section Floti adds for a session given floti-sessions:
/// the last part of what every launch is given.
const FLOTI_GUIDE: &str = "# This session's title";

/// The parts a workspace can hold that are some agent's own, which `backend`
/// does not take: every other agent's.
fn not_taken_by(backend: &str) -> Vec<WorkspacePart> {
    let own: &[WorkspacePart] = match backend {
        CLAUDE => &[
            WorkspacePart::ClaudeSkills,
            WorkspacePart::Commands,
            WorkspacePart::Subagents,
            WorkspacePart::Workflows,
        ],
        _ => &[],
    };
    WorkspacePart::ALL
        .into_iter()
        .filter(|part| !part.is_portable() && !own.contains(part))
        .collect()
}

// ---------------------------------------------------------------------------
// A host on both fakes
// ---------------------------------------------------------------------------

struct World {
    endpoint: Endpoint,
    /// The fake `claude`'s config folder: `CLAUDE_CONFIG_DIR` for its runs.
    claude: PathBuf,
    other: OtherAgent,
    /// Last: fields drop in order.
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        Self {
            endpoint: dirs.endpoint(),
            claude: resolved(&dirs.folder("claude config")),
            other: OtherAgent::new(&dirs),
            dirs,
        }
    }

    fn host(&self) -> RunningHost {
        let claude = ClaudeCodeSettings {
            search_first: Vec::new(),
            program: floti_host::testkit::node().into(),
            leading_args: vec![fake_claude().into_os_string()],
            config_dir: self.claude.clone(),
            pass_config_dir: true,
            api_key_set: false,
        };
        let backends: Vec<Arc<dyn AgentBackend>> = vec![
            Arc::new(ClaudeCodeBackend::new(claude, Arc::new(NativeTree))),
            Arc::new(self.other.backend()),
        ];
        let config = HostConfig {
            run: Default::default(),
            folders: self.dirs.folders(),
            endpoint: self.endpoint.clone(),
            backends,
            inherited_env: std::env::vars_os()
                .filter(|(key, _)| key != "SHELL")
                .chain([(OsString::from("SHELL"), OsString::from("/bin/sh"))])
                .collect(),
        };
        let mut briefed =
            AgentDefinition::new(AGENT, [BackendId::new(CLAUDE), BackendId::new(OTHER)]);
        briefed.instructions = BODY.to_owned();
        let source: Arc<dyn DefinitionSource> = Arc::new(FixedDefinitions(vec![briefed]));
        RunningHost::start_with(config, move |host| host.use_agents(source)).0
    }

    async fn client(&self) -> TestClient {
        TestClient::connect(&self.endpoint, TERMINAL).await
    }

    /// A folder of the test's tree, with a space in its path.
    fn folder(&self, name: &str) -> PathBuf {
        resolved(&self.dirs.folder(name))
    }

    /// A saved profile at `root` that composes `overlays` in.
    fn profile(&self, name: &str, root: &Path, overlays: &[PathBuf]) -> u64 {
        let db =
            rusqlite::Connection::open(self.dirs.data.join("floti.db")).expect("open floti.db");
        db.busy_timeout(PATIENCE)
            .expect("wait for the host's writes");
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

    /// A session as `AGENT` on `backend` in `project`, from a profile that
    /// composes `overlays` in, and what its fake was given.
    async fn launch(
        &self,
        backend: &str,
        project: &Path,
        overlays: &[PathBuf],
    ) -> (LaunchedSession, Given) {
        let mut client = self.client().await;
        self.launch_by(&mut client, backend, project, overlays)
            .await
    }

    /// [`Self::launch`], asked by `client`.
    async fn launch_by(
        &self,
        client: &mut TestClient,
        backend: &str,
        project: &Path,
        overlays: &[PathBuf],
    ) -> (LaunchedSession, Given) {
        let profile = self.profile(&format!("{backend} layers"), project, overlays);
        let launched = client
            .request::<SessionLaunch>(&LaunchSessionRequest {
                cwd: text(project),
                project_path: None,
                name: Some(format!("{backend} layers")),
                profile_id: Some(profile),
                permission_mode: None,
                resume: None,
                backend: Some(BackendId::new(backend)),
                agent: Some(AGENT.to_owned()),
                chosen: None,
                cols: 80,
                rows: 24,
            })
            .await
            .unwrap_or_else(|err| panic!("{backend} launches: {err:?}"));
        assert_eq!(launched.session.backend.as_str(), backend);
        let conversation = launched
            .session
            .conversation_id
            .clone()
            .expect("a conversation id");
        let given = self.given(backend, &conversation);
        (launched, given)
    }

    /// What `backend`'s fake was given for `conversation`, once it has
    /// recorded its run.
    fn given(&self, backend: &str, conversation: &str) -> Given {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let found = match backend {
                CLAUDE => self
                    .claude_run(conversation)
                    .map(|log| Given::of_claude(&log)),
                _ => self
                    .other
                    .records()
                    .into_iter()
                    .find(|record| record.conversation == conversation)
                    .map(|record| Given::of_other(record.instructions.as_deref())),
            };
            if let Some(given) = found {
                return given;
            }
            assert!(
                Instant::now() < deadline,
                "{backend} recorded no run of {conversation}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn claude_run(&self, conversation: &str) -> Option<Value> {
        std::fs::read_dir(self.claude.join("fake-agent"))
            .ok()?
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .filter_map(|entry| {
                serde_json::from_slice::<Value>(&std::fs::read(entry.path()).ok()?).ok()
            })
            .find(|log| log["sessionId"].as_str() == Some(conversation))
    }
}

// ---------------------------------------------------------------------------
// What a fake was given
// ---------------------------------------------------------------------------

/// What one run was given from the workspace, in Floti's terms, whichever
/// fake it was.
#[derive(Debug)]
struct Given {
    /// Every instruction the agent ends up with, in the order it gets them:
    /// for Claude Code the files its own walk loads, then the composed
    /// instructions it appends; for the other fake its instructions file.
    instructions: String,
    /// Each skill it can use by name, and the `SKILL.md` that name reaches.
    skills: BTreeMap<String, PathBuf>,
    /// Every folder it was pointed at for the launch.
    folders: Vec<PathBuf>,
}

impl Given {
    /// Claude Code takes skills as plugin folders, each `skills/<name>` a
    /// link to the real skill folder.
    fn of_claude(log: &Value) -> Self {
        let mut instructions = String::new();
        for file in strings(&log["instructionFiles"]) {
            instructions.push_str(&std::fs::read_to_string(&file).unwrap_or_default());
            instructions.push('\n');
        }
        instructions.push_str(log["composedInstructions"].as_str().unwrap_or_default());
        let folders: Vec<PathBuf> = strings(&log["argv"])
            .windows(2)
            .filter(|pair| pair[0] == "--plugin-dir")
            .map(|pair| PathBuf::from(&pair[1]))
            .collect();
        let mut skills = BTreeMap::new();
        for plugin in &folders {
            let Ok(entries) = std::fs::read_dir(plugin.join("skills")) else {
                continue;
            };
            for entry in entries.flatten() {
                let file = entry.path().join("SKILL.md");
                if file.is_file() {
                    skills.insert(
                        entry.file_name().to_string_lossy().into_owned(),
                        resolved(&file),
                    );
                }
            }
        }
        Self {
            instructions,
            skills,
            folders,
        }
    }

    /// The other fake takes skills as the skill index in its instructions:
    /// "- `<name>`: <description> (<path of its SKILL.md>)".
    fn of_other(instructions: Option<&str>) -> Self {
        let instructions = instructions.unwrap_or_default().to_owned();
        let skills = instructions
            .lines()
            .filter_map(|line| {
                let rest = line.strip_prefix("- `")?;
                let (name, rest) = rest.split_once('`')?;
                let path = rest.rsplit_once(" (")?.1.strip_suffix(')')?;
                Some((name.to_owned(), resolved(Path::new(path))))
            })
            .collect();
        Self {
            instructions,
            skills,
            folders: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Scenarios
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn every_backend_is_given_each_instruction_file_once_then_the_agents_body_then_flotis_guide()
{
    for backend in BACKENDS {
        let world = World::new();
        let host = world.host();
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

        let (_launched, given) = world
            .launch(backend, &repo, &[workspace.clone(), elsewhere.clone()])
            .await;
        let text = &given.instructions;
        let at = |part: &str| {
            assert_eq!(
                text.matches(part).count(),
                1,
                "{backend} is given {part} once: {text}"
            );
            text.find(part).unwrap()
        };
        let workspace_rules = at("# workspace claude rules").max(at("# workspace agents rules"));
        let tools = at("# tools agents rules");
        let repo_rules = at("# repo claude rules").min(at("# repo agents rules"));
        let body = at(BODY);
        let guide = at(FLOTI_GUIDE);
        assert!(
            workspace_rules < repo_rules && tools < body && repo_rules < body && body < guide,
            "{backend}'s instructions out of order: {text}"
        );
        assert_eq!(
            before,
            [&workspace, &elsewhere].map(|folder| tree_state(folder))
        );
        host.stop(HostStopReason::Stop).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_backend_can_use_the_workspaces_and_the_projects_shared_skills_by_name() {
    for backend in BACKENDS {
        let world = World::new();
        let host = world.host();
        let workspace = world.folder("my workspace");
        let plan = skill(&workspace, ".agents", "plan", "Plan a change first.");
        let repo = world.folder("my workspace/repos/acme app");
        let ship = skill(&repo, ".agents", "ship", "Ship what is done.");
        let before = tree_state(&workspace);

        let (launched, given) = world
            .launch(backend, &repo, std::slice::from_ref(&workspace))
            .await;
        let expected = BTreeMap::from([
            ("plan".to_owned(), resolved(&plan)),
            ("ship".to_owned(), resolved(&ship)),
        ]);
        assert_eq!(given.skills, expected, "{backend}: {given:?}");
        match backend {
            // As folders: each skill a link to the real one, in a folder of
            // the launch's own.
            CLAUDE => {
                assert_eq!(given.folders.len(), 2, "{given:?}");
                for folder in &given.folders {
                    assert!(folder.starts_with(resolved(&world.dirs.data)), "{folder:?}");
                    let skills = folder.join("skills");
                    assert!(is_link(&skills), "{} is a link", skills.display());
                }
            }
            // As the index, with what each skill is for.
            _ => {
                assert!(
                    given.instructions.contains("Plan a change first."),
                    "{given:?}"
                );
                assert!(given.folders.is_empty());
            }
        }
        assert!(launched.not_taken.is_empty(), "{launched:?}");
        assert_eq!(tree_state(&workspace), before);
        host.stop(HostStopReason::Stop).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_agents_own_parts_reach_that_agent_alone_and_every_other_launch_names_them_and_starts()
{
    for backend in BACKENDS {
        let world = World::new();
        let host = world.host();
        let workspace = world.folder("every agent's workspace");
        let think = skill(&workspace, ".claude", "think", "Claude Code's own.");
        for folder in [
            ".claude/commands",
            ".claude/agents",
            ".claude/workflows",
            ".codex/prompts",
            ".pi/extensions",
            ".agents/plugins/tool",
        ] {
            std::fs::create_dir_all(workspace.join(folder)).unwrap();
        }
        let repo = world.folder("work/acme app");
        let before = tree_state(&workspace);

        let (launched, given) = world
            .launch(backend, &repo, std::slice::from_ref(&workspace))
            .await;
        assert_eq!(launched.session.status, SessionStatus::Running);
        assert_eq!(launched.not_taken, not_taken_by(backend), "{backend}");

        // Nothing of another agent's own reaches it, by folder or by name.
        let own_of = |part: &str| workspace.join(part);
        let theirs: Vec<PathBuf> = match backend {
            CLAUDE => vec![own_of(".codex"), own_of(".pi"), own_of(".agents/plugins")],
            _ => vec![
                own_of(".claude"),
                own_of(".codex"),
                own_of(".pi"),
                own_of(".agents/plugins"),
            ],
        };
        for folder in &given.folders {
            let linked: Vec<PathBuf> = std::fs::read_dir(folder)
                .unwrap()
                .flatten()
                .map(|entry| resolved(&entry.path()))
                .collect();
            for path in linked {
                assert!(
                    theirs
                        .iter()
                        .all(|other| !path.starts_with(resolved(other))),
                    "{backend} was given {}",
                    path.display()
                );
            }
        }
        for other in &theirs {
            assert!(
                !given.instructions.contains(&text(other)),
                "{backend} was told of {}: {}",
                other.display(),
                given.instructions
            );
        }
        // Claude Code's own come to Claude Code, untouched.
        if backend == CLAUDE {
            assert_eq!(given.skills.get("think"), Some(&resolved(&think)));
            let overlay = &given.folders[0];
            for (part, target) in [
                ("commands", ".claude/commands"),
                ("agents", ".claude/agents"),
                ("workflows", ".claude/workflows"),
            ] {
                assert_eq!(resolved(&overlay.join(part)), resolved(&own_of(target)));
            }
        } else {
            assert!(given.skills.is_empty(), "{given:?}");
        }
        // Nothing was written into the workspace.
        assert_eq!(tree_state(&workspace), before, "{backend}");
        host.stop(HostStopReason::Stop).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_on_protocol_4_3_is_told_only_the_workspace_parts_4_3_has() {
    const V4_3: ProtocolVersion = ProtocolVersion::new(4, 3);
    let world = World::new();
    let host = world.host();
    let workspace = world.folder("every agent's workspace");
    for folder in [".claude/commands", ".codex/prompts", ".pi/extensions"] {
        std::fs::create_dir_all(workspace.join(folder)).unwrap();
    }
    let repo = world.folder("work/acme app");

    let mut older = TestClient::connect_at(&world.endpoint, V4_3, TERMINAL).await;
    assert_eq!(older.welcome.protocol, V4_3);
    for backend in &older.welcome.backends {
        let support = &backend.workspace;
        assert!(
            support
                .takes
                .iter()
                .chain(&support.cannot_take)
                .all(|part| part.known_at(V4_3)),
            "{} names a part 4.3 cannot read: {support:?}",
            backend.id
        );
    }
    let claude = older
        .welcome
        .backend(&BackendId::new(CLAUDE))
        .expect("Claude Code is in the welcome");
    assert!(claude.workspace.takes(WorkspacePart::Commands));

    let (launched, _) = world
        .launch_by(&mut older, OTHER, &repo, std::slice::from_ref(&workspace))
        .await;
    assert_eq!(launched.session.status, SessionStatus::Running);
    assert_eq!(launched.not_taken, [WorkspacePart::Commands]);

    // A client on this build's version is told every part.
    let (launched, _) = world
        .launch(CLAUDE, &repo, std::slice::from_ref(&workspace))
        .await;
    assert_eq!(
        launched.not_taken,
        [WorkspacePart::Codex, WorkspacePart::Pi]
    );
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn fake_claude() -> PathBuf {
    resolved(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("test")
            .join("fake-agents")
            .join("claude-code.mjs"),
    )
}

/// `path` with links resolved, in the form a process reports its own folder
/// in (no `\\?\` on Windows).
fn resolved(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(plain) => PathBuf::from(plain),
        None => canonical,
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// A skill `name` in `root`'s `shape` folder, and its `SKILL.md`.
fn skill(root: &Path, shape: &str, name: &str, description: &str) -> PathBuf {
    let file = root.join(shape).join("skills").join(name).join("SKILL.md");
    write(
        &file,
        &format!("---\nname: {name}\ndescription: {description}\n---\nSteps.\n"),
    );
    file
}

/// Every file and folder under `root` with its contents, never following a
/// link, so a test can show nothing was written there.
fn tree_state(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut state = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if is_link(&path) {
                state.push((path, None));
            } else if path.is_dir() {
                state.push((path.clone(), None));
                stack.push(path);
            } else {
                state.push((path.clone(), std::fs::read(&path).ok()));
            }
        }
    }
    state.sort();
    state
}
