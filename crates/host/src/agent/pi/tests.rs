//! Pi's launch as Floti composes it, and what it reads of a Pi that is
//! installed: its models, its version and whether it is signed in. Pi run as a
//! session, as the fake, is driven by the contract suite
//! (`tests/it/contract`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use floti_protocol::Knowable;
use floti_protocol::channels::common::PermissionMode;
use serde_json::Value;

use super::*;
use crate::agent::local::{LOCAL_KEY_ENV, LocalModelGiven, Thinking};
use crate::agent::{AgentInstructions, first_message};
use crate::agent_tools::DirectAccess;
use crate::session::StatusReport;
use crate::testkit::{FakePi, TestDirs, eventually};

fn launch_with(
    fake: &FakePi,
    dirs: &TestDirs,
    cwd: &Path,
    prompt: Option<&str>,
    composition: Composition,
) -> crate::Result<Launch> {
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    fake.backend().launch(
        &LaunchRequest {
            folder: cwd.to_path_buf(),
            name: "a session".into(),
            prompt: prompt.map(str::to_owned),
            composition,
        },
        &folder,
    )
}

/// The value after each `flag` of `launch`'s arguments, before any `--`.
fn given(launch: &Launch, flag: &str) -> Vec<String> {
    let args: Vec<String> = launch
        .spec
        .args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .take_while(|arg| arg != "--")
        .collect();
    args.windows(2)
        .filter(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
        .collect()
}

fn env_of(launch: &Launch, name: &str) -> Option<String> {
    let mut found = launch.spec.env.iter().filter(|(key, _)| key == name);
    let value = found.next().map(|(_, value)| value.to_string_lossy());
    assert!(found.next().is_none(), "{name} once");
    value.map(|value| value.into_owned())
}

fn file_name(path: &str) -> String {
    let name = Path::new(path).file_name().expect("a file");
    name.to_string_lossy().into_owned()
}

#[test]
fn a_launch_gives_pi_flotis_extension_and_a_conversation_and_writes_only_in_its_folder() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let cwd = dirs.folder("my project");
    let token = "secret-token";
    let launch = launch_with(
        &fake,
        &dirs,
        &cwd,
        Some("@notes first"),
        Composition {
            permission_mode: Some(PermissionMode::DontAsk),
            unattended: true,
            agent_tools: vec![AgentToolServer {
                name: "floti-agents".into(),
                url: "http://127.0.0.1:4100/mcp/agents".into(),
                token: token.into(),
                ..AgentToolServer::default()
            }],
            ..Composition::default()
        },
    )
    .unwrap();
    let folder = launch.spec.launch_folder.clone().unwrap();

    let extensions = given(&launch, "-e");
    assert_eq!(extensions.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&extensions[0]).unwrap(),
        extension::EXTENSION
    );
    assert!(Path::new(&extensions[0]).starts_with(&folder));
    assert_eq!(
        given(&launch, "--session-id").first(),
        launch.spec.conversation_id.as_ref()
    );
    // Nothing to compose leaves Pi to find its own additions.
    assert!(given(&launch, "--append-system-prompt").is_empty());
    let last = &launch.spec.args[launch.spec.args.len() - 2..];
    assert_eq!(last, ["--", " @notes first"], "a prompt, never a file");

    assert!(
        launch
            .spec
            .args
            .iter()
            .all(|arg| !arg.to_string_lossy().contains(token))
    );
    let agent_dir = fake.agent_dir().to_string_lossy().into_owned();
    for (name, value) in [
        ("PI_PROGRAM_STATUS", "1"),
        ("PI_CODING_AGENT_DIR", &agent_dir),
        (extension::DONT_ASK_ENV, "1"),
        (extension::UNATTENDED_ENV, "1"),
        (crate::agent_cli::TOKEN_VAR, token),
    ] {
        assert_eq!(env_of(&launch, name).as_deref(), Some(value), "{name}");
    }
    assert_eq!(std::fs::read_dir(fake.agent_dir()).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(&cwd).unwrap().count(), 0);
}

