//! Claude Code behind the trait, against today's app: the cases core's tests
//! check for launch, resume, overlays, agent tool registration, session
//! records, history, config files and sign-in, with the same inputs and
//! expectations. A launch is run through the fake `claude`
//! (`test/fake-agents/claude-code.mjs`, under Node), which reads its argv as
//! the real parser does and logs what it loaded. Every folder is temporary:
//! the home, the config folder and Floti's data folder.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::{BackgroundSession, EffortLevel, SessionActivity};
use floti_protocol::channels::workspace::ConfigFileKind;
use floti_protocol::{BackendFeature, Knowable, WorkspacePart};
use serde_json::{Value, json};

use super::*;
use crate::agent::rules::{Action, Decision, Effect, LaunchRules, Shell};
use crate::agent::{
    AgentInstructions, BackendAnswers, Composition, ToolRules, ToolSupport, first_message,
    sweep_launch_folders,
};
use crate::platform::links::is_link;
use crate::platform::process_table::FixedStart;
use crate::platform::process_tree::{self, Ending, ProcessTree};
use crate::testkit::{PATIENCE, TestDirs};

// ---------------------------------------------------------------------------
// The world a test runs in
// ---------------------------------------------------------------------------

/// A machine whose processes answer as the test says; any other is gone.
#[derive(Default)]
struct Machine {
    alive: Mutex<BTreeMap<u32, Knowable<bool>>>,
    started: Mutex<BTreeMap<u32, FixedStart>>,
}

impl Machine {
    fn set(&self, pid: u32, alive: Knowable<bool>) {
        self.alive.lock().unwrap().insert(pid, alive);
    }

    /// `pid` runs, and started at `at_ms`: `exact` in the OS's own count.
    fn started(&self, pid: u32, at_ms: u64, exact: Option<u64>) {
        self.set(pid, Knowable::Known(true));
        let start = FixedStart { at_ms, exact };
        self.started.lock().unwrap().insert(pid, start);
    }
}

impl ProcessTree for Machine {
    fn end_tree(&self, _: u32, _: Ending) -> crate::Result<()> {
        Ok(())
    }

    fn is_alive(&self, pid: u32) -> Knowable<bool> {
        self.alive
            .lock()
            .unwrap()
            .get(&pid)
            .cloned()
            .unwrap_or(Knowable::Known(false))
    }

    fn fixed_start(&self, pid: u32) -> Option<FixedStart> {
        self.started.lock().unwrap().get(&pid).cloned()
    }

    fn end_tree_with_this_process(&self) -> Knowable<bool> {
        Knowable::Unknown
    }

    fn tie_tree(&self, _: u32) {}

    fn untie_tree(&self, _: u32) {}
}

/// The fake `claude`.
fn fake_claude() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("test")
        .join("fake-agents")
        .join("claude-code.mjs");
    real(&path)
}

/// `path` with links resolved, in the form a process reports its own folder
/// in (no `\\?\` on Windows), so a test compares what the fake logs.
fn real(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(plain) => PathBuf::from(plain),
        None => canonical,
    }
}

fn text(path: impl AsRef<Path>) -> String {
    path.as_ref().display().to_string()
}

fn write(path: &Path, contents: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

struct World {
    /// Claude Code's config folder, `CLAUDE_CONFIG_DIR` for every run.
    config: PathBuf,
    machine: Arc<Machine>,
    backend: ClaudeCodeBackend,
    /// Last: fields drop in order, and the folder goes only once nothing in it is open.
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        Self::with(|_| {})
    }

    /// A world whose backend settings `adjust` changes.
    fn with(adjust: impl FnOnce(&mut ClaudeCodeSettings)) -> Self {
        let machine = Arc::new(Machine::default());
        Self::build(
            adjust,
            Arc::clone(&machine) as Arc<dyn ProcessTree + Send + Sync>,
            machine,
        )
    }

    /// A world whose backend asks the OS whether a process is running.
    fn native() -> Self {
        Self::build(
            |_| {},
            Arc::new(process_tree::Native),
            Arc::new(Machine::default()),
        )
    }

    fn build(
        adjust: impl FnOnce(&mut ClaudeCodeSettings),
        tree: Arc<dyn ProcessTree + Send + Sync>,
        machine: Arc<Machine>,
    ) -> Self {
        let dirs = TestDirs::new();
        let config = real(&dirs.folder("claude config"));
        let mut settings = ClaudeCodeSettings {
            search_first: Vec::new(),
            program: crate::testkit::node().into(),
            leading_args: vec![fake_claude().into_os_string()],
            config_dir: config.clone(),
            pass_config_dir: true,
            sign_in_var: None,
        };
        adjust(&mut settings);
        Self {
            backend: ClaudeCodeBackend::new(settings, tree),
            dirs,
            config,
            machine,
        }
    }

    /// A new folder in the test tree, as a process started there reports it.
    fn folder(&self, name: &str) -> PathBuf {
        real(&self.dirs.folder(name))
    }

    fn launch_folder(&self) -> LaunchFolder {
        LaunchFolder::create(&self.dirs.data).unwrap()
    }

    fn launch(&self, request: &LaunchRequest) -> (Launch, LaunchFolder) {
        let folder = self.launch_folder();
        let launch = self.backend.launch(request, &folder).unwrap();
        (launch, folder)
    }

    fn resume(&self, request: &ResumeRequest) -> (Launch, LaunchFolder) {
        let folder = self.launch_folder();
        let launch = self
            .backend
            .resumer()
            .expect("Claude Code resumes")
            .resume(request, &folder)
            .unwrap();
        (launch, folder)
    }

    /// `claude`'s own arguments in a launch, after the fake's script.
    fn args(&self, launch: &Launch) -> Vec<String> {
        let leading = self.backend.settings().leading_args.len();
        launch.spec.args[leading..]
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    /// The launch as the session module would start it, with the test's
    /// home and nothing of this machine's Claude Code.
    fn command(&self, spec: &LaunchSpec) -> Command {
        let mut command = Command::new(&spec.program);
        command.args(&spec.args).current_dir(&spec.cwd);
        for leaky in [
            "CLAUDE_CONFIG_DIR",
            "ANTHROPIC_API_KEY",
            "FAKE_AGENT_VERSION",
            "CLAUDECODE",
        ] {
            command.env_remove(leaky);
        }
        command
            .env("HOME", &self.dirs.home)
            .env("USERPROFILE", &self.dirs.home)
            .envs(spec.env.iter().map(|(name, value)| (name, value)));
        command
    }

    /// Runs `launch` to its end with `input` typed, and answers its output and
    /// the fake's run log.
    fn run(&self, launch: &Launch, input: &str) -> (Output, Value) {
        self.run_spec(&launch.spec, input)
    }

    fn run_spec(&self, spec: &LaunchSpec, input: &str) -> (Output, Value) {
        let (output, pid) = self.run_spec_with_pid(spec, input);
        (output, self.run_log(pid))
    }

    /// Runs `spec` to its end with `input` typed, for a command that may
    /// leave no run log of its own.
    fn run_spec_output(&self, spec: &LaunchSpec, input: &str) -> Output {
        self.run_spec_with_pid(spec, input).0
    }

    /// Every run the fake logged.
    fn runs(&self) -> Vec<Value> {
        let Ok(entries) = std::fs::read_dir(self.config.join("fake-agent")) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                if path.extension()? != "json" {
                    return None;
                }
                serde_json::from_slice(&std::fs::read(path).ok()?).ok()
            })
            .collect()
    }

    fn run_spec_with_pid(&self, spec: &LaunchSpec, input: &str) -> (Output, u32) {
        let mut child = self
            .command(spec)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run node");
        let pid = child.id();
        // A run that fails at once has closed its input already.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        let output = child.wait_with_output().unwrap();
        (output, pid)
    }

    fn run_log(&self, pid: u32) -> Value {
        let file = self.config.join("fake-agent").join(format!("{pid}.json"));
        let bytes = std::fs::read(&file)
            .unwrap_or_else(|err| panic!("the fake left no run log at {}: {err}", file.display()));
        serde_json::from_slice(&bytes).unwrap()
    }
}

fn strings(log: &Value, key: &str) -> Vec<String> {
    log[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} is a list in {log}"))
        .iter()
        .map(|item| item.as_str().unwrap().to_owned())
        .collect()
}

/// The instruction files a run loaded, resolved, so they compare with
/// folders a test made.
fn loaded_instructions(log: &Value) -> Vec<PathBuf> {
    strings(log, "instructionFiles")
        .iter()
        .map(|file| real(Path::new(file)))
        .collect()
}

fn succeeded(output: &Output) {
    assert!(
        output.status.success(),
        "the fake claude failed: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn server(name: &str, token: &str) -> AgentToolServer {
    AgentToolServer {
        name: name.to_owned(),
        description: String::new(),
        url: format!("http://127.0.0.1:41000/mcp/{name}"),
        token: token.to_owned(),
        allowed_tools: Vec::new(),
        allowed_commands: Vec::new(),
    }
}

/// Every file under `root` with its size and modified time, links not
/// followed: what "nothing was written there" is checked against.
fn tree_state(root: &Path) -> BTreeMap<PathBuf, (u64, Option<SystemTime>)> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, (u64, Option<SystemTime>)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                walk(&path, out);
            }
            out.insert(path, (meta.len(), meta.modified().ok()));
        }
    }
    let mut out = BTreeMap::new();
    walk(root, &mut out);
    out
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// `ms` as the ISO timestamp the CLI writes.
fn iso(ms: u64) -> String {
    let (secs, millis) = (ms / 1000, ms % 1000);
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// A transcript row as the CLI writes one.
fn transcript_row(kind: &str, uuid: &str, cwd: &Path, at_ms: u64, content: Value) -> String {
    let mut row = json!({
        "type": kind,
        "uuid": uuid,
        "cwd": text(cwd),
        "timestamp": iso(at_ms),
        "message": { "role": kind, "content": content },
    });
    if kind == "assistant" {
        row["message"]["model"] = json!("claude-opus-5");
        row["message"]["usage"] = json!({
            "input_tokens": 1000,
            "output_tokens": 100,
            "cache_creation_input_tokens": 0,
            "cache_read_input_tokens": 0,
        });
    }
    format!("{row}\n")
}

/// A workspace in Claude's shape: a `CLAUDE.md` and `.claude` with a skill,
/// a command, a subagent and a workflow.
fn claude_shaped_workspace(world: &World, name: &str, rules: &str) -> PathBuf {
    let root = world.folder(name);
    write(&root.join("CLAUDE.md"), rules);
    write(
        &root
            .join(".claude")
            .join("skills")
            .join("think")
            .join("SKILL.md"),
        "---\ndescription: think it through\n---\nthink",
    );
    write(
        &root.join(".claude").join("commands").join("recap.md"),
        "recap",
    );
    write(
        &root.join(".claude").join("agents").join("reviewer.md"),
        "review",
    );
    write(
        &root.join(".claude").join("workflows").join("ship.js"),
        "export const meta = { name: 'ship' }",
    );
    root
}

// ---------------------------------------------------------------------------
// Launch (plan.ts, session.ts)
// ---------------------------------------------------------------------------

/// Claude Code takes its five levels for every model; a word of another
/// backend's is refused before anything starts, naming what it takes.
#[test]
fn claude_code_offers_its_five_levels_and_refuses_another_backends_word() {
    let world = World::new();
    assert_eq!(
        world.backend.efforts(),
        EffortLevel::ladder(),
        "low, medium, high, xhigh and max"
    );
    assert_eq!(world.backend.efforts_of("opus"), EffortLevel::ladder());
    let request = LaunchRequest {
        folder: world.folder("work"),
        name: "ultra".into(),
        prompt: None,
        composition: Composition {
            effort: Some(EffortLevel::new("ultra")),
            ..Composition::default()
        },
    };
    let refused = world
        .backend
        .launch(&request, &world.launch_folder())
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("ultra") && refused.contains("low, medium, high, xhigh, max"),
        "{refused}"
    );
}

#[test]
fn a_launch_runs_in_its_folder_with_the_flags_today_passes_and_the_prompt_last() {
    let world = World::new();
    let project = world.folder("work/cloud sync");
    let a = world.folder("repos/a");
    let b = world.folder("repos/b");
    let request = LaunchRequest {
        folder: project.clone(),
        name: "cloud\tsync ".into(),
        prompt: Some("review this".into()),
        composition: Composition {
            // Each access folder is passed once, however often it is listed.
            extra_folders: vec![a.clone(), b.clone(), a.clone()],
            model: Some("opus".into()),
            effort: Some(EffortLevel::new("high")),
            agent: Some("reviewer".into()),
            ..Composition::default()
        },
    };
    let (launch, folder) = world.launch(&request);
    let id = launch.spec.conversation_id.clone().expect("a fresh id");
    assert_eq!(id.len(), 36);

    assert_eq!(
        world.args(&launch),
        vec![
            "--add-dir".to_owned(),
            text(&a),
            text(&b),
            "-n".into(),
            "cloud sync".into(),
            "--settings".into(),
            text(folder.path().join("settings.json")),
            "--session-id".into(),
            id.clone(),
            "--disallowedTools".into(),
        ]
        .into_iter()
        .chain([own_folder_deny(&folder)])
        .chain([
            "--model".into(),
            "opus".into(),
            "--effort".into(),
            "high".into(),
            "--agent".into(),
            "reviewer".into(),
            "--".into(),
            "review this".into(),
        ])
        .collect::<Vec<String>>()
    );
    assert_eq!(launch.spec.cwd, project);

    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    assert_eq!(real(Path::new(log["cwd"].as_str().unwrap())), project);
    assert_eq!(log["openingPrompt"], "review this");
    assert_eq!(log["sessionId"], id.as_str());
    assert_eq!(log["resumed"], false);
}

#[test]
fn a_choice_left_empty_passes_no_flag() {
    let world = World::new();
    let project = world.folder("plain");
    let (launch, folder) = world.launch(&LaunchRequest {
        folder: project,
        name: "plain".into(),
        prompt: Some("   ".into()),
        composition: Composition {
            model: Some("  ".into()),
            agent: Some(String::new()),
            ..Composition::default()
        },
    });
    let id = launch.spec.conversation_id.clone().unwrap();
    assert_eq!(
        world.args(&launch),
        vec![
            "-n".to_owned(),
            "plain".into(),
            "--settings".into(),
            text(folder.path().join("settings.json")),
            "--session-id".into(),
            id,
            // The launch folder's own deny, which every launch has.
            "--disallowedTools".into(),
        ]
        .into_iter()
        .chain([own_folder_deny(&folder)])
        .collect::<Vec<String>>()
    );
}

