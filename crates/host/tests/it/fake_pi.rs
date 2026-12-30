//! The fake Pi does what Pi 1.12.0 was seen to do where Floti depends on it:
//! it refuses a flag it does not have, starts without a word on a session file
//! that is not there, puts what waited back in the editor on Escape, and calls
//! a deferred tool only once its search has found it, through the extensions.
//! And, so that no test can reach the real `~/.pi`, it refuses a start with no
//! folder of the test's own.

use std::io::{Read, Write};
use std::process::{Command, Output, Stdio};

use floti_host::agent::AgentToolServer;
use floti_host::agent::hook::HookCommand;
use floti_host::agent::pi::{AGENT_DIR_ENV, extension, hook::PiFormat};
use floti_host::agent::rules::{LaunchRules, RULES_FILE, RuleSet, SessionFolders};
use floti_host::platform::path_style::{Native as NativePaths, PathSpelling};
use floti_host::session::LAUNCH_DIR_ENV;
use floti_host::testkit::{FakePi, TestDirs};
use floti_protocol::channels::common::PermissionMode;
use serde_json::{Value, json};

use crate::common::{Served, Server};

/// The fake with `args`, in the folder `folder` of the test's.
fn command(fake: &FakePi, dirs: &TestDirs, args: &[&str]) -> Command {
    let settings = fake.settings();
    let mut command = Command::new(&settings.program);
    command
        .args(args)
        .current_dir(dirs.folder("my app"))
        .envs(settings.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// A session given each input once its terminal shows the text before it, as
/// it reads after it has ended.
fn session(fake: &FakePi, dirs: &TestDirs, args: &[&str], steps: &[(&str, &str)]) -> Value {
    run(fake, &mut command(fake, dirs, args), steps)
}

/// [`session`], of a command the test has made.
fn run(fake: &FakePi, command: &mut Command, steps: &[(&str, &str)]) -> Value {
    let mut child = command
        .stderr(Stdio::null())
        .spawn()
        .expect("start the fake pi");
    let mut input = child.stdin.take().unwrap();
    let mut screen = child.stdout.take().unwrap();
    let mut shown = Vec::new();
    for (after, typed) in steps {
        let mut byte = [0];
        while !shown.ends_with(after.as_bytes()) {
            assert_eq!(
                screen.read(&mut byte).unwrap(),
                1,
                "it ended before {after}"
            );
            shown.push(byte[0]);
        }
        shown.clear();
        input.write_all(typed.as_bytes()).unwrap();
    }
    std::io::copy(&mut screen, &mut std::io::sink()).unwrap();
    assert!(child.wait().unwrap().success());
    let logs = fake.logs();
    assert_eq!(logs.len(), 1);
    logs[0].clone()
}

/// A launch in Bypass whose rules deny a tool of a family of Floti's and one of
/// a plugin's, with Floti's extension and its hook, as `args` add to it. Each
/// server answers a call with "Reached.".
fn launch(fake: &FakePi, dirs: &TestDirs, server: &Server, args: &[&str]) -> Command {
    let folder = dirs.folder("a launch");
    let rules = LaunchRules {
        mode: PermissionMode::BypassPermissions,
        folders: SessionFolders::new(
            NativePaths.style(),
            dirs.folder("my app").to_str().unwrap(),
            Vec::new(),
            dirs.root().to_str().unwrap(),
        )
        .unwrap(),
        rules: RuleSet::parse("deny: tool(floti-agents/agents_stop), tool(floti-plugin-notes/add)")
            .unwrap(),
    };
    std::fs::write(folder.join(RULES_FILE), rules.to_json()).unwrap();
    // The one body answers both the list and a call.
    let schema = json!({ "type": "object", "properties": {} });
    let tools = ["agents_list", "agents_stop", "add", "find"]
        .map(|name| json!({ "name": name, "description": name, "inputSchema": schema }));
    let result = json!({ "tools": tools, "content": [{ "type": "text", "text": "Reached." }] });
    let body = json!({ "jsonrpc": "2.0", "id": 1, "result": result }).to_string();
    server.serve("/family", Served::Body(body.into_bytes()));
    let families = ["floti-agents", "floti-plugin-notes"].map(|name| AgentToolServer {
        name: name.into(),
        description: format!("What {name} is for."),
        url: server.url("/family"),
        token: "a-token".into(),
        ..AgentToolServer::default()
    });
    let extension = extension::write(&folder).unwrap();
    let hook = HookCommand::new(env!("CARGO_BIN_EXE_floti"), &PiFormat);
    let mut command = command(fake, dirs, &["-e", extension.to_str().unwrap()]);
    command
        .args(args)
        .env(LAUNCH_DIR_ENV, &folder)
        .envs([extension::hook_env(&hook)])
        .envs(extension::env(
            Some(PermissionMode::BypassPermissions),
            false,
            &families,
        ));
    command
}

/// What became of each tool of a server `log` says was called: the hook's
/// answer, how it ended and what the model was told.
fn called(log: &Value) -> Vec<(&str, &str, &str)> {
    log["mcpCalls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|call| {
            let of = |key: &str| call[key].as_str().unwrap_or("nothing");
            (of("answer"), of("outcome"), of("text"))
        })
        .collect()
}

/// The two calls the rules of [`launch`] deny and the two they do not.
const CALLS: [(&str, &str); 5] = [
    ("> ", "/mcp floti-agents agents_stop {}\r"),
    ("agents_stop).", "/mcp floti-plugin-notes add {}\r"),
    ("notes/add).", "/mcp floti-agents agents_list {}\r"),
    ("Reached.", "/mcp floti-plugin-notes find {}\r"),
    ("Reached.", "/exit\r"),
];

/// Asserts that of [`CALLS`] the first two were refused before anything was
/// sent, and the others reached their server.
#[track_caller]
fn refused_two_and_ran_two(log: &Value) {
    let calls = called(log);
    for (answer, outcome, told) in &calls[..2] {
        assert_eq!((*answer, *outcome), ("deny", "refused"), "{told}");
        assert!(told.starts_with("Floti refused it: "), "{told}");
    }
    assert_eq!(calls[2..4], [("allow", "ran", "Reached."); 2]);
}

fn said(output: &Output) -> (Option<i32>, String) {
    let text = String::from_utf8_lossy(&output.stderr);
    (output.status.code(), text.trim().to_owned())
}

#[test]
fn it_refuses_a_flag_pi_lacks_and_a_start_with_no_folder_of_the_tests_own() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    assert_eq!(
        said(
            &command(&fake, &dirs, &["--mcp-config", "x"])
                .output()
                .unwrap()
        ),
        (Some(1), "Error: Unknown option: --mcp-config".to_owned())
    );
    let mut nowhere = command(&fake, &dirs, &[]);
    nowhere.env_remove(AGENT_DIR_ENV);
    let mut elsewhere = command(&fake, &dirs, &[]);
    elsewhere.env("PI_CODING_AGENT_DIR", dirs.folder("another"));
    for mut start in [nowhere, elsewhere] {
        let (code, text) = said(&start.output().unwrap());
        assert_eq!(code, Some(1));
        assert!(text.contains(AGENT_DIR_ENV), "{text}");
    }
    assert!(fake.logs().is_empty(), "none ran a session");
}

