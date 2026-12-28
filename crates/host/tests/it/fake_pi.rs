//! The fake Pi does what Pi 1.12.0 was seen to do where Floti depends on it:
//! it refuses a flag it does not have, starts without a word on a session file
//! that is not there, and puts what waited back in the editor on Escape. And,
//! so that no test can reach the real `~/.pi`, it refuses a start with no
//! folder of the test's own.

use std::io::{Read, Write};
use std::process::{Command, Output, Stdio};

use floti_host::agent::pi::AGENT_DIR_ENV;
use floti_host::testkit::{FakePi, TestDirs};
use serde_json::Value;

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
    let mut child = command(fake, dirs, args)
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