/// `--add-dir` and `--mcp-config` are variadic, and a launch with nothing
/// single-valued after them once handed the prompt to the last one. Behind
/// `--`, the CLI's parser reads it as the prompt, whatever comes before it.
#[test]
fn the_prompt_arrives_as_the_prompt_after_every_variadic_list() {
    let world = World::new();
    let project = world.folder("work");
    let access = world.folder("repos/access");
    let overlay = world.folder("workspace only skills");
    write(
        &overlay
            .join(".claude")
            .join("skills")
            .join("plan")
            .join("SKILL.md"),
        "plan",
    );
    let (launch, folder) = world.launch(&LaunchRequest {
        folder: project,
        name: "variadic".into(),
        prompt: Some("/recap".into()),
        composition: Composition {
            extra_folders: vec![access.clone()],
            overlays: vec![overlay],
            agent_tools: vec![server("floti-browser", "token-1")],
            ..Composition::default()
        },
    });
    let args = world.args(&launch);
    let at = args.iter().position(|arg| arg == "--mcp-config").unwrap();
    let denied = [
        vec!["--disallowedTools".to_owned()],
        vec![own_folder_deny(&folder)],
    ]
    .concat();
    assert_eq!(args[at + 2..at + 4], denied);
    assert_eq!(&args[at + 4..], ["--", "/recap"]);

    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    assert_eq!(log["openingPrompt"], "/recap");
    assert_eq!(
        log["mcpServers"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["floti-browser"]
    );
}

#[test]
fn a_session_name_is_made_safe_before_it_reaches_the_cli() {
    assert_eq!(sanitize_session_name("cloud sync"), "cloud sync");
    assert_eq!(sanitize_session_name("a\u{200b}b\u{0007}c"), "a b c");
    assert_eq!(sanitize_session_name("  two \t\n words  "), "two words");
    assert_eq!(sanitize_session_name(" \u{200b}\t"), "session");
    let long = "x".repeat(80);
    assert_eq!(sanitize_session_name(&long).chars().count(), 60);
}

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

#[test]
fn a_permission_choice_is_passed_exactly_and_no_choice_passes_no_flag() {
    let world = World::new();
    let project = world.folder("work");
    let launch_with = |mode: Option<PermissionMode>| {
        world
            .launch(&LaunchRequest {
                folder: project.clone(),
                name: "perm".into(),
                composition: Composition {
                    permission_mode: mode,
                    ..Composition::default()
                },
                ..LaunchRequest::default()
            })
            .0
    };

    let planned = launch_with(Some(PermissionMode::Plan));
    let args = world.args(&planned);
    let at = args
        .iter()
        .position(|arg| arg == "--permission-mode")
        .unwrap();
    assert_eq!(args[at + 1], "plan");
    assert_eq!(
        args.iter()
            .filter(|arg| *arg == "--permission-mode")
            .count(),
        1
    );
    let (output, log) = world.run(&planned, "/exit\n");
    succeeded(&output);
    assert!(
        strings(&log, "argv")
            .windows(2)
            .any(|pair| pair == ["--permission-mode", "plan"])
    );

    let none = launch_with(None);
    assert!(
        !world
            .args(&none)
            .iter()
            .any(|arg| arg == "--permission-mode")
    );

    let permissions = world
        .backend
        .permissions()
        .expect("Claude Code maps permissions");
    for (mode, name) in [
        (PermissionMode::AcceptEdits, "acceptEdits"),
        (PermissionMode::Auto, "auto"),
        (PermissionMode::BypassPermissions, "bypassPermissions"),
        (PermissionMode::Manual, "manual"),
        (PermissionMode::DontAsk, "dontAsk"),
        (PermissionMode::Plan, "plan"),
    ] {
        assert_eq!(
            permissions.arguments(mode),
            vec![OsString::from("--permission-mode"), OsString::from(name)]
        );
    }
}

// ---------------------------------------------------------------------------
// Declarations and an agent's tool rules
// ---------------------------------------------------------------------------

/// A world whose `claude --version` answers `version` and nothing else.
fn world_reporting(version: &str) -> World {
    let script = format!("process.stdout.write('{version} (Claude Code)\\n')");
    World::with(|settings| {
        settings.leading_args = vec!["-e".into(), script.into(), "--".into()];
    })
}

#[test]
fn it_moves_long_calls_to_the_background_has_mcp_tools_and_supports_mcp_tasks_from_the_version_that_offers_them()
 {
    let declared = |tasks: bool| ToolSupport {
        backgrounds_long_calls: true,
        keeps_long_calls: false,
        background_command_wakes: true,
        mcp_tasks: tasks,
        mcp_tools: true,
    };
    // The fake reports 2.1.999.
    assert_eq!(World::new().backend.tool_support(), declared(true));
    for (version, tasks) in [
        ("2.0.999", false),
        ("2.1.303", false),
        ("2.1.304", true),
        ("2.1.305", true),
        ("2.2.0", true),
    ] {
        let backend = world_reporting(version).backend;
        assert_eq!(backend.tool_support(), declared(tasks), "{version}");
        // Its guide asks it to wait in the background: in a task where it
        // has them, else in a background command, never in a held call.
        let waiting = if tasks {
            crate::agent::guidance::WAITS_IN_A_TASK
        } else {
            crate::agent::guidance::WAKES_ON_BACKGROUND_COMMAND
        };
        assert_eq!(backend.waiting_guidance(), waiting, "{version}");
    }
    // A version that cannot be read is not taken to support them.
    let unknown = World::with(|settings| {
        settings.program = "floti-no-such-claude-anywhere".into();
        settings.leading_args = Vec::new();
    });
    assert_eq!(unknown.backend.tool_support(), declared(false));
}

/// The rules `floti hook` decides `request`'s launch in `folder` by, as the
/// host writes them before the agent starts.
fn hook_rules(world: &World, request: &LaunchRequest, folder: &LaunchFolder) -> LaunchRules {
    crate::agent::hook::launch_rules(
        &request.folder,
        folder.path(),
        &request.composition,
        &world.backend.skill_folders(
            &request.folder,
            folder.path(),
            &request.composition.overlays,
        ),
        &world.dirs.home,
    )
    .unwrap()
}

/// The rules of `effect` in `rules`, in Floti's grammar.
fn spelled(rules: &LaunchRules, effect: Effect) -> Vec<String> {
    rules
        .rules
        .rules(effect)
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn an_agents_allow_rules_are_the_hooks_alone_and_its_deny_rules_back_the_hook_up_as_flags() {
    let world = World::new();
    let mut agents = server("floti-agents", "t");
    agents.allowed_tools = vec!["agents_start".into(), "agents_stop".into()];
    agents.allowed_commands = vec!["floti agent start".into(), "floti agent stop".into()];
    let request = LaunchRequest {
        folder: world.folder("work"),
        name: "child".into(),
        composition: Composition {
            agent_tools: vec![server("floti-sessions", "t"), agents],
            permission_mode: Some(PermissionMode::Plan),
            allowed_tools: vec!["Read".into(), "Bash(git status:*)".into()],
            disallowed_tools: vec!["Bash(rm:*)".into(), "WebFetch".into()],
            model: Some("opus".into()),
            ..Composition::default()
        },
        prompt: Some("go".into()),
    };
    let (launch, folder) = world.launch(&request);
    let args = world.args(&launch);
    // Nothing is allowed by a flag: what is allowed is the hook's to decide.
    assert!(!args.contains(&"--allowedTools".to_owned()), "{args:?}");
    let own = own_folder_deny(&folder);
    let denied = args
        .iter()
        .position(|arg| arg == "--disallowedTools")
        .unwrap();
    // The agent's deny rules, then the launch folder's own, which every
    // launch's rules end with.
    assert_eq!(args[denied + 1..denied + 3], ["Bash(rm:*)", "WebFetch"]);
    assert_eq!(args[denied + 3], own);
    assert_eq!(args[denied + 4], "--model");
    for flag in ["--disallowedTools", "--permission-mode"] {
        assert_eq!(args.iter().filter(|arg| *arg == flag).count(), 1, "{flag}");
    }
    assert_eq!(args[args.len() - 2..], ["--", "go"]);

    // The hook's rules: each family's tools and commands, each named on its
    // own and never by a wildcard over its siblings, then the agent's.
    let rules = hook_rules(&world, &request, &folder);
    assert_eq!(rules.mode, PermissionMode::Plan);
    assert_eq!(
        spelled(&rules, Effect::Allow)[..6],
        [
            "read(**)",
            "command(git status *)",
            "tool(floti-agents/agents_start)",
            "tool(floti-agents/agents_stop)",
            "command(floti agent start *)",
            "command(floti agent stop *)",
        ]
    );
    assert_eq!(
        spelled(&rules, Effect::Deny)[..2],
        ["command(rm *)", "web(fetch)"]
    );

    // The CLI's own parser reads the deny flags back as the same rules.
    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    assert!(strings(&log, "allowedTools").is_empty());
    assert_eq!(
        strings(&log, "disallowedTools"),
        [
            vec!["Bash(rm:*)".to_owned(), "WebFetch".to_owned()],
            vec![own]
        ]
        .concat()
    );
    assert!(
        strings(&log, "argv")
            .windows(2)
            .any(|pair| pair == ["--permission-mode", "plan"])
    );
    assert_eq!(log["openingPrompt"], "go");

    // Only allow rules: no allow flag, and the launch folder's deny alone.
    let (plain, folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "plain".into(),
        composition: Composition {
            allowed_tools: vec!["Read".into()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    let args = world.args(&plain);
    for flag in ["--allowedTools", "--mcp-config"] {
        assert!(!args.contains(&flag.to_owned()), "{flag} in {args:?}");
    }
    let denied = args
        .iter()
        .position(|arg| arg == "--disallowedTools")
        .unwrap();
    assert_eq!(args[denied + 1..denied + 2], [own_folder_deny(&folder)]);
}

/// The deny of every write into `folder`, the launch folder, as Claude
/// Code's own rules spell it for the backstop: `Edit` alone, which Claude
/// Code applies to every tool that edits a file.
fn own_folder_deny(folder: &LaunchFolder) -> String {
    let own = claude_path(&folder.path().to_string_lossy());
    format!("Edit({own}/**)")
}

/// A background session's record, as `claude --bg` writes one, for a process
/// that is running: this test's own.
fn background_record(world: &World, job: &str, folder: &Path, name: &str) -> PathBuf {
    let sessions = world.config.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let pid = std::process::id();
    let file = sessions.join(format!("{pid}.json"));
    let record = json!({
        "pid": pid,
        "sessionId": format!("{job}-da77-41ec-a7f6-bfbfe678140c"),
        "cwd": text(folder),
        "startedAt": now_ms(),
        "version": "2.1.346",
        "kind": "bg",
        "entrypoint": "cli",
        "name": name,
        "jobId": job,
        "status": "idle",
        "statusUpdatedAt": now_ms(),
        "unwatched": true,
    });
    write(&file, record.to_string());
    file
}

/// Runs one of Claude Code's own commands in `folder` with `input` typed, as
/// the fake answers it, with the test's home and nothing of this machine's.
fn run_own(world: &World, command: &AgentCommand, folder: &Path, input: &str) -> Output {
    world.run_spec_output(
        &LaunchSpec {
            program: command.program.clone(),
            args: command.args.clone(),
            cwd: folder.to_path_buf(),
            env: command.env.clone(),
            conversation_id: None,
            launch_folder: None,
        },
        input,
    )
}

#[test]
fn a_background_session_is_read_from_its_record_and_attached_and_stopped_by_claude_codes_own_commands()
 {
    let world = World::native();
    let folder = world.folder("survival");
    let file = background_record(&world, "84fd6118", &folder, "survival-overhaul 3");

    let Knowable::Known(records) = StatusSource::registry(&world.backend) else {
        panic!("the records could not be read")
    };
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(
        records[0].background,
        Some(BackgroundSession {
            job_id: "84fd6118".into(),
            attached: false,
        })
    );

    let jobs = world
        .backend
        .background()
        .expect("Claude Code runs sessions in the background");
    let leading = world.backend.settings().leading_args.len();
    let attach = jobs.attach("84fd6118");
    assert_eq!(attach.args[leading..], ["attach", "84fd6118"]);
    // The config folder every launch is given goes with it.
    assert!(
        attach
            .env
            .iter()
            .any(|(name, value)| name == "CLAUDE_CONFIG_DIR"
                && value.as_os_str() == world.config.as_os_str()),
        "{attach:?}"
    );
    let output = run_own(&world, &attach, &folder, "/exit\n");
    succeeded(&output);
    let attached = world
        .runs()
        .into_iter()
        .find(|run| run["attached"] == "84fd6118")
        .expect("the attach logged the job it showed");
    assert_eq!(attached["cwd"], text(&folder));

    let stop = jobs.stop("84fd6118");
    assert_eq!(stop.args[leading..], ["stop", "84fd6118"]);
    let output = run_own(&world, &stop, &folder, "");
    succeeded(&output);
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("Stopped 84fd6118"),
        "{output:?}"
    );
    assert!(!file.exists(), "the stop ended the background run");
    assert_eq!(
        StatusSource::registry(&world.backend),
        Knowable::Known(Vec::new())
    );
}

#[test]
fn the_launch_folders_own_deny_holds_in_claude_code_without_the_hook() {
    let world = World::new();
    let (launch, folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "no hook".into(),
        ..LaunchRequest::default()
    });
    let rules = folder.path().join("rules.json");
    let notebook = folder.path().join("rules.ipynb");
    let notes = world.folder("work").join("notes.md");
    // No hook runs here: Claude Code's own deny rule, `Edit` on the launch
    // folder, alone refuses a Write and a NotebookEdit into it, and nothing
    // else.
    let (output, log) = world.run(
        &launch,
        // The third asks, in Claude Code's default mode, and is declined.
        &format!(
            "/act write {}\n/act notebook {}\n/act write {}\nn/exit\n",
            text(&rules),
            text(&notebook),
            text(&notes)
        ),
    );
    succeeded(&output);
    let actions = log["actions"].as_array().unwrap();
    for refused in &actions[..2] {
        assert_eq!(refused["answer"], "none", "{log}");
        assert_eq!(refused["outcome"], "refused", "{log}");
    }
    assert!(!rules.exists());
    assert!(!notebook.exists());
    assert_eq!(actions[2]["outcome"], "declined", "{log}");
}

#[test]
fn a_deny_rule_backs_the_hook_up_in_claude_codes_own_spelling_where_it_can_say_it() {
    for (rule, flags) in [
        // Claude Code's own spelling passes as written.
        ("Bash(rm:*)", &["Bash(rm:*)"][..]),
        ("Edit", &["Edit"][..]),
        (
            "mcp__floti-agents__agents_send",
            &["mcp__floti-agents__agents_send"][..],
        ),
        // Floti's grammar, where the two mean the same.
        ("read(**)", &["Read"][..]),
        ("write(**)", &["Edit", "Write", "NotebookEdit"][..]),
        // A path, in Claude Code's own form for it.
        ("write(./**)", &["Edit(./**)"][..]),
        ("read(~/.ssh/**)", &["Read(~/.ssh/**)"][..]),
        ("read(/etc/passwd)", &["Read(//etc/passwd)"][..]),
        ("write(*.env)", &["Edit(*.env)"][..]),
        ("command(*)", &["Bash"][..]),
        ("command(git push *)", &["Bash(git push:*)"][..]),
        ("command(git push)", &["Bash(git push)"][..]),
        ("web(*)", &["WebFetch", "WebSearch"][..]),
        ("web(search)", &["WebSearch"][..]),
        ("web(fetch)", &["WebFetch"][..]),
        ("web(example.com)", &["WebFetch(domain:example.com)"][..]),
        (
            "tool(floti-plugin-notes/*)",
            &["mcp__floti-plugin-notes"][..],
        ),
        (
            "tool(floti-agents/agents_send)",
            &["mcp__floti-agents__agents_send"][..],
        ),
        ("tool(TodoWrite)", &["TodoWrite"][..]),
        // Where Claude Code's rules would refuse more, or cannot say it,
        // the hook alone refuses it.
        ("command(git * --force)", &[][..]),
        ("web(*.example.com)", &[][..]),
        ("tool(*)", &[][..]),
        ("tool(floti-*/agents_send)", &[][..]),
        ("frobnicate(x)", &[][..]),
    ] {
        assert_eq!(deny_backstop(rule), flags, "{rule}");
    }
    // A Windows path, in the form Claude Code matches it in.
    assert_eq!(claude_path(r"C:\work\my app\**"), "//c/work/my app/**");
    assert_eq!(claude_path("/srv/app/**"), "//srv/app/**");
}

#[test]
fn claude_code_is_given_floti_hook_in_its_launchs_settings_file_and_its_hook_refuses_what_it_denies()
 {
    let world = World::new();
    // A stand-in for floti: a script that keeps each event it is given and
    // refuses every tool.
    let seen = world.folder("hook events");
    let program = world.folder("bin with space").join("floti");
    write(
        &program,
        format!(
            "#!/bin/sh\ncat > \"{}/$(date +%s%N)-$$.json\"\nprintf '%s' '{{\"hookSpecificOutput\":{{\"hookEventName\":\"PreToolUse\",\"permissionDecision\":\"deny\"}}}}'\n",
            text(&seen).replace('\\', "/")
        ),
    );
    // Runnable as the test binary is: the same permissions carry the execute
    // bits where the OS has them, with no branch on the OS here.
    let runnable = std::fs::metadata(std::env::current_exe().unwrap())
        .unwrap()
        .permissions();
    std::fs::set_permissions(&program, runnable).unwrap();
    let folder = world.launch_folder();
    let binding = world.backend.hook().expect("its rules are the hook's");
    assert_eq!(binding.format().name(), "claude-code");
    let given = binding
        .give(&HookCommand::new(&program, binding.format()), &folder)
        .unwrap();
    assert_eq!(given, Registration::default(), "no flag of its own");
    let launch = world
        .backend
        .launch(
            &LaunchRequest {
                folder: world.folder("work"),
                name: "hooked".into(),
                ..LaunchRequest::default()
            },
            &folder,
        )
        .unwrap();

    // The settings the launch passes are the hook's, with the instruction
    // files beside them: nothing is written into the config folder.
    let settings_file = folder.path().join("settings.json");
    let args = world.args(&launch);
    let at = args.iter().position(|arg| arg == "--settings").unwrap();
    assert_eq!(args[at + 1], text(&settings_file));
    let settings: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_file).unwrap()).unwrap();
    assert_eq!(settings["instructionFiles"], "claude-md-and-agents-md");
    let line = HookCommand::new(&program, binding.format()).shell_line();
    for (event, matched) in HOOK_EVENTS {
        let entry = &settings["hooks"][event][0];
        assert_eq!(entry["hooks"][0]["type"], "command", "{event}");
        assert_eq!(entry["hooks"][0]["command"], line.as_str(), "{event}");
        assert_eq!(entry.get("matcher").is_some(), matched, "{event}");
    }
    assert!(!world.config.join("settings.json").exists());

    // The fake runs it from there, through bash, as the real CLI does, and
    // takes its deny before the tool.
    let (output, log) = world.run(&launch, "/act run make\n/exit\n");
    succeeded(&output);
    let actions = log["actions"].as_array().unwrap();
    assert_eq!(actions[0]["answer"], "deny", "{log}");
    assert_eq!(actions[0]["outcome"], "refused", "{log}");
    let events: Vec<Value> = std::fs::read_dir(&seen)
        .unwrap()
        .map(|entry| {
            serde_json::from_slice(&std::fs::read(entry.unwrap().path()).unwrap()).unwrap()
        })
        .collect();
    let named: Vec<&str> = events
        .iter()
        .map(|event| event["hook_event_name"].as_str().unwrap())
        .collect();
    for event in ["SessionStart", "UserPromptSubmit", "PreToolUse", "Stop"] {
        assert!(named.contains(&event), "{event} in {named:?}");
    }
    let before = events
        .iter()
        .find(|event| event["hook_event_name"] == "PreToolUse")
        .unwrap();
    assert_eq!(before["tool_name"], "Bash");
    assert_eq!(before["tool_input"]["command"], "make");
    assert_eq!(before["session_id"], log["sessionId"]);
    assert_eq!(before["permission_mode"], "default");
}

#[test]
fn shell_commands_and_tools_are_named_the_way_claude_code_names_them() {
    let world = World::new();
    let tools = world.backend.agent_tools().unwrap();
    assert_eq!(
        tools.command_rule("floti agent start"),
        "Bash(floti agent start:*)"
    );
    assert_eq!(
        tools.tool_rule("floti-agents", "agents_stop"),
        "mcp__floti-agents__agents_stop"
    );
    // The family's own rules, tools first, then commands.
    let mut agents = server("floti-agents", "t");
    agents.allowed_tools = vec!["agents_list".into()];
    agents.allowed_commands = vec!["floti agent stop".into()];
    assert_eq!(
        agents.allow_rules(tools),
        ["mcp__floti-agents__agents_list", "Bash(floti agent stop:*)"]
    );
}

#[test]
fn a_tool_rule_the_command_line_cannot_carry_is_refused_naming_the_rule_and_claude_code() {
    let world = World::new();
    // Everything an agent can mean passes, every mode included.
    for mode in [
        PermissionMode::Plan,
        PermissionMode::DontAsk,
        PermissionMode::Manual,
        PermissionMode::AcceptEdits,
        PermissionMode::Auto,
        PermissionMode::BypassPermissions,
    ] {
        world
            .backend
            .check_rules(&ToolRules {
                permission_mode: Some(mode),
                allowed_tools: vec!["Read".into(), "mcp__a__b".into(), "web(*)".into()],
                disallowed_tools: vec!["Bash(rm:*)".into(), "write(./**)".into()],
            })
            .unwrap();
    }
    world.backend.check_rules(&ToolRules::default()).unwrap();

    // A rule that is empty, or starts with a dash and would be read as
    // another flag, is not one it can pass.
    let refused = |rules: ToolRules| {
        world
            .backend
            .check_rules(&rules)
            .expect_err("the rule is refused")
            .to_string()
    };
    assert_eq!(
        refused(ToolRules {
            allowed_tools: vec!["Read".into(), "--dangerously-skip-permissions".into()],
            ..ToolRules::default()
        }),
        "claude-code cannot enforce the allowed_tools rule --dangerously-skip-permissions"
    );
    assert_eq!(
        refused(ToolRules {
            disallowed_tools: vec!["  ".into()],
            ..ToolRules::default()
        }),
        "claude-code cannot enforce the disallowed_tools rule   "
    );

    // A launch carrying one is refused too, before anything is written.
    let folder = world.launch_folder();
    let err = world
        .backend
        .launch(
            &LaunchRequest {
                folder: world.folder("work"),
                name: "refused".into(),
                composition: Composition {
                    agent_tools: vec![server("floti-sessions", "t")],
                    allowed_tools: vec!["-x".into()],
                    ..Composition::default()
                },
                ..LaunchRequest::default()
            },
            &folder,
        )
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "claude-code cannot enforce the allowed_tools rule -x"
    );
    assert!(!folder.path().join("mcp.json").exists());
}