/// What the profile and the role give, as Pi is given it, and nothing of it
/// for a launch with none.
#[test]
fn pis_options_are_flags_of_one_launch_with_flotis_extension_last() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let cwd = dirs.folder("my project");
    let owned = |list: &[&str]| list.iter().map(|&item| item.to_owned()).collect();
    let started = |pi: PiOptions| {
        let composition = Composition {
            pi,
            ..Composition::default()
        };
        launch_with(&fake, &dirs, &cwd, None, composition).unwrap()
    };
    let launch = started(PiOptions {
        extensions: owned(&["npm:pi-notes@1.2.0", "git:github.com/example/a, b"]),
        tools: owned(&["-bash", "+grep"]),
        models: owned(&["anthropic/*:high", "openai-codex/gpt-6-luna"]),
    });
    let extensions = given(&launch, "-e");
    assert_eq!(
        extensions[..2],
        ["npm:pi-notes@1.2.0", "git:github.com/example/a, b"]
    );
    assert_eq!(extensions.len(), 3);
    let folder = launch.spec.launch_folder.as_ref().unwrap();
    assert!(Path::new(&extensions[2]).starts_with(folder));
    assert_eq!(given(&launch, "--tools"), ["-bash,+grep"]);
    assert_eq!(
        given(&launch, "--models"),
        ["anthropic/*:high,openai-codex/gpt-6-luna"]
    );
    assert_eq!(std::fs::read_dir(fake.agent_dir()).unwrap().count(), 0);

    // One that Pi has installed is loaded once, from where Pi keeps it.
    fake.write("settings.json", r#"{ "packages": ["npm:pi-notes"] }"#);
    let launch = started(PiOptions {
        extensions: owned(&["npm:pi-notes@1.2.0", "npm:pi-review"]),
        ..PiOptions::default()
    });
    assert_eq!(given(&launch, "-e")[..1], ["npm:pi-review"]);
    assert_eq!(given(&launch, "-e").len(), 2);

    let plain = started(PiOptions::default());
    assert_eq!(given(&plain, "-e").len(), 1);
    for flag in ["--tools", "--models"] {
        assert!(plain.spec.args.iter().all(|arg| arg != flag), "{flag}");
    }
}

/// The fake takes the flags the real one does, and loads each extension.
#[test]
fn pi_starts_with_its_options_and_loads_an_extension_of_the_projects() {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};

    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let cwd = dirs.folder("my project");
    let own = "./my tools/own.ts";
    std::fs::create_dir(cwd.join("my tools")).unwrap();
    std::fs::write(
        cwd.join(own),
        "import { writeFileSync } from 'node:fs'\nexport default (_pi: unknown): void => writeFileSync('loaded', '')\n",
    )
    .unwrap();
    let composition = Composition {
        pi: PiOptions {
            extensions: vec![own.to_owned()],
            tools: vec!["-bash".to_owned()],
            models: vec!["openai-codex/*".to_owned()],
        },
        ..Composition::default()
    };
    let spec = launch_with(&fake, &dirs, &cwd, None, composition)
        .unwrap()
        .spec;
    let mut child = Command::new(&spec.program)
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .envs(spec.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // It shows its prompt once it has started.
    let mut screen = child.stdout.take().unwrap();
    let mut shown = Vec::new();
    while !shown.ends_with(b"> ") {
        let mut byte = [0];
        assert_eq!(screen.read(&mut byte).unwrap(), 1, "it ended: {shown:?}");
        shown.push(byte[0]);
    }
    child.stdin.take().unwrap().write_all(b"/exit\r").unwrap();
    std::io::copy(&mut screen, &mut std::io::sink()).unwrap();
    assert!(child.wait().unwrap().success());
    assert!(cwd.join("loaded").is_file());
    let logs = fake.logs();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0]["extensions"][0], own);
}

