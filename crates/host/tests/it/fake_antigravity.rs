//! The fake agy refuses what agy 1.6.0 refused, before it does anything
//! else: an effort its model lacks, a mode it has no `--mode` for, and, so
//! no test can reach the real `~/.gemini`, a start with no state root of the
//! test's own.

use std::process::{Command, Output, Stdio};

use floti_host::agent::antigravity::STATE_DIR_ENV;
use floti_host::testkit::{FakeAntigravity, TestDirs};

fn run(fake: &FakeAntigravity, state: bool, args: &[&str]) -> Output {
    let settings = fake.settings();
    let mut command = Command::new(&settings.program);
    command
        .args(&settings.leading_args)
        .args(args)
        .env_remove(STATE_DIR_ENV)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if state {
        command.env(STATE_DIR_ENV, fake.state_dir());
    }
    command.output().expect("run the fake agy")
}

fn said(output: &Output) -> (Option<i32>, String) {
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    )
}

#[test]
fn it_refuses_an_effort_its_model_lacks_with_agys_own_words() {
    let dirs = TestDirs::new();
    let fake = FakeAntigravity::install(&dirs);
    assert_eq!(
        said(&run(
            &fake,
            true,
            &["--model", "gemini-4-carbon", "--effort", "xhigh"]
        )),
        (
            Some(1),
            "invalid model selection (--model \"gemini-4-carbon\" --effort \"xhigh\"): \
             gemini-4-carbon has no \"xhigh\" effort (available: low, medium, high)"
                .to_owned()
        )
    );
    assert!(fake.logs().is_empty(), "it ran no session");
}

#[test]
fn it_refuses_a_mode_agy_has_no_mode_for_and_a_start_with_no_state_root() {
    let dirs = TestDirs::new();
    let fake = FakeAntigravity::install(&dirs);
    let (code, text) = said(&run(&fake, true, &["--mode", "default"]));
    assert_eq!(code, Some(1));
    assert!(text.contains("--mode"), "{text}");
    let (code, text) = said(&run(&fake, false, &[]));
    assert_eq!(code, Some(1));
    assert!(text.contains(STATE_DIR_ENV), "{text}");
    assert!(fake.logs().is_empty(), "neither ran a session");
}

/// With no hook to answer, its settings alone refuse what the 1.6.0 record
/// shows them refusing: an exact command line, a file or a folder and what
/// is under it, written in another case and slash, and an MCP tool. A
/// prefix, a glob and a kind agy does not know refuse nothing, and the rest
/// of the list still holds.
#[test]
fn its_settings_refuse_only_what_agy_was_measured_to_refuse() {
    use std::io::Write;

    let dirs = TestDirs::new();
    let fake = FakeAntigravity::install(&dirs);
    let cwd = dirs.folder("my app");
    let denied = dirs.folder("my app/Denied");
    let globbed = dirs.folder("my app/globbed");
    let shouted = denied.to_string_lossy().to_uppercase().replace('\\', "/");
    let settings = dirs.root().join("settings.json");
    std::fs::write(
        &settings,
        serde_json::json!({
            "trustedWorkspaces": [cwd],
            "permissions": { "deny": [
                "foo(x)",
                "command(rm -rf build)",
                "command(git *)",
                format!("write_file({shouted})"),
                format!("write_file({}/**)", globbed.to_string_lossy()),
                format!("read_file({})", cwd.join("secret.txt").to_string_lossy()),
            ]},
        })
        .to_string(),
    )
    .unwrap();
    let fake_settings = fake.settings();
    let mut child = Command::new(&fake_settings.program)
        .args(&fake_settings.leading_args)
        .args(["--mode", "auto", "--settings"])
        .arg(&settings)
        .current_dir(&cwd)
        .env(STATE_DIR_ENV, fake.state_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the fake agy");
    let lines = [
        "/act run rm -rf build".to_owned(),
        "/act run rm -rf build2".to_owned(),
        "/act run git status".to_owned(),
        format!(
            "/act write {}",
            denied.join("inner").join("x.txt").to_string_lossy()
        ),
        format!("/act write {}", globbed.join("x.txt").to_string_lossy()),
        "/act read secret.txt".to_owned(),
        "/act read open.txt".to_owned(),
        "/exit".to_owned(),
    ];
    let mut input = child.stdin.take().unwrap();
    for line in &lines {
        input.write_all(format!("{line}\r").as_bytes()).unwrap();
    }
    drop(input);
    assert!(child.wait().unwrap().success());

    let logs = fake.logs();
    let outcomes: Vec<&str> = logs[0]["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|acted| acted["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(
        outcomes,
        ["refused", "ran", "ran", "refused", "ran", "refused", "ran"]
    );
}
