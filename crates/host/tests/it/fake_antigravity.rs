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