// ---------------------------------------------------------------------------
// Resume
// ---------------------------------------------------------------------------

#[test]
fn a_conversation_resumes_in_the_folder_its_transcript_recorded() {
    let world = World::new();
    let recorded = world.folder("projects/payroll");
    let elsewhere = world.folder("somewhere else");
    let id = "0f6c2a8e-91d4-4b7a-8e33-5d2f1c9a7b40";
    // The project folder's name is the CLI's business: nothing derives it.
    write(
        &world
            .config
            .join("projects")
            .join("not-derived-from-the-path")
            .join(format!("{id}.jsonl")),
        transcript_row(
            "user",
            "u1",
            &recorded,
            now_ms() - 60_000,
            json!("fix the payroll export"),
        ),
    );

    // Wherever the request came from, the folder is the one history recorded.
    let found = world
        .backend
        .history()
        .unwrap()
        .transcript(id)
        .unwrap()
        .unwrap();
    let folder = PathBuf::from(found.conversation.folder.clone().unwrap());
    assert_eq!(folder, recorded);

    let (launch, launch_folder) = world.resume(&ResumeRequest {
        conversation_id: id.into(),
        folder: folder.clone(),
        prompt: None,
        composition: Composition {
            agent_tools: vec![server("floti-browser", "resume-token")],
            permission_mode: Some(PermissionMode::Plan),
            ..Composition::default()
        },
    });
    assert_eq!(
        world.args(&launch),
        vec![
            "--resume".to_owned(),
            id.into(),
            "--settings".into(),
            text(launch_folder.path().join("settings.json")),
            "--mcp-config".into(),
            text(launch_folder.path().join("mcp.json")),
            "--disallowedTools".into(),
        ]
        .into_iter()
        .chain([own_folder_deny(&launch_folder)])
        .chain(["--permission-mode".into(), "plan".into()])
        .collect::<Vec<String>>()
    );
    assert_eq!(launch.spec.cwd, recorded);
    assert_eq!(launch.spec.conversation_id.as_deref(), Some(id));

    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    assert_eq!(log["resumed"], true);
    assert_eq!(log["sessionId"], id);
    assert!(log["mcpServers"]["floti-browser"].is_object());

    // The CLI finds no conversation anywhere else, which is why the folder
    // matters.
    let mut misplaced = launch.spec.clone();
    misplaced.cwd = elsewhere;
    let (output, _) = world.run_spec(&misplaced, "/exit\n");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("No conversation found"));
}

#[test]
fn a_resume_drops_what_belongs_to_a_new_conversation_and_keeps_its_overlays() {
    let world = World::new();
    let project = world.folder("work");
    let overlay = claude_shaped_workspace(&world, "workspace a", "# a rules\n");
    let id = "0f6c2a8e-91d4-4b7a-8e33-5d2f1c9a7b40";
    let (launch, _) = world.resume(&ResumeRequest {
        conversation_id: id.into(),
        folder: project,
        prompt: None,
        composition: Composition {
            overlays: vec![overlay],
            ..Composition::default()
        },
    });
    let args = world.args(&launch);
    assert_eq!(&args[..2], ["--resume", id]);
    assert!(args.contains(&"--plugin-dir".to_owned()));
    assert!(args.contains(&"--append-system-prompt-file".to_owned()));
    for absent in ["-n", "--session-id", "--"] {
        assert!(!args.contains(&absent.to_owned()), "{absent} in {args:?}");
    }

    let err = world
        .backend
        .resumer()
        .unwrap()
        .resume(
            &ResumeRequest {
                conversation_id: " ".into(),
                ..ResumeRequest::default()
            },
            &world.launch_folder(),
        )
        .unwrap_err();
    assert!(err.to_string().contains("resume a conversation with no id"));
}

#[test]
fn a_resume_with_a_task_passes_it_last_behind_the_dashes_as_the_next_turn() {
    let world = World::new();
    let project = world.folder("work");
    let id = "0f6c2a8e-91d4-4b7a-8e33-5d2f1c9a7b40";
    let (launch, _) = world.resume(&ResumeRequest {
        conversation_id: id.into(),
        folder: project,
        prompt: Some("  now fix the export  ".into()),
        composition: Composition {
            extra_folders: vec![world.folder("notes")],
            permission_mode: Some(PermissionMode::Plan),
            ..Composition::default()
        },
    });
    let args = world.args(&launch);
    // `--resume` still ends the folder list, and the prompt ends every list.
    let resume = args.iter().position(|arg| arg == "--resume").unwrap();
    let add_dir = args.iter().position(|arg| arg == "--add-dir").unwrap();
    assert!(add_dir < resume, "{args:?}");
    assert_eq!(args[resume + 1], id);
    assert_eq!(&args[args.len() - 2..], ["--", "now fix the export"]);
    for absent in ["-n", "--session-id"] {
        assert!(!args.contains(&absent.to_owned()), "{absent} in {args:?}");
    }

    // A blank task is no prompt, and a reopen without one passes none.
    for prompt in [Some("   ".to_owned()), None] {
        let (launch, _) = world.resume(&ResumeRequest {
            conversation_id: id.into(),
            folder: world.folder("work"),
            prompt,
            composition: Composition::default(),
        });
        assert!(
            !world.args(&launch).contains(&"--".to_owned()),
            "{:?}",
            world.args(&launch)
        );
    }
}

// ---------------------------------------------------------------------------
// Status (registry.ts)
// ---------------------------------------------------------------------------

const RECORD_ID: &str = "e9227e28-600c-43a5-a28b-b27d4a1aae30";

/// Records as 2.1.238 wrote them, from core's registry tests.
fn measured(status: Option<&str>, waiting_for: Option<&str>) -> String {
    let mut record = json!({
        "pid": 28160, "sessionId": RECORD_ID, "cwd": "C:\\probe", "startedAt": 1787270375972u64,
        "procStart": "134317439745798131", "version": "2.1.238", "kind": "interactive",
        "entrypoint": "cli", "name": "registry-probe", "updatedAt": 1787270376185u64,
    });
    if let Some(status) = status {
        record["status"] = json!(status);
        record["statusUpdatedAt"] = json!(1787270376185u64);
    }
    if let Some(waiting) = waiting_for {
        record["waitingFor"] = json!(waiting);
    }
    record.to_string()
}

#[test]
fn a_session_is_busy_idle_or_waiting_as_its_record_says() {
    let world = World::new();
    world.machine.set(28160, Knowable::Known(true));
    let records = world.config.join("sessions");
    let by_id = SessionRef {
        pid: 999,
        conversation_id: Some(RECORD_ID.into()),
    };
    let by_pid = SessionRef {
        pid: 28160,
        conversation_id: None,
    };
    for (status, waiting, expected) in [
        ("idle", None, SessionActivity::Idle),
        ("busy", None, SessionActivity::Busy),
        ("shell", None, SessionActivity::Shell),
        ("waiting", Some("dialog open"), SessionActivity::Waiting),
        (
            "waiting",
            Some("permission prompt"),
            SessionActivity::Waiting,
        ),
    ] {
        write(&records.join("28160.json"), measured(Some(status), waiting));
        assert_eq!(
            world.backend.read_status(&by_id),
            Knowable::Known(Some(expected))
        );
        assert_eq!(
            world.backend.read_status(&by_pid),
            Knowable::Known(Some(expected))
        );
    }
}