#[test]
fn what_is_composed_comes_after_the_additions_pi_would_have_read_itself() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let cwd = dirs.folder("my project");
    let own = cwd.join(".pi").join("APPEND_SYSTEM.md");
    let users = fake.agent_dir().join("APPEND_SYSTEM.md");
    let appended = || {
        let composition = Composition {
            instructions: Some(AgentInstructions {
                agent: "worker".into(),
                body: "# the body".into(),
            }),
            ..Composition::default()
        };
        let launch = launch_with(&fake, &dirs, &cwd, None, composition).unwrap();
        assert!(launch.composed_instructions);
        given(&launch, "--append-system-prompt")
    };

    let alone = appended();
    assert_eq!(alone.len(), 1);
    assert_eq!(file_name(&alone[0]), INSTRUCTIONS_FILE);
    let written = std::fs::read_to_string(&alone[0]).unwrap();
    assert!(written.contains("# the body"), "{written}");

    fake.write("APPEND_SYSTEM.md", "the user's");
    assert_eq!(appended()[..1], [users.to_string_lossy()]);
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, "the project's").unwrap();
    let both = appended();
    assert_eq!(both[0], own.to_string_lossy());
    assert_eq!(both.len(), 2, "one of Pi's own, as Pi reads it");
}

/// The rules hold for the name of a batch file, which nothing starts here, so
/// they are the same on every OS.
#[test]
fn a_prompt_reaches_the_installers_pi_whole_and_is_refused_where_windows_would_cut_it() {
    let dirs = TestDirs::new();
    let (fake, root) = FakePi::install_managed(&dirs);
    let mut settings = fake.settings();
    let node_dir = dirs.folder("pi node");
    let node = node_dir.join("node.exe");
    std::fs::write(&node, "").unwrap();
    settings.node_dir = Some(node_dir);
    let args = ["--", "say \"hi\"\nand more"].map(OsString::from);
    let program = PiBackend::new(settings).program(&args).unwrap();
    assert_eq!(program.program, node);
    assert!(Path::new(&program.args[0]).starts_with(root.join("releases").join("1.12.0")));
    assert_eq!(program.args[1..], args);
    let named = (
        OsString::from("PI_MANAGED_INSTALL_ROOT"),
        root.clone().into_os_string(),
    );
    assert_eq!(program.env, [named]);

    // A batch file that is not known: where the OS runs one through its
    // command processor, only what that passes on whole is given.
    std::fs::remove_file(root.join("managed-install.json")).unwrap();
    let backend = fake.backend();
    let plain = backend
        .program(&["--".into(), "say hi & more".into()])
        .unwrap();
    for lost in ["one\ntwo", "say \"hi\""] {
        let asked = backend.program(&["--".into(), lost.into()]);
        assert_eq!(asked.is_err(), plain.runs_through_batch(), "{lost}");
    }
}

#[test]
fn a_level_the_model_lacks_and_a_rule_pi_cannot_hold_are_refused() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let cwd = dirs.folder("my project");
    let asked = |model: Option<&str>, effort: &str| {
        let composition = Composition {
            model: model.map(str::to_owned),
            effort: Some(EffortLevel::new(effort)),
            ..Composition::default()
        };
        launch_with(&fake, &dirs, &cwd, None, composition)
    };
    let launch = asked(Some("openai-codex/gpt-6-luna"), "xhigh").unwrap();
    assert_eq!(given(&launch, "--model"), ["openai-codex/gpt-6-luna"]);
    assert_eq!(given(&launch, "--thinking"), ["xhigh"]);
    let refused = asked(Some("ollama/demo-model:7b"), "high").unwrap_err();
    assert!(refused.to_string().contains("ollama/demo-model:7b"));
    // Pi may know a model it does not list.
    let unlisted = asked(Some("my-own/another:1b-q4"), "high").unwrap();
    assert_eq!(given(&unlisted, "--model"), ["my-own/another:1b-q4"]);
    assert!(asked(None, "ultra").is_err());

    let unheld = Composition {
        disallowed_tools: vec!["Bash(".into()],
        ..Composition::default()
    };
    assert!(launch_with(&fake, &dirs, &cwd, None, unheld).is_err());
    let backend = fake.backend();
    for (mode, held) in [
        (PermissionMode::Manual, true),
        (PermissionMode::DontAsk, true),
        (PermissionMode::BypassPermissions, true),
        (PermissionMode::Auto, false),
    ] {
        let rule = ToolRule::PermissionMode(mode);
        assert_eq!(backend.can_enforce(&rule), held, "{mode:?}");
    }
}

