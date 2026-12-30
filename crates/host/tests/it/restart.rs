//! `floti restart`, on a real host with a real session keeper: a copy of the
//! built floti, installed on its own under the test's folders
//! ([`super::update::HostWorld`]).
//!
//! The variables a session has are taken from every command here, so that a
//! test run from a session of the Floti in use says nothing of that one, and
//! the desktop app is looked for only in the folder `FLOTI_DESKTOP_DIR`
//! names. What the command decides is tested in `src/restart/tests.rs`.

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use floti_host::agent_cli::TOKEN_VAR;
use floti_host::keeper::TEST_KEEPER_LINK_VERSION;
use floti_host::platform::installs::{DESKTOP_DIR_VAR, FakeDesktop, Installs, Native};
use floti_host::platform::process_table::{self, ProcessTable};
use floti_host::platform::process_tree::{Ending, Native as NativeTree, ProcessTree};
use floti_host::platform::startup::LOGIN_TEST_VAR;
use floti_host::restart::{APART, OF};
use floti_host::session::{LAUNCH_DIR_ENV, SESSION_ENV};
use floti_host::testkit::{PATIENCE, TestClient, record_test_host, run_floti};
use floti_host::update::run_file::RunLock;
use floti_host::version::FLOTI_VERSION;
use floti_protocol::channel::{EventChannel, from_payload};
use floti_protocol::channels::agent_desktop::{AgentDesktopCalls, AgentDesktopToolCall};
use floti_protocol::channels::common::{PermissionMode, SessionStatus};
use floti_protocol::channels::sessions::{
    PlainTerminal, PtermList, PtermOpen, PtermOpenRequest, SessionList, SessionRestorable,
    SessionStart, StartSessionRequest,
};
use floti_protocol::channels::update::{UpdateState, UpdateStatus};
use floti_protocol::{BackendId, KEEPER_LINK_VERSION, Knowable, Message};
use serde_json::{Value, json};

use crate::common::paths::resolved;

use super::update::{Ends, HostWorld, alive, until};

/// The host is one of the test's own, whatever session the test runs in, and
/// the desktop app is the one in `apps`.
fn of_the_test(command: &mut Command, apps: &Path) {
    command.env(DESKTOP_DIR_VAR, apps);
    for name in [SESSION_ENV, LAUNCH_DIR_ENV, TOKEN_VAR] {
        command.env_remove(name);
    }
}