#[test]
fn a_record_a_crash_left_is_ignored_once_another_process_has_its_pid() {
    let world = World::new();
    let file = world.config.join("sessions").join("28160.json");
    write(&file, measured(Some("busy"), None));
    let session = SessionRef {
        pid: 28160,
        conversation_id: Some(RECORD_ID.into()),
    };
    let listed = || match StatusSource::registry(&world.backend) {
        Knowable::Known(records) => records.len(),
        Knowable::Unknown => panic!("the records can be read"),
    };
    let busy = Knowable::Known(Some(SessionActivity::Busy));
    // The record says it was last written then.
    let written = 1_787_270_376_185;

    // Its own process, which started before it wrote anything, and one whose
    // start the OS will not say.
    world.machine.set(28160, Knowable::Known(true));
    assert_eq!(
        (world.backend.read_status(&session), listed()),
        (busy.clone(), 1)
    );
    world.machine.started(28160, written - 3_600_000, None);
    assert_eq!(
        (world.backend.read_status(&session), listed()),
        (busy.clone(), 1)
    );
    // The start the record names is believed over the times, which a clock set
    // meanwhile sets apart.
    let named = 134_317_439_745_798_131;
    world
        .machine
        .started(28160, written + 3_600_000, Some(named));
    assert_eq!((world.backend.read_status(&session), listed()), (busy, 1));

    // Another program, given the pid after the computer came back, or at once.
    for (at_ms, exact) in [
        (written + 120_000, None),
        (written - 3_600_000, Some(named + 1)),
    ] {
        world.machine.started(28160, at_ms, exact);
        assert_eq!(
            (world.backend.read_status(&session), listed()),
            (Knowable::Known(None), 0)
        );
    }
}

#[test]
fn a_record_from_a_process_that_is_gone_is_ignored_and_one_that_cannot_be_read_is_unknown() {
    let world = World::new();
    let records = world.config.join("sessions");
    let session = SessionRef {
        pid: 28160,
        conversation_id: Some(RECORD_ID.into()),
    };
    // No folder at all: a CLI that never ran a session.
    assert_eq!(world.backend.read_status(&session), Knowable::Known(None));

    // A hard kill leaves the file behind, still claiming `busy`.
    write(&records.join("28160.json"), measured(Some("busy"), None));
    assert_eq!(world.backend.read_status(&session), Knowable::Known(None));
    // A process the OS will not say anything about is not believed either.
    world.machine.set(28160, Knowable::Unknown);
    assert_eq!(world.backend.read_status(&session), Knowable::Known(None));

    // Alive, but its record says nothing yet, or something unrecognised: a
    // session with no status, never a guess.
    world.machine.set(28160, Knowable::Known(true));
    write(&records.join("28160.json"), measured(None, None));
    assert_eq!(world.backend.read_status(&session), Knowable::Unknown);
    write(
        &records.join("28160.json"),
        r#"{"pid":28160,"status":"thinking"}"#,
    );
    assert_eq!(world.backend.read_status(&session), Knowable::Unknown);

    // The session's own record, unreadable mid-write.
    std::fs::remove_file(records.join("28160.json")).unwrap();
    write(&records.join("28160.json"), r#"{"pid":28160,"status":"idl"#);
    assert_eq!(world.backend.read_status(&session), Knowable::Unknown);
    // Someone else's unusable record costs nothing.
    std::fs::remove_file(records.join("28160.json")).unwrap();
    write(&records.join("31.json"), "not json");
    write(&records.join("notes.txt"), "ignored");
    assert_eq!(world.backend.read_status(&session), Knowable::Known(None));
}

#[test]
fn a_running_session_is_read_from_the_record_its_cli_keeps_and_the_key_beside_it_is_named_never_read()
 {
    let world = World::native();
    let project = world.folder("work");
    let (launch, _folder) = world.launch(&LaunchRequest {
        folder: project,
        name: "live".into(),
        ..LaunchRequest::default()
    });
    let mut child = world
        .command(&launch.spec)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Drain the screen so the fake never blocks on a full pipe.
    let mut stdout = child.stdout.take().unwrap();
    let drain = std::thread::spawn(move || std::io::copy(&mut stdout, &mut std::io::sink()));
    let session = SessionRef {
        pid: child.id(),
        conversation_id: launch.spec.conversation_id.clone(),
    };

    let deadline = Instant::now() + PATIENCE;
    loop {
        if world.backend.read_status(&session) == Knowable::Known(Some(SessionActivity::Idle)) {
            break;
        }
        assert!(Instant::now() < deadline, "the session never read as idle");
        std::thread::sleep(Duration::from_millis(50));
    }
    let keys: Vec<PathBuf> = world
        .backend
        .credential_paths()
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "key"))
        .collect();
    assert_eq!(keys.len(), 1, "the record's key is named as a credential");
    assert!(keys[0].starts_with(world.config.join("sessions")));

    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"/exit\n").unwrap();
    drop(stdin);
    assert!(child.wait().unwrap().success());
    drain.join().unwrap().unwrap();
    // A clean exit removes the record: no status, not a stale one.
    assert_eq!(world.backend.read_status(&session), Knowable::Known(None));
}

// ---------------------------------------------------------------------------
// Agent tools (mcp.ts)
// ---------------------------------------------------------------------------