#[test]
fn a_folder_the_user_moved_is_pis_and_a_tests_one_wins() {
    let dirs = TestDirs::new();
    let (moved, sessions, tests) = (
        dirs.folder("moved pi"),
        dirs.folder("pi sessions"),
        dirs.folder("a tests pi"),
    );
    let settings = |vars: &[(&str, &Path)]| {
        PiSettings::from_env(&UserEnv {
            home: Some(dirs.home.clone()),
            vars: vars
                .iter()
                .map(|(name, value)| (OsString::from(name), value.as_os_str().to_owned()))
                .collect(),
        })
        .unwrap()
    };
    let pair = |name: &str, value: &Path| (OsString::from(name), value.as_os_str().to_owned());

    let plain = settings(&[]);
    assert_eq!(plain.agent_dir, dirs.home.join(".pi").join("agent"));
    assert!(plain.env.is_empty());

    let own = settings(&[(PI_AGENT_DIR, &moved), (PI_SESSION_DIR, &sessions)]);
    assert_eq!(own.agent_dir, moved);
    assert_eq!(
        own.env,
        [pair(PI_AGENT_DIR, &moved), pair(PI_SESSION_DIR, &sessions)]
    );

    let from_home = Path::new("~/pi of mine");
    let short = settings(&[(PI_AGENT_DIR, from_home)]);
    assert_eq!(short.agent_dir, dirs.home.join("pi of mine"));
    assert_eq!(short.env, [pair(PI_AGENT_DIR, from_home)]);

    let test = settings(&[(PI_AGENT_DIR, &moved), (AGENT_DIR_ENV, &tests)]);
    assert_eq!(test.agent_dir, tests);
    assert_eq!(test.env, PiSettings::moved_to(&tests));
}

#[tokio::test]
async fn a_changed_file_of_pis_has_its_models_read_again_and_nothing_else_does() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let backend = fake.backend();
    let lists = || {
        let asked = fake.asked();
        asked.iter().filter(|line| line.contains("--list")).count()
    };
    let listed = async |name: &str| {
        let is = |model: &String| model == name;
        let check = || backend.models().iter().any(is).then_some(());
        eventually(&format!("{name} to be listed"), check).await;
    };
    fake.list_models(&[("ollama", "one", false)]);
    listed("ollama/one").await;
    assert_eq!(backend.models(), ["ollama/one"]);
    assert_eq!(lists(), 1, "asked once while nothing changed");

    // A provider signed in to, in a file that is never opened.
    fake.list_models(&[("ollama", "one", false), ("openai-codex", "two", true)]);
    fake.write("auth.json", "not for Floti to read");
    listed("openai-codex/two").await;

    fake.write(
        "models-store.json",
        r#"{ "openai-codex": { "models": [ { "id": "two", "thinkingLevelMap": { "off": null } } ] } }"#,
    );
    fake.write("settings.json", r#"{ "enabledModels": ["two"] }"#);
    let levels: Vec<String> = backend
        .efforts_of("openai-codex/two")
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(levels, ["minimal", "low", "medium", "high"]);
    // As a client's picker is told of them.
    let told = backend.capabilities();
    assert_eq!(told.favorite_models, ["openai-codex/two"]);
    let provider = |model: &str| told.model_providers.get(model).map(String::as_str);
    assert_eq!(provider("ollama/one"), Some("ollama"));
    assert_eq!(provider("openai-codex/two"), Some("openai-codex"));
}