/// `floti restart <args>` for the host on `world`'s folders.
fn restart(world: &HostWorld, apps: &Path, args: &[&str]) -> Command {
    let mut command = world.dirs.floti_command(&world.standalone);
    command
        .arg("restart")
        .args(args)
        .current_dir(world.dirs.root())
        .env("LOCALAPPDATA", &world.local_app_data)
        .env(LOGIN_TEST_VAR, "plain");
    of_the_test(&mut command, apps);
    command
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// The fake desktop app that `floti restart` opens: ended with the test.
struct Opened(PathBuf);

impl Opened {
    fn pids(&self) -> Vec<u32> {
        let env = floti_host::platform::folders::UserEnv {
            home: None,
            vars: [(DESKTOP_DIR_VAR.into(), self.0.clone().into_os_string())]
                .into_iter()
                .collect(),
        };
        let Some(app) = Native.desktop(&env) else {
            return Vec::new();
        };
        process_table::Native
            .processes()
            .unwrap_or_default()
            .iter()
            .filter(|row| Native.is_desktop_process(&app, row))
            .map(|row| row.pid)
            .collect()
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        for pid in self.pids() {
            let _ = NativeTree.end_tree(pid, Ending::Forced);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_keeps_the_session_and_the_terminal_and_opens_the_desktop_again() {
    let mut world = HostWorld::new();
    // The floti the desktop app carries, as with only the app installed: one
    // that floti update does not replace.
    let carried = world
        .dirs
        .folder("the app's floti")
        .join(world.standalone.file_name().unwrap());
    std::fs::rename(&world.standalone, &carried).unwrap();
    world.standalone = carried;
    // As the program opened from there is listed.
    let apps = resolved(&world.dirs.folder("apps dir"));
    Native.fake_install(&apps, "1.0.0");
    let program = Native.fake_program(&apps);
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_floti-fake-gui"), &program).expect("put the fake app there");
    let opened = Opened(apps.clone());
    let app = Command::new(&program)
        .current_dir(world.dirs.root())
        .spawn()
        .expect("run the fake app");
    let app = Ends(app);

    world.start_host_with(|command| of_the_test(command, &apps));
    let mut client = world.client().await;
    let folder = world.dirs.folder("a project");
    let (session, pid) = world.session(&mut client, &folder).await;
    let keeper = world.keeper_pid();
    let terminal_folder = world.dirs.folder("a terminal");
    let terminal = client
        .request::<PtermOpen>(&PtermOpenRequest {
            path: terminal_folder.to_string_lossy().into_owned(),
            cols: 80,
            rows: 24,
            shell: Some(world.agent.exe().to_string_lossy().into_owned()),
            separate: false,
        })
        .await
        .unwrap();
    assert_eq!(terminal.problem, None, "{terminal:?}");
    let mut terminal_pid = None;
    until("the terminal's program ran", PATIENCE, || {
        terminal_pid = world
            .agent
            .records()
            .into_iter()
            .find(|record| Path::new(&record.cwd).file_name() == terminal_folder.file_name())
            .map(|record| record.pid);
        terminal_pid.is_some()
    })
    .await;
    let terminal_pid = terminal_pid.unwrap();

    // What the app opened again gets of a session's variables.
    let told = program.with_extension("env");
    std::fs::write(&told, "not opened yet").unwrap();
    let mut command = restart(&world, &apps, &[]);
    command.env(TOKEN_VAR, "a session's");
    let restarting = tokio::spawn(run_floti(command));
    // The desktop app quits when its host tells it to, as for an update.
    client
        .state_on::<UpdateState>(
            1,
            UpdateStatus::NAME,
            "the restart waiting for the app",
            |state| {
                state
                    .installing
                    .as_ref()
                    .is_some_and(|installing| installing.waiting_for_app)
            },
        )
        .await;
    drop(app);
    let output = restarting.await.expect("floti restart ran");
    let said = said(&output);
    assert!(output.status.success(), "{said}");
    assert!(
        said.contains(&format!(
            "Floti restarted. Version {FLOTI_VERSION} is running."
        )),
        "{said}"
    );
    assert!(said.contains("Opening Floti desktop again."), "{said}");
    // Not where this computer would not open the fake bundle.
    if !said.contains("could not be opened") {
        until("the desktop app is open again", PATIENCE, || {
            !opened.pids().is_empty()
        })
        .await;
        until("it was given no session's variables", PATIENCE, || {
            std::fs::read_to_string(&told).is_ok_and(|names| names.is_empty())
        })
        .await;
    }

    assert!(alive(pid) && alive(terminal_pid) && alive(keeper));
    drop(client);
    let mut client = world.client().await;
    let listed = client.request::<SessionList>(&()).await.unwrap();
    assert_eq!(
        listed.iter().map(|s| (s.id, s.status)).collect::<Vec<_>>(),
        [(session, SessionStatus::Running)]
    );
    let terminals = client
        .state_on::<Vec<PlainTerminal>>(3, PtermList::NAME, "the terminal", |open| !open.is_empty())
        .await;
    assert_eq!(
        terminals.iter().map(|t| t.id).collect::<Vec<_>>(),
        [terminal.id]
    );
    client.attach(2, session).await;
    client.type_into(2, b"after\r").await;
    client
        .read_stream_until(2, |bytes| {
            String::from_utf8_lossy(bytes).contains("echo: after")
        })
        .await;
    world.stop(client).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_host_running_a_restart_starts_one() {
    let mut world = HostWorld::new();
    record_test_host(&world.endpoint, &world.dirs.data);
    let apps = world.dirs.folder("no apps");
    let output = run_floti(restart(&world, &apps, &[])).await;
    let said = said(&output);
    assert!(output.status.success(), "{said}");
    assert!(
        said.contains("No Floti host was running, so one was started"),
        "{said}"
    );
    let client = world.client().await;
    world.stop(client).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn where_the_keeper_cannot_be_taken_back_a_script_is_given_the_names_and_goes_on_by_the_option()
 {
    let mut world = HostWorld::new();
    let apps = world.dirs.folder("no apps");
    let marker = world.dirs.data.join(TEST_KEEPER_LINK_VERSION);
    std::fs::write(&marker, (KEEPER_LINK_VERSION + 1).to_string()).unwrap();
    world.start_host_with(|command| of_the_test(command, &apps));
    let mut client = world.client().await;
    let folder = world.dirs.folder("a project");
    let (session, pid) = world.session(&mut client, &folder).await;
    let keeper = world.keeper_pid();
    let name = client.request::<SessionList>(&()).await.unwrap()[0]
        .name
        .clone();
    std::fs::remove_file(&marker).unwrap();

    let output = run_floti(restart(&world, &apps, &[])).await;
    assert_eq!(output.status.code(), Some(4), "{}", said(&output));
    assert!(said(&output).contains(&name), "{}", said(&output));
    assert!(alive(pid) && alive(keeper));
    // The same host still answers.
    client.request::<SessionList>(&()).await.unwrap();

    let output = run_floti(restart(&world, &apps, &["--end-sessions"])).await;
    assert!(output.status.success(), "{}", said(&output));
    until("the keeper and its session ended", PATIENCE, || {
        !alive(pid) && !alive(keeper)
    })
    .await;
    let mut client = world.client().await;
    let offer = client
        .request::<SessionRestorable>(&())
        .await
        .unwrap()
        .expect("its session is offered back");
    assert_eq!(
        offer.sessions.iter().map(|s| s.id).collect::<Vec<_>>(),
        [session]
    );
    world.stop(client).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keeper_left_by_a_crash_that_cannot_be_taken_back_is_asked_about_before_a_host_starts() {
    let mut world = HostWorld::new();
    let apps = world.dirs.folder("no apps");
    let marker = world.dirs.data.join(TEST_KEEPER_LINK_VERSION);
    std::fs::write(&marker, (KEEPER_LINK_VERSION + 1).to_string()).unwrap();
    world.start_host_with(|command| of_the_test(command, &apps));
    let mut client = world.client().await;
    let folder = world.dirs.folder("a project");
    let (_, pid) = world.session(&mut client, &folder).await;
    let keeper = world.keeper_pid();
    let name = client.request::<SessionList>(&()).await.unwrap()[0]
        .name
        .clone();
    drop(client);
    world.crash();
    std::fs::remove_file(&marker).unwrap();

    let output = run_floti(restart(&world, &apps, &[])).await;
    assert_eq!(output.status.code(), Some(4), "{}", said(&output));
    assert!(said(&output).contains(&name), "{}", said(&output));
    assert!(alive(pid) && alive(keeper));

    let output = run_floti(restart(&world, &apps, &["--end-sessions"])).await;
    assert!(output.status.success(), "{}", said(&output));
    until("the keeper and its session ended", PATIENCE, || {
        !alive(pid) && !alive(keeper)
    })
    .await;
    let client = world.client().await;
    world.stop(client).await;
}

/// The subscription a window hears what an agent did on.
const CALLS: u64 = 41;

/// A window of the desktop app, which agents' calls reach.
async fn window(world: &HostWorld) -> TestClient {
    let mut window = TestClient::connect(
        &world.endpoint,
        &["terminal", "files", "pluginPages", "desktop"],
    )
    .await;
    window
        .subscribe_quietly(CALLS, AgentDesktopCalls::NAME)
        .await;
    // Messages are handled in order: the subscription is in once this is
    // answered.
    window.request::<SessionList>(&()).await.unwrap();
    window
}

/// Which session `window` is told restarted Floti.
async fn restarted_by(window: &mut TestClient) -> u64 {
    loop {
        match window.next(PATIENCE).await {
            Some(Message::Event(event)) if event.subscription == CALLS => {
                let call: AgentDesktopToolCall = from_payload(&event.payload).unwrap();
                assert_eq!(call.tool, "agent_did");
                let told: Value = from_payload(&call.arguments).unwrap();
                assert_eq!(told, json!({ "did": "restarted" }));
                return call.session;
            }
            Some(_) => {}
            None => panic!("no window was told who restarted Floti within {PATIENCE:?}"),
        }
    }
}

/// The one run the fake Codex has logged, once `done` holds of it.
async fn logged(world: &HostWorld, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let mut run = None;
    until(what, PATIENCE, || {
        run = world
            .dirs
            .floti_codex()
            .logs()
            .into_iter()
            .find(|log| done(log));
        run.is_some()
    })
    .await;
    run.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_restarts_floti_by_command_and_by_tool_and_its_session_and_tools_go_on() {
    let mut world = HostWorld::new();
    let apps = world.dirs.folder("no apps");
    world.start_host_with(|command| of_the_test(command, &apps));
    let mut first = window(&world).await;
    let folder = world.dirs.folder("a project");
    let session = first
        .request::<SessionStart>(&StartSessionRequest {
            cwd: folder.to_string_lossy().into_owned(),
            backend: Some(BackendId::new("codex")),
            permission_mode: Some(PermissionMode::BypassPermissions),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .expect("the agent starts")
        .id;
    let run = logged(&world, "the agent listens", |log| log["listening"] == true).await;
    let pid = &run["pid"];

    // By the command, from its shell.
    first.attach(2, session).await;
    first.type_into(2, b"/shell floti restart\r").await;
    let run = logged(&world, "the command ended", |log| {
        log["shell"][0]["code"].is_number()
    })
    .await;
    let shell = &run["shell"][0];
    assert_eq!(shell["code"], 0, "{shell}");
    assert!(
        shell["stdout"]
            .as_str()
            .is_some_and(|said| said.contains("Floti restarted.")),
        "{shell}"
    );
    drop(first);
    let mut second = window(&world).await;
    assert_eq!(restarted_by(&mut second).await, session);

    // By the tool, which is answered before the host goes.
    // One with no terminal attached says when that host is gone.
    let mut watching = world.client().await;
    second.attach(2, session).await;
    second
        .type_into(2, b"/mcp floti-desktop desktop_restart {}\r")
        .await;
    let run = logged(&world, "the tool answered", |log| {
        log["mcpCalls"][0]["isError"].is_boolean()
    })
    .await;
    let call = &run["mcpCalls"][0];
    assert_eq!(call["isError"], false, "{call}");
    assert!(
        call["text"]
            .as_str()
            .is_some_and(|said| said.starts_with("Floti is restarting.")),
        "{call}"
    );
    assert!(watching.wait_closed(PATIENCE).await, "the old host is gone");
    drop(second);
    let mut third = window(&world).await;
    assert_eq!(restarted_by(&mut third).await, session);
    // It looks for the new host now and then, and would wait for one that has
    // been stopped by its next look.
    until("the restart apart has seen the new host", PATIENCE, || {
        !world.running().iter().any(|(_, line)| line.contains(APART))
    })
    .await;

    // The same agent, with its tools as it was given them.
    third.attach(2, session).await;
    third
        .type_into(2, b"/mcp floti-sessions sessions_list {}\r")
        .await;
    let run = logged(&world, "its tools answer again", |log| {
        log["mcpCalls"][1]["isError"].is_boolean()
    })
    .await;
    assert_eq!(run["mcpCalls"][1]["isError"], false, "{run}");
    assert_eq!(&run["pid"], pid, "the agent ran on");
    world.stop(third).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_apart_ends_with_a_test_that_fails() {
    let world = HostWorld::new();
    let apps = world.dirs.folder("no apps");
    let data = world.dirs.data.clone();
    // What it waits for, and does not get.
    let lock = RunLock::take(&data, std::process::id(), "", &|_| Knowable::Known(true)).unwrap();
    let mut command = restart(&world, &apps, &[APART, OF]);
    let mut apart = Ends(command.arg(&data).spawn().expect("run floti restart"));
    until("the restart apart runs", PATIENCE, || {
        world.running().iter().any(|(_, line)| line.contains(APART))
    })
    .await;
    let failed = std::panic::catch_unwind(AssertUnwindSafe(move || {
        let _world = world;
        panic!("as a test fails, for this one to see what is left");
    }));
    assert!(failed.is_err());
    let ended = apart.0.try_wait().expect("poll the restart apart");
    assert!(ended.is_some(), "it still runs");
    drop(lock);
}