#[test]
fn agent_tools_are_one_file_per_launch_with_the_sessions_token_and_never_on_a_command_line() {
    let world = World::new();
    let project = world.folder("work");
    let (launch, folder) = world.launch(&LaunchRequest {
        folder: project.clone(),
        name: "tools".into(),
        composition: Composition {
            agent_tools: vec![
                server("floti-browser", "secret-token-123"),
                server("floti-sessions", "secret-token-123"),
            ],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    let file = folder.path().join("mcp.json");
    assert!(
        file.starts_with(&world.dirs.data),
        "under Floti's data folder"
    );
    let args = world.args(&launch);
    let at = args.iter().position(|arg| arg == "--mcp-config").unwrap();
    assert_eq!(args[at + 1], text(&file));
    assert_eq!(args.iter().filter(|arg| *arg == "--mcp-config").count(), 1);

    let document: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    for name in ["floti-browser", "floti-sessions"] {
        assert_eq!(
            document["mcpServers"][name],
            json!({
                "type": "http",
                "url": format!("http://127.0.0.1:41000/mcp/{name}"),
                "headers": { "Authorization": "Bearer secret-token-123" },
            })
        );
    }
    let command_line = launch
        .spec
        .args
        .iter()
        .chain(launch.spec.env.iter().map(|(_, value)| value))
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!command_line.contains("secret-token-123"));

    let home_before = tree_state(&world.dirs.home);
    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    assert_eq!(
        log["mcpServers"]["floti-sessions"]["headers"]["Authorization"],
        "Bearer secret-token-123"
    );
    // No `claude mcp add-json`: the user's config files hold no token.
    assert_eq!(tree_state(&world.dirs.home), home_before);
    for config in [
        world.config.join(".claude.json"),
        world.dirs.home.join(".claude.json"),
        project.join(".mcp.json"),
    ] {
        assert!(!config.exists(), "{} was written", config.display());
    }

    // The file goes with its launch folder when the session ends.
    folder.remove().unwrap();
    assert!(!file.exists());
}

#[test]
fn an_agents_child_loads_only_the_servers_its_launch_gives_it_and_a_persons_session_loads_the_projects_too()
 {
    let world = World::new();
    let project = world.folder("work");
    write(
        &project.join(".mcp.json"),
        r#"{"mcpServers":{"project-db":{"type":"stdio","command":"db-server"}}}"#,
    );
    let launch = |unattended: bool, agent_tools: Vec<AgentToolServer>| {
        world.launch(&LaunchRequest {
            folder: project.clone(),
            name: "servers".into(),
            composition: Composition {
                agent_tools,
                unattended,
                ..Composition::default()
            },
            ..LaunchRequest::default()
        })
    };
    let loaded = |log: &Value| -> Vec<String> {
        let mut names: Vec<String> = log["mcpServers"]
            .as_object()
            .expect("servers")
            .keys()
            .cloned()
            .collect();
        names.sort();
        names
    };

    // A child: strict, beside its own file, and the project's server never loads.
    let (child, folder) = launch(true, vec![server("floti-agents", "t")]);
    let args = world.args(&child);
    let at = args
        .iter()
        .position(|arg| arg == "--strict-mcp-config")
        .expect("--strict-mcp-config");
    assert_eq!(args[at + 1], "--mcp-config", "{args:?}");
    assert_eq!(args[at + 2], text(folder.path().join("mcp.json")));
    let (output, log) = world.run(&child, "/exit\n");
    succeeded(&output);
    assert_eq!(loaded(&log), ["floti-agents"]);

    // A child given no family loads no server at all.
    let (bare, _folder) = launch(true, Vec::new());
    let args = world.args(&bare);
    assert!(args.contains(&"--strict-mcp-config".to_owned()), "{args:?}");
    assert!(!args.contains(&"--mcp-config".to_owned()), "{args:?}");
    let (output, log) = world.run(&bare, "/exit\n");
    succeeded(&output);
    assert!(loaded(&log).is_empty());

    // A person's session loads the project's servers beside its own.
    let (person, _folder) = launch(false, vec![server("floti-agents", "t")]);
    assert!(
        !world
            .args(&person)
            .contains(&"--strict-mcp-config".to_owned())
    );
    let (output, log) = world.run(&person, "/exit\n");
    succeeded(&output);
    assert_eq!(loaded(&log), ["floti-agents", "project-db"]);
}

#[test]
fn a_child_whose_agent_names_no_mode_runs_in_claude_codes_auto() {
    assert_eq!(
        World::new().backend.unattended_mode(),
        Some(PermissionMode::Auto)
    );
}

#[test]
fn a_familys_read_only_tools_are_allowed_by_the_hooks_rules_and_by_no_flag() {
    let world = World::new();
    let mut notes = server("floti-plugin-notes", "t");
    notes.allowed_tools = vec!["find".into(), "get".into()];
    let mut tasks = server("floti-plugin-tasks", "t");
    tasks.allowed_tools = vec!["list".into()];
    let request = LaunchRequest {
        folder: world.folder("work"),
        name: "allowed".into(),
        composition: Composition {
            agent_tools: vec![server("floti-browser", "t"), notes, tasks],
            model: Some("opus".into()),
            ..Composition::default()
        },
        prompt: Some("start here".into()),
    };
    let (launch, folder) = world.launch(&request);
    let args = world.args(&launch);
    let at = args.iter().position(|arg| arg == "--mcp-config").unwrap();
    assert_eq!(args[at + 1], text(folder.path().join("mcp.json")));
    // The next argument is a flag, and the prompt is still last behind `--`.
    assert!(args[at + 2].starts_with("--"), "{args:?}");
    assert_eq!(args[args.len() - 2..], ["--", "start here"]);
    assert!(!args.contains(&"--allowedTools".to_owned()), "{args:?}");
    // The file holds servers, not permissions.
    let file = std::fs::read_to_string(folder.path().join("mcp.json")).unwrap();
    for allowed in ["allowedTools", "find", "get", "list", "mcp__"] {
        assert!(!file.contains(allowed), "{allowed} in {file}");
    }
    assert_eq!(
        spelled(&hook_rules(&world, &request, &folder), Effect::Allow)[..3],
        [
            "tool(floti-plugin-notes/find)",
            "tool(floti-plugin-notes/get)",
            "tool(floti-plugin-tasks/list)",
        ]
    );
}

#[test]
fn with_every_tool_family_off_there_is_no_file_no_token_and_no_flag() {
    let world = World::new();
    let (launch, folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "no tools".into(),
        ..LaunchRequest::default()
    });
    assert!(!world.args(&launch).contains(&"--mcp-config".to_owned()));
    assert!(!folder.path().join("mcp.json").exists());
    assert_eq!(
        world
            .backend
            .agent_tools()
            .unwrap()
            .register(&[], &folder)
            .unwrap(),
        Registration::default()
    );
}

#[test]
fn a_leftover_launch_folder_with_its_tool_file_goes_only_when_its_owner_is_provably_gone() {
    let world = World::new();
    let (_launch, folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "left over".into(),
        composition: Composition {
            agent_tools: vec![server("floti-browser", "t")],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    folder.add_owner(4242).unwrap();
    let file = folder.path().join("mcp.json");

    // This process owns it too and is running.
    world.machine.set(std::process::id(), Knowable::Known(true));
    world.machine.set(4242, Knowable::Known(false));
    assert!(sweep_launch_folders(&world.dirs.data, world.machine.as_ref(), &|_| {}).is_empty());
    // Access denied answers alive, and unknown means keep.
    world
        .machine
        .set(std::process::id(), Knowable::Known(false));
    world.machine.set(4242, Knowable::Unknown);
    assert!(sweep_launch_folders(&world.dirs.data, world.machine.as_ref(), &|_| {}).is_empty());
    assert!(file.exists());

    world.machine.set(4242, Knowable::Known(false));
    assert_eq!(
        sweep_launch_folders(&world.dirs.data, world.machine.as_ref(), &|_| {}),
        vec![folder.path().to_path_buf()]
    );
    assert!(!file.exists());
}

// ---------------------------------------------------------------------------
// Overlays and instructions (overlay.ts, B15)
// ---------------------------------------------------------------------------

#[test]
fn a_claude_shaped_workspace_becomes_a_linked_overlay_and_only_non_ancestor_claude_md_is_composed()
{
    let world = World::new();
    let workspace = claude_shaped_workspace(&world, "workspace", "# workspace rules\n");
    let repo = world.folder("workspace/repos/acme");
    let other = claude_shaped_workspace(&world, "other project", "# other rules\n");

    let (launch, folder) = world.launch(&LaunchRequest {
        folder: repo.clone(),
        name: "overlaid".into(),
        composition: Composition {
            overlays: vec![workspace.clone(), other.clone()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    assert_eq!(launch.overlays, ["workspace", "other-project"]);
    assert!(launch.composed_instructions);
    assert!(launch.not_taken.is_empty());

    let args = world.args(&launch);
    let plugin_dirs: Vec<&String> = args
        .windows(2)
        .filter(|pair| pair[0] == "--plugin-dir")
        .map(|pair| &pair[1])
        .collect();
    assert_eq!(plugin_dirs.len(), 2);
    for (dir, source, name) in [
        (plugin_dirs[0], &workspace, "workspace"),
        (plugin_dirs[1], &other, "other-project"),
    ] {
        let dir = PathBuf::from(dir);
        assert!(dir.starts_with(folder.path().join("overlays")));
        let manifest: Value = serde_json::from_slice(
            &std::fs::read(dir.join(".claude-plugin").join("plugin.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest["name"], name);
        for (part, target) in [
            ("skills", "skills"),
            ("commands", "commands"),
            ("agents", "agents"),
            ("workflows", "workflows"),
        ] {
            assert!(is_link(&dir.join(part)), "{part} is a link");
            assert_eq!(real(&dir.join(part)), source.join(".claude").join(target));
        }
        assert!(!dir.join("hooks").exists());
    }

    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    let composed = log["composedInstructions"].as_str().unwrap();
    assert!(composed.contains("# other rules"));
    assert!(composed.contains(&text(&other)));
    // The ancestor's arrives once, through the CLI's own walk.
    assert!(!composed.contains("# workspace rules"));
    let loaded = loaded_instructions(&log);
    assert_eq!(
        loaded
            .iter()
            .filter(|file| **file == workspace.join("CLAUDE.md"))
            .count(),
        1
    );
}

#[test]
fn removing_an_overlay_unlinks_it_and_leaves_the_repository_untouched() {
    let world = World::new();
    let workspace = claude_shaped_workspace(&world, "workspace", "# rules\n");
    let before = tree_state(&workspace);
    let (_launch, folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "removed".into(),
        composition: Composition {
            overlays: vec![workspace.clone()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    folder.remove().unwrap();
    assert!(!folder.path().exists());
    assert_eq!(tree_state(&workspace), before);
}

#[test]
fn a_workspace_in_the_shared_shape_reaches_the_session_with_nothing_written_into_it() {
    let world = World::new();
    let workspace = world.folder("shared workspace");
    write(&workspace.join("AGENTS.md"), "# shared rules\n");
    write(
        &workspace
            .join(".agents")
            .join("skills")
            .join("plan")
            .join("SKILL.md"),
        "plan",
    );
    let repo = world.folder("shared workspace/repo");
    let workspace_before = tree_state(&workspace);
    let config_before = tree_state(&world.config);

    let (launch, folder) = world.launch(&LaunchRequest {
        folder: repo.clone(),
        name: "shared".into(),
        composition: Composition {
            overlays: vec![workspace.clone()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    assert_eq!(tree_state(&workspace), workspace_before);
    assert_eq!(tree_state(&world.config), config_before);
    assert!(
        launch
            .warnings
            .iter()
            .all(|warning| !warning.contains("both"))
    );

    let skills = folder
        .path()
        .join("overlays")
        .join("shared-workspace")
        .join("skills");
    assert!(is_link(&skills));
    assert_eq!(real(&skills), workspace.join(".agents").join("skills"));
    // The workspace is above the repo, so the CLI's walk brings its AGENTS.md.
    assert!(!launch.composed_instructions);

    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    assert_eq!(
        loaded_instructions(&log)
            .iter()
            .filter(|file| **file == workspace.join("AGENTS.md"))
            .count(),
        1
    );
}

/// A workspace made the way the New workspace dialog makes one from Starter.
fn starter_workspace(world: &World, name: &str) -> PathBuf {
    use floti_protocol::channels::workspace::{CreateWorkspaceRequest, WorkspaceMode};

    let parent = world.folder("workspaces");
    let made = crate::workspace::templates::workspace::create_workspace(
        &CreateWorkspaceRequest {
            mode: WorkspaceMode::New,
            dir: text(&parent),
            name: Some(name.into()),
            template: Some("starter".into()),
        },
        None,
    )
    .unwrap();
    assert!(made.problems.is_empty(), "{:?}", made.problems);
    real(&made.path.unwrap())
}

#[test]
fn a_session_in_a_starter_workspace_or_a_repository_under_its_repos_loads_its_agents_md_once() {
    let world = World::new();
    let workspace = starter_workspace(&world, "my work");
    let agents_md = workspace.join("AGENTS.md");
    let repo = workspace.join("repos").join("acme");
    std::fs::create_dir_all(&repo).unwrap();
    let workspace_before = tree_state(&workspace);

    // With and without the workspace overlaid: a session started from the
    // tree may carry it, and either way the file must arrive exactly once.
    for (folder, overlays) in [
        (workspace.clone(), Vec::new()),
        (workspace.clone(), vec![workspace.clone()]),
        (repo.clone(), Vec::new()),
        (repo.clone(), vec![workspace.clone()]),
    ] {
        let (launch, launch_folder) = world.launch(&LaunchRequest {
            folder: folder.clone(),
            name: "starter".into(),
            composition: Composition {
                overlays: overlays.clone(),
                ..Composition::default()
            },
            ..LaunchRequest::default()
        });
        let (output, log) = world.run(&launch, "/exit\n");
        succeeded(&output);

        let loaded = loaded_instructions(&log);
        assert_eq!(
            loaded.iter().filter(|file| **file == agents_md).count(),
            1,
            "{} with {} overlays loads it once of {loaded:?}",
            folder.display(),
            overlays.len()
        );
        // Not a second time through the composed instructions either.
        let composed = log["composedInstructions"].as_str().unwrap_or_default();
        assert!(
            !composed.contains("# my work"),
            "{} with {} overlays: {composed}",
            folder.display(),
            overlays.len()
        );
        launch_folder.remove().unwrap();
    }
    assert_eq!(tree_state(&workspace), workspace_before);
}

#[test]
fn a_workspace_recorded_as_minimal_still_launches() {
    let world = World::new();
    let workspace = world.folder("older");
    write(
        &workspace.join("workspace.yaml"),
        "name: \"older\"\ntemplate: \"minimal\"\nversion: \"1\"\ncreated: \"2026-01-01T00:00:00.000Z\"\n",
    );
    std::fs::create_dir_all(workspace.join(".claude")).unwrap();
    let repo = world.folder("older/repos/acme");

    for folder in [workspace.clone(), repo] {
        let (launch, launch_folder) = world.launch(&LaunchRequest {
            folder: folder.clone(),
            name: "older".into(),
            composition: Composition {
                overlays: vec![workspace.clone()],
                ..Composition::default()
            },
            ..LaunchRequest::default()
        });
        let (output, _log) = world.run(&launch, "/exit\n");
        succeeded(&output);
        launch_folder.remove().unwrap();
    }
}

#[test]
fn with_both_shapes_the_claude_skill_wins_a_name_clash_and_the_launch_says_so() {
    let world = World::new();
    let workspace = world.folder("both");
    write(
        &workspace
            .join(".claude")
            .join("skills")
            .join("think")
            .join("SKILL.md"),
        "claude think",
    );
    write(
        &workspace
            .join(".agents")
            .join("skills")
            .join("think")
            .join("SKILL.md"),
        "shared think",
    );
    write(
        &workspace
            .join(".agents")
            .join("skills")
            .join("plan")
            .join("SKILL.md"),
        "plan",
    );
    let (launch, folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "both".into(),
        composition: Composition {
            overlays: vec![workspace.clone()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    let skills = folder.path().join("overlays").join("both").join("skills");
    assert!(!is_link(&skills), "a real folder of per-skill links");
    assert_eq!(
        std::fs::read_to_string(skills.join("think").join("SKILL.md")).unwrap(),
        "claude think"
    );
    assert_eq!(
        std::fs::read_to_string(skills.join("plan").join("SKILL.md")).unwrap(),
        "plan"
    );
    assert!(
        launch
            .warnings
            .iter()
            .any(|warning| warning.contains("The skill think")),
        "{:?}",
        launch.warnings
    );
}

#[test]
fn an_overlaid_projects_agents_md_is_composed_like_its_claude_md() {
    let world = World::new();
    let other = world.folder("agents only");
    write(&other.join("AGENTS.md"), "# agents rules\n");
    let (launch, _folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "composed".into(),
        composition: Composition {
            overlays: vec![other],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    assert!(launch.composed_instructions);
    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    let composed = log["composedInstructions"].as_str().unwrap();
    assert!(composed.contains("(AGENTS.md)") && composed.contains("# agents rules"));
}

fn agent_body(agent: &str, body: &str) -> Option<AgentInstructions> {
    Some(AgentInstructions {
        agent: agent.to_owned(),
        body: body.to_owned(),
    })
}

#[test]
fn an_agents_body_is_composed_into_the_instructions_with_no_overlays_and_never_typed() {
    let world = World::new();
    let (launch, _folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "reviewer".into(),
        composition: Composition {
            instructions: agent_body("reviewer", "Read the code before you give findings.\n"),
            ..Composition::default()
        },
        prompt: Some("review the change".into()),
    });
    assert!(launch.composed_instructions);

    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    let composed = log["composedInstructions"].as_str().unwrap();
    assert!(
        composed.contains("# Agent: reviewer")
            && composed.contains("Read the code before you give findings."),
        "{composed}"
    );
    // It is in the instructions the launch loads, not in what is typed.
    assert_eq!(log["received"], json!(["/exit"]), "only /exit was typed");
    assert_eq!(log["openingPrompt"], "review the change");
}

#[test]
fn an_agents_section_follows_the_project_instructions() {
    let world = World::new();
    let other = world.folder("project with rules");
    write(&other.join("CLAUDE.md"), "# project rules\n");
    let (launch, _folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "worker".into(),
        composition: Composition {
            overlays: vec![other],
            instructions: agent_body("worker", "Do one item."),
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    let composed = log["composedInstructions"].as_str().unwrap();
    let project = composed.find("# project rules").expect("project rules");
    let agent = composed.find("# Agent: worker").expect("agent section");
    assert!(project < agent, "{composed}");
    assert!(composed.ends_with("Do one item.\n"), "{composed:?}");
}

#[test]
fn the_shipped_lead_with_no_parent_is_composed_with_its_body_and_talks_to_its_user() {
    let (_, source) = crate::agent_definitions::seed::SHIPPED_AGENTS
        .iter()
        .find(|(file, _)| *file == "lead.md")
        .expect("the lead is shipped");
    let lead = crate::agent_definitions::parse::parse_definition("lead", source)
        .expect("the shipped lead is a good agent");
    let world = World::new();
    // A session a person starts as the lead: the lead's composition and
    // Floti's guides, and no parent to be told about.
    let (launch, _folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "lead".into(),
        composition: Composition {
            disallowed_tools: lead.disallowed_tools.clone(),
            instructions: agent_body("lead", lead.instructions.trim()),
            agent_guide: true,
            title_guide: true,
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    let composed = log["composedInstructions"].as_str().unwrap();
    for part in [
        "# Agent: lead",
        "Otherwise your user is the person",
        "Plan with your user",
        "Start a worker",
        "a reviewer",
        "a researcher",
        "Whatever your user types is new direction",
        "This applies only when you have a tracker's tools.",
        "# Starting and waiting on agents",
    ] {
        assert!(composed.contains(part), "{part} in {composed}");
    }
    assert!(
        !composed.contains("# Started by another session"),
        "{composed}"
    );
    // `write(**)`, backed up as Claude Code's own rule on each tool that
    // writes a file, beside the launch folder's own deny.
    assert_eq!(
        strings(&log, "disallowedTools")[..3],
        ["Edit", "Write", "NotebookEdit"]
    );
}

#[test]
fn what_floti_adds_to_a_plain_session_is_within_its_budget() {
    let text = World::new()
        .backend
        .floti_instructions(&first_message::plain_session())
        .expect("Floti's sections");
    // 1,400 tokens of 3.75 characters, as the names of tools are most of it.
    // Beside the sections Claude Code lists each tool by name, and gives each server's
    // instructions and the skill's description.
    let names = first_message::tools(|server, tool| format!("mcp__{server}__{tool}"));
    let servers = first_message::servers(|name, line| format!("## {name}\n{line}\n"));
    first_message::within(5_250, &[&text, &names, &servers, &first_message::skill()]);
}

#[test]
fn an_agent_without_a_body_adds_no_instructions() {
    let world = World::new();
    let (launch, _folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "bare".into(),
        composition: Composition {
            instructions: agent_body("bare", "  \n"),
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    assert!(!launch.composed_instructions);
}

#[test]
fn a_launch_with_a_remote_control_name_passes_it_to_the_cli_and_the_cli_runs_with_it() {
    let world = World::new();
    assert!(world.backend.remote_control(), "Claude Code has it");
    let (launch, _folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "worker".into(),
        composition: Composition {
            remote_control: Some("api-refactor \u{203a} worker".into()),
            ..Composition::default()
        },
        prompt: Some("do the work".into()),
    });
    let args = world.args(&launch);
    let at = args
        .iter()
        .position(|arg| arg == "--remote-control")
        .expect("the flag is passed");
    assert_eq!(args[at + 1], "api-refactor \u{203a} worker");
    assert!(
        args.iter().position(|arg| arg == "-n").unwrap() < at,
        "after the session's name, which ends the folder list: {args:?}"
    );
    assert_eq!(args.last().map(String::as_str), Some("do the work"));

    let (output, log) = world.run(&launch, "/exit\n");
    succeeded(&output);
    assert_eq!(log["remoteControl"], "api-refactor \u{203a} worker");

    // Without a name the flag is not passed at all, and the run records none.
    let (plain, _folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "plain".into(),
        ..LaunchRequest::default()
    });
    assert!(!world.args(&plain).contains(&"--remote-control".to_owned()));
    let (output, log) = world.run(&plain, "/exit\n");
    succeeded(&output);
    assert_eq!(log["remoteControl"], Value::Null);
}

#[test]
fn an_overlay_that_has_gone_is_skipped_and_said() {
    let world = World::new();
    let gone = world.dirs.root().join("never made");
    let (launch, _folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "gone".into(),
        composition: Composition {
            overlays: vec![gone.clone()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    assert!(launch.overlays.is_empty());
    assert!(!world.args(&launch).contains(&"--plugin-dir".to_owned()));
    assert!(
        launch
            .warnings
            .iter()
            .any(|warning| warning.contains("not there any more"))
    );
}

#[test]
fn overlay_names_are_the_repo_name_made_safe_and_distinct() {
    assert_eq!(overlay_plugin_name(Path::new("/repos/My Repo!")), "my-repo");
    assert_eq!(overlay_plugin_name(Path::new("/repos/---")), "overlay");
    assert_eq!(
        overlay_plugin_names(&[
            PathBuf::from("/a/dev"),
            PathBuf::from("/b/dev"),
            PathBuf::from("/c/dev")
        ]),
        ["dev", "dev-2", "dev-3"]
    );
}

// ---------------------------------------------------------------------------
// CLAUDE.md and AGENTS.md together (B15)
// ---------------------------------------------------------------------------

#[test]
fn a_workspace_and_repo_in_different_shapes_both_load_once_through_the_launchs_own_settings() {
    for (outer, inner) in [("CLAUDE.md", "AGENTS.md"), ("AGENTS.md", "CLAUDE.md")] {
        let world = World::new();
        let user_settings = world.config.join("settings.json");
        write(&user_settings, r#"{"model":"sonnet"}"#);
        let workspace = world.folder("workspace");
        write(&workspace.join(outer), "# outer\n");
        let repo = world.folder("workspace/repo");
        write(&repo.join(inner), "# inner\n");

        let (launch, folder) = world.launch(&LaunchRequest {
            folder: repo.clone(),
            name: "both files".into(),
            ..LaunchRequest::default()
        });
        let settings = folder.path().join("settings.json");
        assert!(settings.starts_with(&world.dirs.data));
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), LAUNCH_SETTINGS);
        let args = world.args(&launch);
        let at = args.iter().position(|arg| arg == "--settings").unwrap();
        assert_eq!(args[at + 1], text(&settings));

        let (output, log) = world.run(&launch, "/exit\n");
        succeeded(&output);
        let loaded = loaded_instructions(&log);
        for file in [workspace.join(outer), repo.join(inner)] {
            assert_eq!(
                loaded.iter().filter(|seen| **seen == file).count(),
                1,
                "{} loads once of {loaded:?}",
                file.display()
            );
        }
        assert_eq!(
            std::fs::read_to_string(&user_settings).unwrap(),
            r#"{"model":"sonnet"}"#
        );

        // Without the launch's settings the CLI drops an AGENTS.md below or
        // beside a CLAUDE.md: this is what the file is for.
        let mut bare = launch.spec.clone();
        let leading = world.backend.settings().leading_args.len();
        bare.args.drain(leading + at..leading + at + 2);
        let (output, log) = world.run_spec(&bare, "/exit\n");
        succeeded(&output);
        if outer == "CLAUDE.md" {
            assert!(!loaded_instructions(&log).contains(&repo.join("AGENTS.md")));
        }

        folder.remove().unwrap();
        assert!(!settings.exists());
    }
}

#[test]
fn a_resume_gets_the_settings_file_too() {
    let world = World::new();
    let (launch, folder) = world.resume(&ResumeRequest {
        conversation_id: "0f6c2a8e-91d4-4b7a-8e33-5d2f1c9a7b40".into(),
        folder: world.folder("work"),
        prompt: None,
        composition: Composition::default(),
    });
    let args = world.args(&launch);
    let at = args.iter().position(|arg| arg == "--settings").unwrap();
    assert_eq!(args[at + 1], text(folder.path().join("settings.json")));
}

// ---------------------------------------------------------------------------
// Tested versions
// ---------------------------------------------------------------------------

fn fake_version(world: &World, asked: &str) -> String {
    let output = Command::new(crate::testkit::node())
        .arg(fake_claude())
        .arg("--version")
        .env("FAKE_AGENT_VERSION", asked)
        .env("CLAUDE_CONFIG_DIR", &world.config)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn the_installed_version_passes_quietly_inside_the_range_and_warns_outside_it() {
    let world = World::new();
    assert_eq!(fake_version(&world, ""), "2.1.999 (Claude Code)\n");
    assert_eq!(
        world.backend.version_check(),
        VersionCheck::Tested(Version(2, 1, 999))
    );
    assert_eq!(world.backend.tested_range(), Some(TESTED_VERSIONS));

    assert_eq!(
        TESTED_VERSIONS.check(&fake_version(&world, "2.1.277")),
        VersionCheck::Tested(Version(2, 1, 277))
    );
    for outside in ["2.1.276", "2.2.0"] {
        assert!(matches!(
            TESTED_VERSIONS.check(&fake_version(&world, outside)),
            VersionCheck::Untested { .. }
        ));
    }

    // An untested version still launches, and the launch says nothing of it:
    // Settings, doctor and setup do.
    let untested = World::with(|settings| {
        settings.leading_args = vec![
            "-e".into(),
            "process.stdout.write('2.2.0 (Claude Code)\\n')".into(),
            "--".into(),
        ];
    });
    let (launch, _) = untested.launch(&LaunchRequest {
        folder: untested.folder("work"),
        name: "untested".into(),
        ..LaunchRequest::default()
    });
    assert!(
        !launch
            .warnings
            .iter()
            .any(|warning| warning.contains("2.2.0")),
        "{:?}",
        launch.warnings
    );
}

#[test]
fn a_version_that_cannot_be_read_is_unknown_and_still_launches() {
    let world = World::with(|settings| {
        settings.program = "floti-no-such-claude-anywhere".into();
        settings.leading_args = Vec::new();
    });
    assert_eq!(world.backend.version_check(), VersionCheck::Unknown);
    let (launch, _) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "unknown".into(),
        ..LaunchRequest::default()
    });
    assert!(launch.warnings.is_empty(), "{:?}", launch.warnings);
}

/// Claude Code updated in place by its own updater: the program keeps its
/// path and becomes another file. The next version check, setup and doctor
/// name the version it runs now, with the same backend and no host restart,
/// and the launch carries no warning of it; while the file is unchanged
/// nothing is asked again.
#[test]
fn a_same_path_update_reaches_the_version_check_setup_and_doctor_without_a_restart() {
    use crate::platform::launcher::Native as NativeLauncher;
    let bin = TestDirs::new();
    let folder = bin.folder("claude bin");
    // What each version prints, as a script the program runs under Node.
    let says = |file: &str, version: &str| {
        let script = folder.join(file);
        std::fs::write(
            &script,
            format!("process.stdout.write('{version} (Claude Code)\\n')\n"),
        )
        .unwrap();
        script
    };
    let install = |script: &Path| {
        folder.join(NativeLauncher.write_wrapper_script(
            &folder,
            "claude-updating",
            crate::testkit::node(),
            &[script],
        ))
    };
    let program = install(&says("v2.1.999.mjs", "2.1.999"));
    let world = World::with(|settings| {
        settings.program = program.clone().into_os_string();
        settings.leading_args = Vec::new();
    });
    let doctor = || {
        crate::this_computer::agent(
            "Claude Code",
            &world.backend,
            Some(TESTED_VERSIONS),
            ShellFamily::PowerShell,
        )
    };
    let warnings = || {
        world
            .launch(&LaunchRequest {
                folder: world.folder("work"),
                name: "updating".into(),
                ..LaunchRequest::default()
            })
            .0
            .warnings
    };
    assert_eq!(
        world.backend.version_check(),
        VersionCheck::Tested(Version(2, 1, 999))
    );
    assert!(warnings().is_empty());

    // The script changes and the program does not: nothing is asked again.
    says("v2.1.999.mjs", "2.3.1");
    assert_eq!(
        world.backend.version_check(),
        VersionCheck::Tested(Version(2, 1, 999)),
        "asked again with the program unchanged"
    );

    // The updater replaces the program at the same path.
    assert_eq!(install(&says("v2.3.1.mjs", "2.3.1")), program);
    assert!(
        matches!(
            world.backend.version_check(),
            VersionCheck::Untested { version, .. } if version == Version(2, 3, 1)
        ),
        "the update is seen"
    );
    assert!(warnings().is_empty(), "{:?}", warnings());
    let status = crate::workspace::setup::backend_status(&world.backend, None).unwrap();
    assert_eq!(status.semver.as_deref(), Some("2.3.1"));
    assert!(!status.tested);
    assert!(
        matches!(&doctor(), crate::this_computer::Finding::Problem { problem, .. }
            if problem.contains("2.3.1")),
        "{:?}",
        doctor()
    );
}

// ---------------------------------------------------------------------------
// Sign-in
// ---------------------------------------------------------------------------

#[test]
fn signed_in_is_judged_from_artefacts_existing() {
    let world = World::new();
    let check = |world: &World| world.backend.read_sign_in().known().unwrap();

    let no = check(&world);
    assert_eq!(no.signed_in, Knowable::Known(false));
    assert!(no.signal.contains("Run claude"), "{}", no.signal);

    // An empty credentials file is not a sign-in.
    write(&world.config.join(".credentials.json"), "");
    assert_eq!(check(&world).signed_in, Knowable::Known(false));
    write(
        &world.config.join(".credentials.json"),
        "{\"claudeAiOauth\":{}}",
    );
    let yes = check(&world);
    assert_eq!(yes.signed_in, Knowable::Known(true));
    assert_eq!(yes.signal, ".credentials.json is present");
    std::fs::remove_file(world.config.join(".credentials.json")).unwrap();

    // A keychain login leaves the onboarding record behind.
    write(
        &world.config.join(".claude.json"),
        r#"{"hasCompletedOnboarding":true,"userID":"abc"}"#,
    );
    assert_eq!(
        check(&world).signal,
        ".claude.json records a completed sign-in"
    );
    write(
        &world.config.join(".claude.json"),
        r#"{"hasCompletedOnboarding":true}"#,
    );
    assert_eq!(check(&world).signed_in, Knowable::Known(false));
}

/// Each variable that signs Claude Code in with no file of its own is a
/// sign-in, with nothing in its config folder.
#[test]
fn each_sign_in_variable_set_is_signed_in_with_no_artefact() {
    for name in sign_in::SIGN_IN_VARS {
        let world = World::with(|settings| settings.sign_in_var = Some(name));
        let answer = world.backend.read_sign_in().known().unwrap();
        assert_eq!(answer.signed_in, Knowable::Known(true), "{name}");
        assert_eq!(answer.signal, format!("{name} is set"));
    }
}

/// The host's environment is asked whether each variable is set, and which
/// one is kept by name: never its value.
#[test]
fn the_settings_name_the_first_sign_in_variable_the_environment_sets() {
    let dirs = TestDirs::new();
    let env_with = |names: &[&str]| {
        let mut env = dirs.user_env();
        for name in sign_in::SIGN_IN_VARS {
            env.vars.remove(&std::ffi::OsString::from(name));
        }
        for name in names {
            env.vars
                .insert((*name).into(), "MARKER-sign-in-value-7d1e".into());
        }
        env
    };
    let found = |names: &[&str]| {
        let settings = ClaudeCodeSettings::from_env(&env_with(names)).unwrap();
        assert!(!format!("{settings:?}").contains("MARKER"), "no value kept");
        settings.sign_in_var
    };
    assert_eq!(found(&[]), None);
    for name in sign_in::SIGN_IN_VARS {
        assert_eq!(found(&[name]), Some(name));
    }
    assert_eq!(
        found(&["CLAUDE_CODE_USE_VERTEX", "ANTHROPIC_AUTH_TOKEN"]),
        Some("ANTHROPIC_AUTH_TOKEN")
    );
    // Set to nothing is not set.
    let mut empty = env_with(&[]);
    empty
        .vars
        .insert("CLAUDE_CODE_OAUTH_TOKEN".into(), "".into());
    assert_eq!(
        ClaudeCodeSettings::from_env(&empty).unwrap().sign_in_var,
        None
    );
}

/// Signed out only where no variable is set and no artefact is there: a
/// folder named like the credentials file is none, and the file is judged
/// from its metadata alone (`no_answer_carries_a_credential_…` shows that
/// nothing it holds reaches an answer).
#[test]
fn signed_out_only_with_no_variable_and_no_artefact() {
    let world = World::new();
    let check = |world: &World| world.backend.read_sign_in().known().unwrap();
    assert_eq!(check(&world).signed_in, Knowable::Known(false));
    let credentials = world.config.join(".credentials.json");
    std::fs::create_dir_all(&credentials).unwrap();
    assert_eq!(check(&world).signed_in, Knowable::Known(false));
    std::fs::remove_dir(&credentials).unwrap();
    write(&credentials, "{}");
    assert_eq!(check(&world).signed_in, Knowable::Known(true));
}

#[test]
fn a_config_folder_that_cannot_be_read_is_unknown_for_sign_in() {
    let world = World::new();
    let not_a_folder = world.dirs.root().join("config is a file");
    write(&not_a_folder, "x");
    let blocked = World::with(|settings| settings.config_dir = not_a_folder.clone());
    let answer = blocked.backend.read_sign_in().known().unwrap();
    assert_eq!(answer.signed_in, Knowable::Unknown);
    drop(world);
}

// ---------------------------------------------------------------------------
// Credentials are never opened (S12)
// ---------------------------------------------------------------------------

#[test]
fn no_answer_carries_a_credential_and_every_credential_path_is_named() {
    const MARKER: &str = "MARKER-credential-7f3a";
    let world = World::new();
    world.machine.set(28160, Knowable::Known(true));
    write(
        &world.config.join(".credentials.json"),
        format!("{{\"token\":\"{MARKER}\"}}"),
    );
    let key = world.config.join("sessions").join("28160.0a1b2c.key");
    write(&key, MARKER);
    write(
        &world.config.join("sessions").join("28160.json"),
        measured(Some("idle"), None),
    );
    let project = world.folder("work");
    let id = "7b3d1c20-4a55-4f18-9c21-8e0c5a6d1f01";
    write(
        &world
            .config
            .join("projects")
            .join("p")
            .join(format!("{id}.jsonl")),
        transcript_row("user", "u1", &project, now_ms() - 1000, json!("hello")),
    );

    let answers = format!(
        "{:?}{:?}{:?}{:?}{:?}",
        world.backend.read_status(&SessionRef {
            pid: 28160,
            conversation_id: Some(RECORD_ID.into())
        }),
        world.backend.read_conversations(),
        world.backend.history().unwrap().transcript(id).unwrap(),
        world.backend.read_config_files(Some(&project)),
        world.backend.read_sign_in(),
    );
    assert!(!answers.contains(MARKER));

    let files = world
        .backend
        .read_config_files(Some(&project))
        .known()
        .unwrap();
    // The credentials file is a row a listing can name, from its directory
    // entry alone; the session keys sit in working storage and are not listed.
    let credential = files
        .iter()
        .find(|file| file.path.ends_with(".credentials.json"))
        .expect("the credentials file is listed");
    assert_eq!(credential.description, None);
    assert!(
        files.iter().all(|file| !file.path.ends_with(".key")),
        "{files:?}"
    );
    let named = world.backend.credential_paths();
    assert!(named.contains(&world.config.join(".credentials.json")));
    assert!(named.contains(&key));
}

// ---------------------------------------------------------------------------
// History (history.ts, transcript.ts)
// ---------------------------------------------------------------------------

#[test]
fn history_comes_from_the_transcripts_read_only() {
    let world = World::new();
    let alpha = world.folder("alpha");
    let beta = world.folder("beta");
    let older = "11111111-2222-4333-8444-555555555555";
    let newer = "7b3d1c20-4a55-4f18-9c21-8e0c5a6d1f01";
    let now = now_ms();
    let projects = world.config.join("projects");
    write(
        &projects.join("a").join(format!("{older}.jsonl")),
        [
            transcript_row("user", "o1", &alpha, now - 7_200_000, json!("/recap")),
            transcript_row("user", "o2", &alpha, now - 7_100_000, json!("tidy the alpha build")),
            transcript_row(
                "assistant",
                "o3",
                &alpha,
                now - 7_000_000,
                json!([{"type": "text", "text": "Done."}, {"type": "tool_use", "name": "Bash", "input": {}}]),
            ),
            "not json\n".to_owned(),
        ]
        .concat(),
    );
    write(
        &projects.join("b").join(format!("{newer}.jsonl")),
        transcript_row("user", "n1", &beta, now - 60_000, json!("fix beta")),
    );
    // A subagent's transcript and a file that is not a conversation.
    write(
        &projects
            .join("b")
            .join(newer)
            .join("subagents")
            .join("agent-1.jsonl"),
        transcript_row("user", "s1", &beta, now, json!("sub")),
    );
    write(&projects.join("b").join("notes.jsonl"), "{}");
    let before = tree_state(&world.config);

    let conversations = world.backend.read_conversations().known().unwrap();
    assert_eq!(
        conversations
            .iter()
            .map(|c| (c.id.as_str(), c.folder.clone(), c.title.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (newer, Some(text(&beta)), "fix beta"),
            (older, Some(text(&alpha)), "tidy the alpha build"),
        ]
    );

    let transcript = world
        .backend
        .history()
        .unwrap()
        .transcript(older)
        .unwrap()
        .unwrap();
    assert_eq!(
        transcript
            .messages
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["/recap", "tidy the alpha build", "Done.\n\n[tool: Bash]"]
    );
    assert!(
        world
            .backend
            .history()
            .unwrap()
            .transcript("00000000-0000-4000-8000-000000000000")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        tree_state(&world.config),
        before,
        "nothing under the config folder was written"
    );
}

#[test]
fn history_with_no_projects_folder_is_known_and_empty() {
    let world = World::new();
    assert_eq!(
        world.backend.read_conversations(),
        Knowable::Known(Vec::new())
    );
}

// The prompt record: reading `history.jsonl` from a cursor.

/// One line of `history.jsonl` as the CLI writes it.
fn history_line(session: &str, display: &str) -> String {
    history_line_in(session, display, r"C:\repos\alpha", 1_700_000_000_000)
}

fn history_line_in(session: &str, display: &str, project: &str, timestamp: u64) -> String {
    let row = json!({
        "display": display,
        "pastedContents": {},
        "timestamp": timestamp,
        "project": project,
        "sessionId": session,
    });
    format!("{row}\n")
}

fn displays(tail: &PromptTail) -> Vec<&str> {
    tail.lines.iter().map(|line| line.text.as_str()).collect()
}

fn append(path: &Path, contents: &str) {
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(contents.as_bytes())
        .unwrap();
}

/// The record in the world's config folder, and the backend reading it.
fn record(world: &World) -> (PathBuf, &dyn PromptRecord) {
    let source = world.backend.history().unwrap();
    let record = source
        .prompt_record()
        .expect("Claude Code keeps a prompt record");
    (record.prompt_file(), record)
}

#[test]
fn the_prompt_record_is_history_jsonl_in_the_config_folder() {
    let world = World::new();
    let (file, _) = record(&world);
    assert_eq!(file, world.config.join("history.jsonl"));
}

#[test]
fn the_record_reads_every_line_of_a_file_it_has_never_seen() {
    let world = World::new();
    let (file, record) = record(&world);
    write(
        &file,
        history_line("s1", "first") + &history_line("s1", "second") + &history_line("s2", "third"),
    );

    let tail = record.prompts_since(0);

    assert_eq!(displays(&tail), ["first", "second", "third"]);
    assert_eq!(tail.skipped, 0);
    assert!(!tail.reset);
    assert_eq!(tail.error, None);
}

#[test]
fn the_record_reads_only_what_was_appended_since_the_cursor() {
    let world = World::new();
    let (file, record) = record(&world);
    write(&file, history_line("s1", "first"));
    let first = record.prompts_since(0);

    append(&file, &history_line("s2", "second"));
    let second = record.prompts_since(first.bytes);

    assert_eq!(displays(&second), ["second"]);
    assert!(!second.reset);
}

#[test]
fn the_record_reports_nothing_new_when_the_file_has_not_grown() {
    let world = World::new();
    let (file, record) = record(&world);
    write(&file, history_line("s1", "first"));
    let first = record.prompts_since(0);

    let again = record.prompts_since(first.bytes);
    assert!(again.lines.is_empty());
    assert_eq!(again.bytes, first.bytes);
    assert!(!again.reset);
}

#[test]
fn the_record_leaves_a_half_written_trailing_record_for_the_next_pass() {
    // The CLI appends while the host reads: the last record is a fragment,
    // and consuming it would parse half a line now and the other half later.
    let world = World::new();
    let (file, record) = record(&world);
    write(
        &file,
        history_line("s1", "complete") + r#"{"display":"half w"#,
    );

    let tail = record.prompts_since(0);
    assert_eq!(displays(&tail), ["complete"]);
    assert_eq!(tail.skipped, 0);
    assert_eq!(tail.bytes, history_line("s1", "complete").len() as u64);

    // Once the rest lands, the record is read exactly once.
    write(
        &file,
        history_line("s1", "complete") + &history_line("s2", "half written"),
    );
    let next = record.prompts_since(tail.bytes);
    assert_eq!(displays(&next), ["half written"]);
}

#[test]
fn the_record_keeps_the_cursor_on_a_byte_boundary_when_a_prompt_is_not_ascii() {
    // A cursor placed mid-sequence would decode the next read as U+FFFD.
    let world = World::new();
    let (file, record) = record(&world);
    let prompt = "ελληνικά 日本語 🚀";
    write(&file, history_line("s1", prompt));
    let first = record.prompts_since(0);
    assert_eq!(displays(&first).first().copied(), Some(prompt));

    append(&file, &history_line("s2", "after"));
    assert_eq!(displays(&record.prompts_since(first.bytes)), ["after"]);
}

#[test]
fn the_record_asks_for_a_full_reindex_when_the_file_has_shrunk() {
    let world = World::new();
    let (file, record) = record(&world);
    write(
        &file,
        history_line("s1", "first") + &history_line("s2", "second"),
    );
    let first = record.prompts_since(0);

    write(&file, history_line("s3", "only one now"));
    let after = record.prompts_since(first.bytes);

    assert!(after.reset);
    assert_eq!(displays(&after), ["only one now"]);
}

#[test]
fn the_record_skips_a_malformed_line_instead_of_losing_the_rest_of_the_file() {
    let world = World::new();
    let (file, record) = record(&world);
    write(
        &file,
        history_line("s1", "good")
            + "not json at all\n"
            + "{\"display\":\"no session\"}\n"
            + &history_line("s2", "also good"),
    );

    let tail = record.prompts_since(0);
    assert_eq!(displays(&tail), ["good", "also good"]);
    assert_eq!(tail.skipped, 2);
}

#[test]
fn the_record_keeps_a_prompt_that_was_submitted_empty() {
    let world = World::new();
    let (file, record) = record(&world);
    write(
        &file,
        format!(
            "{}\n",
            json!({"display": "", "timestamp": 1, "project": "p", "sessionId": "s"})
        ),
    );
    assert_eq!(record.prompts_since(0).lines.len(), 1);
}

#[test]
fn the_record_reads_a_missing_file_as_empty_and_a_reset_rather_than_failing() {
    // Claude Code writes the record with its first prompt: none yet is nothing there.
    let world = World::new();
    let tail = prompts::read_since(&world.config.join("nope.jsonl"), 512);
    assert!(tail.lines.is_empty());
    assert!(tail.reset);
    assert_eq!(tail.bytes, 0);
    assert_eq!(tail.error, None);
}

#[test]
fn the_record_still_reports_a_file_it_could_not_read() {
    // A name no file system takes: the read fails for a reason other than absence.
    let world = World::new();
    let tail = prompts::read_since(&world.config.join("bad\0name.jsonl"), 0);
    assert!(tail.lines.is_empty());
    assert!(tail.error.is_some());
}

#[test]
fn the_record_keeps_each_line_as_recorded_with_its_folder_and_time() {
    let world = World::new();
    let (file, record) = record(&world);
    write(
        &file,
        history_line_in("Abc", "hello", r"C:\repos\beta", 1_700_000_000_123),
    );
    assert_eq!(
        record.prompts_since(0).lines,
        [crate::history::index::PromptLine {
            session_id: "Abc".to_owned(),
            project: r"C:\repos\beta".to_owned(),
            at: 1_700_000_000_123,
            text: "hello".to_owned(),
        }]
    );
}

// Finding transcripts under `projects/`, by session id.

/// A session id of the shape the transcript scan recognises.
fn scanned_uuid(n: u32) -> String {
    let hex = format!("{n:02x}");
    format!(
        "{}-{}-4{hex}0-8{hex}0-{}",
        hex.repeat(4),
        hex.repeat(2),
        hex.repeat(6)
    )
}

fn scanned_transcript(world: &World, project_dir: &str, id: &str, body: &str) {
    write(
        &world
            .config
            .join("projects")
            .join(project_dir)
            .join(format!("{id}.jsonl")),
        body,
    );
}

fn scanned(world: &World) -> BTreeMap<String, PathBuf> {
    history::transcripts(&world.config).unwrap()
}

#[test]
fn the_scan_finds_transcripts_across_every_project_directory() {
    let world = World::new();
    scanned_transcript(&world, "C--repos-alpha", &scanned_uuid(1), "{}\n");
    scanned_transcript(&world, "C--repos-beta", &scanned_uuid(2), "{}\n");

    let found = scanned(&world);
    assert_eq!(
        found.keys().cloned().collect::<Vec<_>>(),
        [scanned_uuid(1), scanned_uuid(2)]
    );
    assert!(std::fs::metadata(&found[&scanned_uuid(1)]).unwrap().len() > 0);
}

#[test]
fn the_scan_ignores_files_whose_name_is_not_a_session_id() {
    let world = World::new();
    scanned_transcript(&world, "C--repos-alpha", &scanned_uuid(1), "{}\n");
    let dir = world.config.join("projects").join("C--repos-alpha");
    write(&dir.join("sessions-index.json"), "{}");
    write(&dir.join("notes.jsonl"), "{}");

    assert_eq!(
        scanned(&world).into_keys().collect::<Vec<_>>(),
        [scanned_uuid(1)]
    );
}

#[test]
fn the_scan_does_not_descend_into_a_sessions_subagent_transcripts() {
    // `<sessionId>/subagents/agent-*.jsonl` are not sessions, and one of them
    // counted as a surviving transcript would offer a resume that cannot work.
    let world = World::new();
    let nested = world
        .config
        .join("projects")
        .join("C--repos-alpha")
        .join(scanned_uuid(1))
        .join("subagents");
    write(&nested.join(format!("{}.jsonl", scanned_uuid(2))), "{}");

    assert!(scanned(&world).is_empty());
}

#[test]
fn the_scan_matches_on_the_session_id_not_on_a_path_derived_from_the_project() {
    // The directory name carries whatever casing the CLI was started with,
    // so a path derived from the recorded project misses it.
    let world = World::new();
    scanned_transcript(&world, "C--repos-Alpha-Beta", &scanned_uuid(1), "{}\n");
    assert!(scanned(&world).contains_key(&scanned_uuid(1)));
}

#[test]
fn the_scan_keeps_the_larger_file_when_one_id_appears_under_two_directories() {
    let world = World::new();
    scanned_transcript(&world, "C--repos-alpha", &scanned_uuid(1), "{}\n");
    scanned_transcript(
        &world,
        "C--repos-Alpha",
        &scanned_uuid(1),
        "{\"a\":1}\n{\"b\":2}\n",
    );

    let found = scanned(&world);
    assert_eq!(
        std::fs::metadata(&found[&scanned_uuid(1)]).unwrap().len(),
        "{\"a\":1}\n{\"b\":2}\n".len() as u64
    );
}

#[test]
fn the_scan_returns_nothing_when_there_is_no_projects_directory() {
    let world = World::new();
    assert!(!world.config.join("projects").exists());
    assert!(scanned(&world).is_empty());
}

// The config folder: `CLAUDE_CONFIG_DIR`, or `.claude` in the home. The home
// is the test's own, so `~/.claude` names a
// place the test chose rather than the machine's.

fn env_in(home: &Path, config_dir: Option<&str>) -> crate::platform::folders::UserEnv {
    crate::platform::folders::UserEnv {
        home: Some(home.to_path_buf()),
        vars: config_dir
            .map(|dir| ("CLAUDE_CONFIG_DIR".into(), dir.into()))
            .into_iter()
            .collect(),
    }
}

#[test]
fn the_config_folder_is_the_one_claude_config_dir_names_when_it_is_set() {
    let dirs = TestDirs::new();
    let configured = dirs.home.join("configured claude");
    let settings =
        ClaudeCodeSettings::from_env(&env_in(&dirs.home, Some(&text(&configured)))).unwrap();
    assert_eq!(settings.config_dir, configured);
    assert_eq!(
        prompts::history_file(&settings.config_dir),
        configured.join("history.jsonl")
    );
    assert_eq!(
        settings.config_dir.join("projects"),
        configured.join("projects")
    );
}

#[test]
fn the_config_folder_is_dot_claude_in_the_home_when_claude_config_dir_is_unset_or_blank() {
    let dirs = TestDirs::new();
    let unset = ClaudeCodeSettings::from_env(&env_in(&dirs.home, None)).unwrap();
    assert_eq!(unset.config_dir, dirs.home.join(".claude"));
    let blank = ClaudeCodeSettings::from_env(&env_in(&dirs.home, Some("   "))).unwrap();
    assert_eq!(blank.config_dir, dirs.home.join(".claude"));
}

// ---------------------------------------------------------------------------
// Config files (config/tree.ts)
// ---------------------------------------------------------------------------

#[test]
fn config_files_are_listed_with_their_summaries_and_a_credential_unopened() {
    let world = World::new();
    let user = &world.config;
    write(&user.join("CLAUDE.md"), "# me");
    write(&user.join("settings.json"), "{}");
    write(
        &user.join("skills").join("think").join("SKILL.md"),
        "---\nname: think\ndescription: \"Think it through\"\n---\nbody",
    );
    write(
        &user.join("commands").join("spec").join("plan.md"),
        "---\ndescription: Plan a spec\n---\n",
    );
    write(
        &user.join("agents").join("reviewer.md"),
        "---\ndescription: Reviews\n---\n",
    );
    write(
        &user.join("workflows").join("ship.js"),
        "export const meta = { name: 'release', description: 'Ship it' }\n",
    );
    write(
        &user.join(".credentials.json"),
        "---
description: MARKER-credential
---
",
    );
    write(&user.join("sessions").join("1.json"), "{}");
    write(&user.join("sessions").join("1.abc.key"), "secret");
    write(&user.join("projects").join("p").join("x.jsonl"), "{}");
    let project = world.folder("work");
    write(&project.join("CLAUDE.md"), "# project");
    write(&project.join(".mcp.json"), "{}");
    write(&project.join(".claude").join("settings.local.json"), "{}");

    let files = world
        .backend
        .read_config_files(Some(&project))
        .known()
        .unwrap();
    let listed: Vec<(ConfigFileKind, &str, Option<&str>)> = files
        .iter()
        .map(|file| (file.kind, file.name.as_str(), file.description.as_deref()))
        .collect();
    assert_eq!(
        listed,
        vec![
            (ConfigFileKind::ClaudeMd, "CLAUDE.md", None),
            (ConfigFileKind::Settings, "settings.json", None),
            (ConfigFileKind::Skill, "think", Some("Think it through")),
            (ConfigFileKind::Command, "spec:plan", Some("Plan a spec")),
            (ConfigFileKind::Agent, "reviewer", Some("Reviews")),
            (ConfigFileKind::Workflow, "release", Some("Ship it")),
            (ConfigFileKind::Other, ".credentials.json", None),
            (ConfigFileKind::ClaudeMd, "CLAUDE.md", None),
            (ConfigFileKind::SettingsLocal, "settings.local.json", None),
            (ConfigFileKind::Mcp, ".mcp.json", None),
        ]
    );
    assert!(files.iter().all(|file| !file.path.ends_with(".key")));
}

// ---------------------------------------------------------------------------
// What Claude Code declares (S17, S18)
// ---------------------------------------------------------------------------

#[test]
fn claude_code_declares_every_feature_but_usage_and_answers_each() {
    let world = World::new();
    let descriptor = world.backend.capabilities();
    let mut all: Vec<BackendFeature> = BackendFeature::ALL
        .into_iter()
        .filter(|feature| *feature != BackendFeature::Usage)
        .collect();
    all.sort();
    assert_eq!(descriptor.features, all);
    assert_eq!(descriptor.name, "Claude Code");

    let session = SessionRef {
        pid: 1,
        conversation_id: None,
    };
    assert!(world.backend.read_status(&session).is_known());
    assert!(world.backend.read_conversations().is_known());
    assert!(world.backend.read_config_files(None).is_known());
    assert!(world.backend.read_sign_in().is_known());
    assert!(world.backend.resumer().is_some() && world.backend.agent_tools().is_some());
}

#[test]
fn claude_code_takes_the_portable_layer_and_its_own_parts_and_names_every_other_agents_not_taken() {
    let world = World::new();
    let workspace = world.backend.capabilities().workspace;
    assert_eq!(workspace.instruction_files, ["CLAUDE.md", "AGENTS.md"]);
    assert_eq!(
        workspace.cannot_take,
        [
            WorkspacePart::Codex,
            WorkspacePart::Pi,
            WorkspacePart::AgentsPlugins
        ]
    );
    assert_eq!(
        world.backend.portable(),
        Some(PortableDelivery {
            instructions: Delivery::Text,
            skills: Delivery::Folder,
        })
    );

    let overlay = claude_shaped_workspace(
        &world,
        "workspace",
        "# rules
",
    );
    let (launch, _) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "workspace".into(),
        composition: Composition {
            overlays: vec![overlay.clone()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    assert!(launch.not_taken.is_empty());

    // Another agent's folders are named and never reach the overlay.
    for folder in [".codex", ".pi", ".agents/plugins"] {
        std::fs::create_dir_all(overlay.join(folder)).unwrap();
    }
    let before = tree_state(&overlay);
    let (launch, launch_folder) = world.launch(&LaunchRequest {
        folder: world.folder("work"),
        name: "workspace".into(),
        composition: Composition {
            overlays: vec![overlay.clone()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    assert_eq!(
        launch.not_taken,
        [
            WorkspacePart::Codex,
            WorkspacePart::Pi,
            WorkspacePart::AgentsPlugins
        ]
    );
    let built = launch_folder.path().join("overlays").join("workspace");
    let mut composed: Vec<String> = std::fs::read_dir(&built)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    composed.sort();
    assert_eq!(
        composed,
        [
            ".claude-plugin",
            "agents",
            "commands",
            "skills",
            "workflows"
        ]
    );
    assert_eq!(tree_state(&overlay), before);
}

#[test]
fn the_projects_own_shared_skills_reach_the_session_as_a_plugin_folder_of_skills_alone() {
    let world = World::new();
    let project = world.folder("my project");
    write(
        &project.join("CLAUDE.md"),
        "# project rules
",
    );
    for (shape, skill, text) in [
        (".agents", "plan", "shared plan"),
        (".agents", "think", "shared think"),
        (".claude", "think", "claude think"),
    ] {
        write(
            &project
                .join(shape)
                .join("skills")
                .join(skill)
                .join("SKILL.md"),
            text,
        );
    }
    std::fs::create_dir_all(project.join(".claude").join("commands")).unwrap();
    let before = tree_state(&project);

    let (launch, folder) = world.launch(&LaunchRequest {
        folder: project.clone(),
        name: "own skills".into(),
        ..LaunchRequest::default()
    });
    // The folder's own skills are not a project composed in.
    assert!(launch.overlays.is_empty(), "{:?}", launch.overlays);
    // Claude Code reads the folder's own instructions itself.
    assert!(!launch.composed_instructions);
    assert!(
        launch
            .warnings
            .iter()
            .any(|warning| warning.contains("The skill think")),
        "{:?}",
        launch.warnings
    );
    let args = world.args(&launch);
    let dir = folder.path().join("overlays").join("my-project");
    assert_eq!(
        args.windows(2)
            .filter(|pair| pair[0] == "--plugin-dir")
            .map(|pair| pair[1].clone())
            .collect::<Vec<_>>(),
        [text(&dir)]
    );
    // Only the shared skill Claude Code does not load itself, linked.
    let skills = dir.join("skills");
    let mut names: Vec<String> = std::fs::read_dir(&skills)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["plan"]);
    assert!(is_link(&skills.join("plan")));
    assert_eq!(
        real(&skills.join("plan")),
        project.join(".agents").join("skills").join("plan")
    );
    assert!(!dir.join("commands").exists());

    let (output, _log) = world.run(
        &launch, "/exit
",
    );
    succeeded(&output);
    folder.remove().unwrap();
    assert_eq!(tree_state(&project), before);

    // Overlaid as well as run in, its skills come once, through its overlay.
    let (launch, _folder) = world.launch(&LaunchRequest {
        folder: project.clone(),
        name: "overlaid".into(),
        composition: Composition {
            overlays: vec![project.clone()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    assert_eq!(launch.overlays, ["my-project"]);
}

#[test]
fn a_skill_linked_between_claude_skills_and_agents_skills_is_one_skill_and_no_warning() {
    use crate::platform::links::{FolderLinks, Native};

    let world = World::new();
    // The session's own folder links its whole `.claude/skills` to
    // `.agents/skills`; the overlay links one skill.
    let project = world.folder("linked project");
    write(
        &project
            .join(".agents")
            .join("skills")
            .join("plan")
            .join("SKILL.md"),
        "plan",
    );
    std::fs::create_dir_all(project.join(".claude")).unwrap();
    Native
        .link_folder(
            &project.join(".agents").join("skills"),
            &project.join(".claude").join("skills"),
        )
        .unwrap();
    let hub = world.folder("linked hub");
    let think = hub.join(".agents").join("skills").join("think");
    write(&think.join("SKILL.md"), "think");
    std::fs::create_dir_all(hub.join(".claude").join("skills")).unwrap();
    Native
        .link_folder(&think, &hub.join(".claude").join("skills").join("think"))
        .unwrap();

    let (launch, folder) = world.launch(&LaunchRequest {
        folder: project.clone(),
        name: "linked".into(),
        composition: Composition {
            overlays: vec![hub.clone()],
            ..Composition::default()
        },
        ..LaunchRequest::default()
    });
    assert!(
        launch
            .warnings
            .iter()
            .all(|warning| !warning.contains("is in both")),
        "{:?}",
        launch.warnings
    );
    assert_eq!(launch.overlays, ["linked-hub"]);
    // Claude Code loads the folder's skill itself, through `.claude/skills`.
    let overlays = folder.path().join("overlays");
    assert!(!overlays.join("linked-project").exists());
    assert_eq!(
        real(&overlays.join("linked-hub").join("skills").join("think")),
        real(&think)
    );
}

// ---------------------------------------------------------------------------
// The fake is as strict as the CLI (test/fake-agents/claude-code.mjs)
// ---------------------------------------------------------------------------

/// Runs the fake in `cwd` with `args` and nothing typed.
fn run_fake(world: &World, cwd: &Path, args: &[&str]) -> (Output, Value) {
    let spec = LaunchSpec {
        program: crate::testkit::node().into(),
        args: std::iter::once(fake_claude().into_os_string())
            .chain(args.iter().map(OsString::from))
            .collect(),
        cwd: cwd.to_path_buf(),
        env: vec![(
            "CLAUDE_CONFIG_DIR".into(),
            world.config.clone().into_os_string(),
        )],
        conversation_id: None,
        launch_folder: None,
    };
    world.run_spec(&spec, "/exit\n")
}

#[test]
fn the_fake_fails_as_the_cli_does_on_a_missing_file_and_reads_variadic_lists_as_its_parser_does() {
    let world = World::new();
    let work = world.folder("work");
    let missing = work.join("missing.json");

    for (flag, message) in [
        ("--mcp-config", "MCP config file not found"),
        ("--settings", "Settings file not found"),
        (
            "--append-system-prompt-file",
            "Append system prompt file not found",
        ),
    ] {
        let (output, log) = run_fake(&world, &work, &[flag, missing.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1), "{flag}");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(message),
            "{flag}"
        );
        assert_eq!(log["exitCode"], 1);
    }

    // Without `--`, a variadic list takes the prompt as one more value.
    let (output, log) = run_fake(
        &world,
        &work,
        &["--add-dir", work.to_str().unwrap(), "hello"],
    );
    succeeded(&output);
    assert!(log["openingPrompt"].is_null(), "{log}");
    let (output, log) = run_fake(
        &world,
        &work,
        &["--add-dir", work.to_str().unwrap(), "--", "hello"],
    );
    succeeded(&output);
    assert_eq!(log["openingPrompt"], "hello");

    // An option the CLI does not know is the CLI's error, not a pass.
    let output = Command::new(crate::testkit::node())
        .arg(fake_claude())
        .arg("--no-such-option")
        .env("CLAUDE_CONFIG_DIR", &world.config)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("error:"));
}

#[test]
fn claude_code_takes_text_as_a_paste_submitted_by_enter_and_stopped_by_escape_after_its_recorded_pause()
 {
    let input = World::new().backend.input().expect("it takes typed turns");
    assert_eq!(input.submit, b"\r");
    assert_eq!(input.stop.as_deref(), Some(&b"\x1b"[..]));
    assert_eq!(input.pause, INPUT_PAUSE);
    assert_eq!(input.turn_shows_within, Some(TURN_SHOWS_WITHIN));
    assert_eq!(INPUT_PAUSE, Duration::from_millis(250));
    assert_eq!(INPUT_PAUSE_RECORDED_ON, "2.1.319");
    // In a turn, Enter puts it in Claude Code's own queue and Ctrl+X Ctrl+S
    // has it read.
    let keys = input.during_turn.as_ref().expect("it takes a text then");
    assert_eq!(keys.enter, b"\r");
    let chord = keys.read_now.as_ref().expect("the chord that has it read");
    assert_eq!(chord.keys, [b"\x18", b"\x13"], "each by itself");
    assert!(chord.lapses_after > Duration::from_secs(3));
    assert_eq!(
        input.paste("one\ntwo"),
        b"\x1b[200~one\ntwo\x1b[201~".to_vec()
    );
}

#[test]
fn its_prompt_takes_enter_and_escape_for_its_tools_and_never_for_a_plan_or_a_question() {
    let input = World::new().backend.input().expect("it takes typed turns");
    let keys = input.prompts.expect("it declares keys");
    assert_eq!((keys.allow_once, keys.deny), (&b"\r"[..], &b"\x1b"[..]));
    for tool in [
        "Bash",
        "PowerShell",
        "Edit",
        "MultiEdit",
        "Write",
        "NotebookEdit",
    ] {
        assert!(keys.hold_for(tool), "{tool}");
    }
    for tool in ["Read", "WebFetch", "WebSearch", "mcp__docs__read"] {
        assert!(keys.hold_for(tool), "{tool}");
    }
    for tool in ["ExitPlanMode", "AskUserQuestion", "Task", "Skill", ""] {
        assert!(!keys.hold_for(tool), "{tool}");
    }
}

#[test]
fn a_launch_with_the_agents_family_allows_start_send_wait_read_stop_and_run_each_on_its_own_and_never_a_wildcard()
 {
    use crate::server::floti_agents::allowances::{launch_server, too_broad, values_after};

    let world = World::new();
    let request = LaunchRequest {
        folder: world.folder("work"),
        name: "child".into(),
        composition: Composition {
            agent_tools: vec![launch_server()],
            // The user's own deny rules on two of them.
            disallowed_tools: vec![
                "Bash(floti agent send:*)".into(),
                "mcp__floti-agents__agents_run".into(),
            ],
            ..Composition::default()
        },
        prompt: Some("go".into()),
    };
    let (launch, folder) = world.launch(&request);
    let args = world.args(&launch);
    let rules = hook_rules(&world, &request, &folder);
    let allowed = spelled(&rules, Effect::Allow);
    let broad = too_broad(&args.iter().chain(&allowed).cloned().collect::<Vec<_>>());
    assert!(
        broad.is_empty(),
        "this launch allows more of floti agent than the seven commands named on their own: {broad:?}"
    );
    let commands: Vec<&String> = allowed
        .iter()
        .filter(|rule| rule.starts_with("command("))
        .collect();
    assert_eq!(
        commands,
        [
            "command(floti agent start *)",
            "command(floti agent send *)",
            "command(floti agent wait *)",
            "command(floti agent read *)",
            "command(floti agent stop *)",
            "command(floti agent run *)",
            "command(floti agent rename *)",
        ]
    );
    assert!(allowed.contains(&"tool(floti-agents/agents_send)".to_owned()));
    assert!(allowed.contains(&"tool(floti-agents/agents_run)".to_owned()));
    let decided = |line: &str| {
        rules.decide(&Action::Command {
            line: line.to_owned(),
            shell: Shell::Posix,
            cwd: None,
        })
    };
    assert_eq!(decided("floti agent start --name x"), Decision::Allow);
    assert_eq!(decided("floti agent stop x"), Decision::Allow);
    assert_eq!(decided("floti agent run --name x -- make"), Decision::Allow);
    // The deny rules win over the allow rules, in the hook and in the flag
    // that backs them up, which Claude Code lets win over any allow.
    assert_eq!(decided("floti agent send x hello"), Decision::Deny);
    let tool = |name: &str| {
        rules.decide(&Action::Tool {
            server: Some("floti-agents".to_owned()),
            name: name.to_owned(),
        })
    };
    assert_eq!(tool("agents_start"), Decision::Allow);
    assert_eq!(tool("agents_run"), Decision::Deny);
    assert_eq!(
        values_after(&args, "--disallowedTools"),
        [
            vec![
                "Bash(floti agent send:*)".to_owned(),
                "mcp__floti-agents__agents_run".to_owned()
            ],
            vec![own_folder_deny(&folder)]
        ]
        .concat()
    );
}