#[test]
fn pi_is_signed_in_with_a_model_or_a_provider_and_unknown_with_neither_or_no_list() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    assert_eq!(fake.backend().signed_in().signed_in, Knowable::Known(true));
    fake.sign_out();
    let nothing = fake.backend().signed_in();
    assert_eq!(nothing.signed_in, Knowable::Unknown);
    assert!(nothing.signal.contains("no provider"), "{}", nothing.signal);
    // Ready, with no model in the list.
    fake.sign_in_to(&["google"]);
    assert_eq!(fake.backend().signed_in().signed_in, Knowable::Known(true));

    fake.hang_on_models();
    let mut settings = fake.settings();
    settings.ask_within = Duration::from_secs(1);
    let backend = PiBackend::new(settings);
    assert_eq!(backend.signed_in().signed_in, Knowable::Unknown);
    // With no list, every level is offered and Pi decides.
    assert_eq!(backend.efforts(), models::every_level());
}

#[test]
fn its_version_is_told_from_its_tested_range_and_it_is_found_on_the_path() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let mut settings = fake.settings();
    settings.program = "pi".into();
    let bin = fake.program().parent().unwrap().to_path_buf();
    settings.path = Some(std::env::join_paths([dirs.folder("nothing here"), bin]).unwrap());
    let backend = PiBackend::new(settings);
    let found: Option<PathBuf> = backend.discovered();
    assert_eq!(
        found.map(|path| std::fs::canonicalize(path).unwrap()),
        Some(std::fs::canonicalize(fake.program()).unwrap())
    );
    for (version, tested) in [
        ("1.10.3", false),
        ("1.11.0", true),
        ("1.12.0", true),
        ("1.13.0", false),
    ] {
        fake.report_version(version);
        // Another backend, as one keeps the version of a file that is as it was.
        let said = fake.backend().version(None).unwrap();
        let read = Version::find_in(&said).unwrap();
        assert_eq!(said, version);
        let range = TESTED_VERSIONS;
        assert_eq!(range.min <= read && read < range.below, tested, "{version}");
    }
}

/// Providers take letters, digits, `_`, `.` and `-` in a parameter's name. Pi
/// keeps a tool with any other from its model.
#[test]
fn a_compact_that_came_to_nothing_is_a_rest_and_any_other_error_stays_one() {
    let dirs = TestDirs::new();
    let pi = FakePi::install(&dirs).backend();
    let reported = |state, message: &str| ReportedStatus {
        report: StatusReport {
            state,
            kind: None,
            progress: None,
            id: String::new(),
            app: "pi".into(),
            title: String::new(),
            message: message.into(),
        },
        since_ms: 7,
    };
    for why in [
        "Nothing to compact (session too small)",
        "Already compacted",
        "fetch failed",
    ] {
        let failed = reported(ReportState::Error, &format!("Compaction failed: {why}"));
        let read = pi.read_status_report(failed, None);
        assert_eq!(read, reported(ReportState::Idle, ""), "{why}");
    }
    for other in [
        reported(ReportState::Error, "Auto-compaction failed: fetch failed"),
        reported(ReportState::Error, "401 Unauthorized"),
        reported(ReportState::Working, "Compacting context"),
        reported(ReportState::Done, "Compaction failed: a session's name"),
    ] {
        assert_eq!(pi.read_status_report(other.clone(), None), other);
    }
}

#[test]
fn pi_keeps_a_long_call_open_and_its_parents_are_told_a_wait_holds_up_the_turn() {
    let dirs = TestDirs::new();
    let pi = FakePi::install(&dirs).backend();
    let support = pi.tool_support();
    assert!(support.keeps_long_calls && support.mcp_tools);
    assert!(!support.backgrounds_long_calls && !support.background_command_wakes);
    assert_eq!(
        pi.waiting_guidance(),
        crate::agent::guidance::HOLDS_THE_TURN
    );
}

