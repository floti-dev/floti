//! Antigravity's models, effort levels, sign-in and readiness, asked of the
//! fake agy (`test/fake-agents/antigravity.mjs`) as the host asks the real
//! one.

use std::ffi::OsString;
use std::time::Duration;

use floti_protocol::Knowable;
use floti_protocol::channels::sessions::EffortLevel;

use super::*;
use crate::agent::availability::{Availability, availability};
use crate::agent::{Composition, LaunchRequest};
use crate::agent::{first_message, guidance};
use crate::testkit::{FakeAntigravity, PATIENCE, TestDirs};

fn levels(words: &[&str]) -> Vec<EffortLevel> {
    words.iter().copied().map(EffortLevel::new).collect()
}

/// `backend` once its first catalog read has settled.
fn read(backend: AntigravityBackend) -> AntigravityBackend {
    backend.read_choices_ahead();
    backend.choices_read_within(PATIENCE);
    backend
}

/// Polls `check` until it answers, within the shared patience.
fn polled<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what} within the patience"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn launch_with(
    backend: &AntigravityBackend,
    dirs: &TestDirs,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<Launch> {
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    backend.launch(
        &LaunchRequest {
            folder: dirs.folder("my app"),
            name: "a session".into(),
            prompt: None,
            composition: Composition {
                model: model.map(str::to_owned),
                effort: effort.map(EffortLevel::new),
                ..Composition::default()
            },
        },
        &folder,
    )
}