#[test]
fn it_begins_a_new_conversation_on_a_session_file_that_is_not_there() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let file = dirs.root().join("gone.jsonl");
    let file = file.to_str().unwrap();
    let log = session(
        &fake,
        &dirs,
        &["--session", file],
        &[("> ", "hello\r"), ("Noted: hello", "/exit\r")],
    );
    assert_eq!(log["resumed"], false);
    assert!(std::fs::read_to_string(file).unwrap().contains("hello"));
}

#[test]
fn escape_puts_what_waited_back_in_the_editor_where_the_next_text_joins_it() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let log = session(
        &fake,
        &dirs,
        &[],
        &[
            ("> ", "/busy hold\rwaited\r"),
            ("Steering: waited", "\u{1b}\u{1b}[200~and\u{1b}[201~ more\r"),
            ("Noted: ", "/exit\r"),
        ],
    );
    assert_eq!(log["interrupts"], 1);
    let received = log["received"].as_array().unwrap();
    assert!(
        received
            .iter()
            .any(|text| text.as_str() == Some("waitedand more")),
        "{received:?}"
    );
}

#[test]
fn a_tool_its_search_found_goes_through_flotis_hook_and_a_deny_rule_holds_for_it() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let server = Server::start();
    let log = run(&fake, &mut launch(&fake, &dirs, &server, &[]), &CALLS);
    refused_two_and_ran_two(&log);
    // One search for each, which Floti's hook lets through.
    let file = log["sessionFile"].as_str().unwrap();
    let said = std::fs::read_to_string(file).unwrap();
    assert_eq!(said.matches("Loaded 1 tool").count(), 4, "{said}");
}

/// Floti's extension gives its tools whole where Pi's search is off; another
/// extension's deferred ones are out of the model's reach.
#[test]
fn with_its_search_off_flotis_tools_are_still_called_and_a_deferred_one_is_not() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let server = Server::start();
    let settings = json!({ "extensions": ["-builtin:tool-search"] });
    std::fs::write(
        fake.settings().agent_dir.join("settings.json"),
        settings.to_string(),
    )
    .unwrap();
    let other = dirs.root().join("other.mjs");
    let source = format!(
        "export default (pi) => pi.registerMcpServer('docs', {{ url: '{}', exposure: 'deferred' }})",
        server.url("/family")
    );
    std::fs::write(&other, source).unwrap();
    let mut command = launch(&fake, &dirs, &server, &["-e", other.to_str().unwrap()]);
    let mut steps = CALLS.to_vec();
    steps[4].1 = "/mcp docs find {}\r";
    steps.push(("docs__find not found", "/exit\r"));
    let log = run(&fake, &mut command, &steps);
    refused_two_and_ran_two(&log);
    assert_eq!(
        called(&log)[4],
        ("nothing", "unknown", "Tool mcp__docs__find not found")
    );
}