#[test]
fn what_floti_adds_to_a_plain_session_is_within_its_budget() {
    let dirs = TestDirs::new();
    let session = first_message::plain_session();
    let text = FakePi::install(&dirs)
        .backend()
        .floti_instructions(&session)
        .expect("Floti's sections");
    // 1,000 tokens, of which 210 are Pi's own words for these: its search tool,
    // and what it writes round the servers and the skill. The rest have 4.3
    // characters. Beside the sections Pi shows a line for each server, the skill, and
    // the tools the extension registers to be given whole from the start.
    let servers = first_message::servers(|name, line| format!("- {name}: {line}"));
    let told = extension::families_env(&session.agent_tools);
    let families: Value = serde_json::from_str(told[0].1.to_str().unwrap()).unwrap();
    let direct: String = families
        .as_object()
        .unwrap()
        .iter()
        .flat_map(|(family, given)| {
            given["direct"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |tool| (family, tool))
        })
        .map(|(family, tool)| first_message::definition(family, tool.as_str().unwrap()))
        .collect();
    assert!(!direct.is_empty(), "{families}");
    first_message::within(3_440, &[&text, &servers, &direct, &first_message::skill()]);
}

#[test]
fn every_parameter_of_flotis_tools_has_a_name_pi_declares() {
    fn check(tool: &str, schema: &Value) {
        match schema {
            Value::Array(all) => all.iter().for_each(|one| check(tool, one)),
            Value::Object(fields) => {
                if let Some(Value::Object(properties)) = fields.get("properties") {
                    for name in properties.keys() {
                        let taken = |c: char| c.is_ascii_alphanumeric() || "_.-".contains(c);
                        assert!(
                            !name.is_empty() && name.chars().all(taken),
                            "{tool} has a parameter named {name}"
                        );
                    }
                }
                fields.values().for_each(|one| check(tool, one));
            }
            _ => {}
        }
    }
    for table in [
        include_str!("../../server/artifact_tools.json"),
        include_str!("../../server/browser_tools.json"),
        include_str!("../../server/desktop_tools.json"),
        include_str!("../../server/floti_agents.json"),
        include_str!("../../server/session_tools.json"),
    ] {
        let table: Value = serde_json::from_str(table).unwrap();
        let tools = table["tools"].as_array().expect("a family's tools");
        assert!(!tools.is_empty());
        for tool in tools {
            assert!(tool["inputSchema"].is_object());
            check(tool["name"].as_str().unwrap(), &tool["inputSchema"]);
        }
    }
}

#[test]
fn a_conversation_is_reopened_from_its_file_and_begins_again_by_its_id_where_there_is_none() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let cwd = dirs.folder("my project");
    const ID: &str = "0b1d2e3f-0000-4000-8000-000000000001";
    let resume = || {
        let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
        let backend = fake.backend();
        backend
            .resumer()
            .unwrap()
            .resume(
                &ResumeRequest {
                    conversation_id: ID.to_owned(),
                    folder: cwd.clone(),
                    prompt: Some("carry on".to_owned()),
                    composition: Composition {
                        pi: PiOptions {
                            extensions: vec!["npm:pi-notes".to_owned()],
                            tools: vec!["-bash".to_owned(), "+grep".to_owned()],
                            models: vec!["ollama/*".to_owned()],
                        },
                        ..Composition::default()
                    },
                },
                &folder,
            )
            .unwrap()
    };
    let launch = resume();
    assert_eq!(given(&launch, "--session-id"), [ID]);
    assert!(given(&launch, "--session").is_empty());
    assert_eq!(launch.warnings.len(), 1, "{:?}", launch.warnings);

    let file = fake
        .agent_dir()
        .join("sessions")
        .join("--w--")
        .join(format!("2026-12-26T10-00-00-000Z_{ID}.jsonl"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "{}\n").unwrap();
    let launch = resume();
    assert_eq!(given(&launch, "--session"), [file.to_string_lossy()]);
    assert!(given(&launch, "--session-id").is_empty());
    // With what the first launch had: the options, and Floti's own last.
    let extensions = given(&launch, "-e");
    assert_eq!(extensions.len(), 2);
    assert_eq!(extensions[0], "npm:pi-notes");
    assert!(extensions[1].ends_with("floti.ts"));
    assert_eq!(given(&launch, "--tools"), ["-bash,+grep"]);
    assert_eq!(given(&launch, "--models"), ["ollama/*"]);
    assert_eq!(launch.spec.conversation_id.as_deref(), Some(ID));
    assert_eq!(launch.spec.cwd, cwd);
    assert_eq!(launch.spec.args.last().unwrap(), "carry on");
    assert!(launch.warnings.is_empty(), "{:?}", launch.warnings);
}