fn args(launch: &Launch) -> Vec<String> {
    launch
        .spec
        .args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn its_base_models_and_each_ones_levels_come_from_agy_models() {
    let dirs = TestDirs::new();
    let agy = FakeAntigravity::install(&dirs);
    let backend = read(agy.backend());
    assert_eq!(
        backend.models(),
        [
            "gemini-4-neon",
            "gemini-4-carbon",
            "gemini-4-hydrogen",
            "gemini-pro-orchestrator",
            "gemini-pro-orchestrator-neon",
            "claude-opus-5-5",
            "claude-sonnet-5-5"
        ]
    );
    assert_eq!(
        backend.efforts(),
        levels(&["low", "medium", "high", "xhigh"])
    );
    assert_eq!(
        backend.efforts_of("gemini-4-carbon"),
        levels(&["low", "medium", "high"])
    );
    assert!(backend.efforts_of("gemini-pro-orchestrator").is_empty());
    let descriptor = backend.capabilities();
    assert_eq!(descriptor.models, backend.models());
    assert!(agy.asked().contains(&"models".to_owned()));
}

#[test]
fn a_model_and_an_effort_reach_agy_and_an_effort_the_model_lacks_is_refused_by_name() {
    let dirs = TestDirs::new();
    let agy = FakeAntigravity::install(&dirs);
    let backend = read(agy.backend());
    let launch = launch_with(&backend, &dirs, Some("gemini-4-carbon"), Some("high")).unwrap();
    let args = args(&launch);
    let at = args
        .iter()
        .position(|arg| arg == "--model")
        .expect("--model");
    assert_eq!(
        args[at..at + 4],
        ["--model", "gemini-4-carbon", "--effort", "high"]
    );

    let refused = launch_with(&backend, &dirs, Some("gemini-4-carbon"), Some("xhigh"))
        .expect_err("an effort the model lacks");
    let said = refused.to_string();
    assert!(
        said.contains("gemini-4-carbon") && said.contains("xhigh"),
        "{said}"
    );
    let none = launch_with(
        &backend,
        &dirs,
        Some("gemini-pro-orchestrator"),
        Some("low"),
    )
    .expect_err("a model with no effort");
    assert!(none.to_string().contains("takes none"), "{none}");
    // An effort with no model is judged against every model's levels.
    assert!(launch_with(&backend, &dirs, None, Some("xhigh")).is_ok());
    assert!(launch_with(&backend, &dirs, None, Some("max")).is_err());
}

#[test]
fn offline_there_is_no_catalog_and_the_levels_are_left_to_agy() {
    let dirs = TestDirs::new();
    let agy = FakeAntigravity::install(&dirs);
    agy.go_offline();
    let backend = read(agy.backend());
    assert_eq!(backend.catalog(), None);
    assert!(backend.models().is_empty());
    assert_eq!(backend.efforts(), EffortLevel::ladder());
}

/// An agy a loaded machine had not started by the bound never hung, so it is
/// asked again with twice the time until one has.
#[test]
fn a_catalog_agy_never_answers_is_given_up_at_the_bound_with_its_whole_tree_ended() {
    use crate::platform::process_tree::{Native, ProcessTree};

    let dirs = TestDirs::new();
    let agy = FakeAntigravity::install(&dirs);
    agy.hang_on_catalog();
    let mut within = Duration::from_secs(1);
    let pids = polled("a read that hung before its bound", || {
        let backend = AntigravityBackend::new(AntigravitySettings {
            ask_within: within,
            ..agy.settings()
        });
        within *= 2;
        // The descriptor is made at once, with no model yet.
        assert!(backend.capabilities().models.is_empty());
        assert_eq!(backend.catalog(), None);
        agy.hung_pids()
    });
    polled("the hung read's tree ended", || {
        pids.iter()
            .all(|pid| Native.is_alive(*pid) == Knowable::Known(false))
            .then_some(())
    });
}

#[test]
fn its_catalog_and_version_are_read_again_once_agy_updates_itself_and_not_before() {
    let dirs = TestDirs::new();
    let agy = FakeAntigravity::install(&dirs);
    // agy, as the file a launch runs: a script of the test's own that runs
    // the fake, which an update rewrites in place.
    let program = dirs.folder("agy bin").join("agy.mjs");
    let fake = url_of(&crate::testkit::antigravity_script());
    let write = |version: &str| {
        std::fs::write(&program, format!("await import({fake:?})\n// {version}\n")).unwrap();
    };
    write("1.6.0");
    let backend = AntigravityBackend::new(AntigravitySettings {
        leading_args: vec![program.clone().into_os_string()],
        ..agy.settings()
    });
    agy.list_models(&["gemini-4-neon-low", "gemini-4-neon-high"]);
    let backend = read(backend);
    assert_eq!(backend.models(), ["gemini-4-neon"]);
    assert!(matches!(backend.version_check(), VersionCheck::Tested(_)));

    // The file is unchanged: nothing is asked again, whatever agy would say.
    agy.report_version("1.6.3");
    agy.list_models(&["gemini-5-low"]);
    let asked = agy.asked().len();
    assert_eq!(backend.models(), ["gemini-4-neon"]);
    assert_eq!(backend.version_check().version(), Some(Version(1, 6, 0)));
    assert_eq!(agy.asked().len(), asked, "nothing run while unchanged");

    // `agy update` rewrites it: the new version's catalog is read.
    write("1.6.3 updated in place");
    let models = polled("the updated catalog", || {
        backend.read_choices_ahead();
        backend.choices_read_within(PATIENCE);
        let models = backend.models();
        (models == ["gemini-5"]).then_some(models)
    });
    assert_eq!(models, ["gemini-5"]);
    assert_eq!(backend.version_check().version(), Some(Version(1, 6, 3)));
}

/// `path` as a `file:` URL, for an `import`.
fn url_of(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    if text.starts_with('/') {
        format!("file://{text}")
    } else {
        format!("file:///{text}")
    }
}

#[test]
fn sign_in_is_what_agy_login_status_says_and_the_account_is_never_kept() {
    let dirs = TestDirs::new();
    let agy = FakeAntigravity::install(&dirs);
    let backend = agy.backend();
    let yes = backend.signed_in();
    assert_eq!(yes.signed_in, Knowable::Known(true));
    assert!(!yes.signal.contains("example.com"), "{}", yes.signal);
    assert_eq!(availability(&backend, None).state, Availability::Ready);

    agy.sign_out();
    let found = availability(&backend, None);
    assert_eq!(found.state, Availability::SignedOut);
    assert_eq!(
        found.reason("Antigravity").as_deref(),
        Some("Antigravity is not signed in on this host (run agy login there to sign in)")
    );

    // Offline, agy cannot verify its saved credentials: Unknown, not out.
    agy.go_offline();
    assert_eq!(backend.signed_in().signed_in, Knowable::Unknown);
    assert_eq!(availability(&backend, None).state, Availability::Unknown);
    assert!(agy.asked().iter().all(|asked| asked == "login --status"));
}

#[test]
fn without_its_onboarding_it_is_not_set_up_and_its_sign_in_is_not_asked() {
    let dirs = TestDirs::new();
    let agy = FakeAntigravity::install(&dirs);
    agy.forget_onboarding();
    let backend = agy.backend();
    let found = availability(&backend, None);
    assert_eq!(found.state, Availability::NotSetUp);
    assert!(!found.state.runnable());
    assert_eq!(
        found.reason("Antigravity").as_deref(),
        Some("Antigravity is not set up on this host (run agy once there)")
    );
    assert!(agy.asked().is_empty(), "{:?}", agy.asked());

    agy.finish_onboarding();
    assert_eq!(availability(&backend, None).state, Availability::Ready);
}

#[test]
fn its_children_are_told_a_wait_answers_at_once_since_agy_holds_a_long_call_in_its_turn() {
    // agy 1.6.0 held a 90 s MCP call in its turn to the end, with nothing
    // sent while it waited: it moves no call to the background, so a wait
    // that held would hold up its turn.
    let dirs = TestDirs::new();
    let backend = FakeAntigravity::install(&dirs).backend();
    let support = backend.tool_support();
    assert!(!support.backgrounds_long_calls);
    assert!(!support.mcp_tasks);
    assert_eq!(backend.waiting_guidance(), guidance::ANSWERS_AT_ONCE);
    assert!(backend.hook().is_some_and(HookBinding::runs_auto_run_first));
}

#[test]
fn choice_args_name_the_model_and_effort_each_where_given() {
    let words = |args: Vec<OsString>| -> Vec<String> {
        args.iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    };
    assert!(choice_args(None, None).is_empty());
    assert_eq!(
        words(choice_args(Some(" gemini-4-neon "), None)),
        ["--model", "gemini-4-neon"]
    );
    assert_eq!(
        words(choice_args(None, Some(&EffortLevel::new("low")))),
        ["--effort", "low"]
    );
}

#[test]
fn setup_lists_it_with_its_version_and_outside_the_range_a_launch_starts_with_no_version_warning() {
    let dirs = TestDirs::new();
    let agy = FakeAntigravity::install(&dirs);
    let status = crate::workspace::setup::backend_status(&agy.backend(), None).expect("a status");
    assert!(status.installed);
    assert_eq!(status.semver.as_deref(), Some("1.6.0"));
    assert!(status.tested);
    assert_eq!(status.signed_in, Knowable::Known(true));
    assert_eq!(status.error, None);

    agy.report_version("1.7.2");
    let backend = agy.backend();
    let status = crate::workspace::setup::backend_status(&backend, None).expect("a status");
    assert_eq!(status.semver.as_deref(), Some("1.7.2"));
    assert!(!status.tested);
    let launch = launch_with(&backend, &dirs, None, None).expect("it still launches");
    assert!(
        !launch
            .warnings
            .iter()
            .any(|warning| warning.contains("1.7.2")),
        "{:?}",
        launch.warnings
    );

    agy.forget_onboarding();
    let status = crate::workspace::setup::backend_status(&agy.backend(), None).expect("a status");
    assert_eq!(
        status.error.as_deref(),
        Some("Antigravity is not set up yet: run agy once in a terminal there.")
    );
}

#[test]
fn its_instructions_name_no_floti_command_and_say_how_agy_calls_the_tools() {
    let dirs = TestDirs::new();
    let backend = FakeAntigravity::install(&dirs).backend();
    let text = backend
        .floti_instructions(&first_message::plain_session())
        .expect("Floti's sections");
    assert!(!text.contains("`floti "), "{text}");
    assert!(
        text.contains("Here a tool is called through call_mcp_tool: ServerName its server, ToolName its name, Arguments its own. The servers:"),
        "{text}"
    );
    // It shows the names of the servers alone, so each is said to be for
    // something.
    for server in first_message::plain_session().agent_tools {
        let line = format!("- `{}`: {}\n", server.name, server.description);
        assert!(text.contains(&line), "{line} in {text}");
    }
    // 1,000 tokens of 4.2 characters. Beside the sections it lists each server's folder with the names of its tools,
    // and the skill.
    let listed = [
        first_message::servers(|name, _| format!("~/.gemini/antigravity-cli/mcp/{name}")),
        first_message::tools(|_, tool| format!("{tool},")),
    ]
    .concat();
    first_message::within(4_200, &[&text, &listed, &first_message::skill()]);
}