#[test]
fn enter_during_a_turn_steers_it() {
    let dirs = TestDirs::new();
    let input = FakePi::install(&dirs).backend().input().unwrap();
    let keys = input.during_turn.expect("it takes a text then");
    assert_eq!((keys.enter, keys.read_now), (b"\r".to_vec(), None));
}

#[test]
fn a_launch_tells_pi_of_the_local_models_and_keeps_the_key_in_its_own_variable() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let cwd = dirs.folder("a project");
    let model = |id: &str, thinking: Thinking| LocalModelGiven {
        id: id.into(),
        name: format!("Model {id}"),
        context: 20_000,
        pictures: id == "one",
        thinking,
        responses: true,
    };
    let (switch, levels) = (
        Thinking {
            switch: true,
            levels: true,
            by_effort: false,
        },
        Thinking {
            switch: false,
            levels: true,
            by_effort: false,
        },
    );
    let composition = |on: Option<LocalModelGiven>, effort: Option<&str>| Composition {
        model: on.as_ref().map(|on| format!("local/{}", on.id)),
        effort: effort.map(EffortLevel::new),
        local_models: Some(DirectAccess {
            url: "http://127.0.0.1:9/local".into(),
            token: "a-key".into(),
        }),
        local_model: on,
        ..Composition::default()
    };
    let launch = |composition| launch_with(&fake, &dirs, &cwd, None, composition).unwrap();
    let on_one = launch(composition(Some(model("one", switch)), Some("max")));
    assert_eq!(given(&on_one, "--model"), ["floti-local/one"]);
    assert_eq!(given(&on_one, "--thinking"), ["medium"]);
    let holding: Vec<_> = on_one
        .spec
        .env
        .iter()
        .filter(|(_, value)| value.to_string_lossy().contains("a-key"))
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .collect();
    assert_eq!(holding, [LOCAL_KEY_ENV]);
    let told: serde_json::Value =
        serde_json::from_str(&env_of(&on_one, extension::LOCAL_ENV).unwrap()).unwrap();
    assert_eq!(
        told,
        serde_json::json!({
            "url": "http://127.0.0.1:9/local/v1",
            "model": {
                "id": "one", "name": "Model one", "context": 20_000, "pictures": true,
                "thinking": { "switch": true, "levels": true, "byEffort": false },
            },
        })
    );

    let on_two = launch(composition(Some(model("two", levels)), Some("max")));
    assert_eq!(given(&on_two, "--thinking"), ["high"]);
    let by_effort = Thinking {
        by_effort: true,
        ..switch
    };
    let on_a_server = launch(composition(Some(model("s/a", by_effort)), Some("max")));
    assert_eq!(given(&on_a_server, "--model"), ["floti-local/s/a"]);
    assert_eq!(given(&on_a_server, "--thinking"), ["high"]);
    let on_three = launch(composition(
        Some(model("three", Thinking::default())),
        Some("high"),
    ));
    assert!(given(&on_three, "--thinking").is_empty());

    // Pi's own model, with the way to these; one Pi has by such a name is its own.
    let own = launch(Composition {
        model: Some("local/one".into()),
        ..composition(None, None)
    });
    assert_eq!(given(&own, "--model"), ["local/one"]);
    let told = env_of(&own, extension::LOCAL_ENV).unwrap();
    assert!(told.contains("\"model\":null"), "{told}");
    let none = launch(Composition {
        local_models: None,
        ..composition(None, None)
    });
    assert_eq!(env_of(&none, LOCAL_KEY_ENV), None);
}
