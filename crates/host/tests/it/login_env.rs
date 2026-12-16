//! A session gets the user's login shell's environment, with Floti's own
//! variables on top: a real `floti host`, which reads it as it starts, and
//! its keeper, which starts the session; the host's `$SHELL` is a
//! stand-in script that, run as a login shell, puts a folder on `PATH`,
//! sets a variable, prints a greeting the way a startup file can, and sets
//! `TERM`, which Floti's own value replaces. Run with no arguments it is
//! `/bin/sh`, the shell the session runs.
//!
//! Only macOS and Linux read a login shell; elsewhere these tests say they
//! were skipped. How a shell that hangs is given up at the bound is a unit
//! test of `platform::login_env`, where the bound is stepped.

use std::path::{Path, PathBuf};
use std::process::Command;

use floti_host::platform::login_env::{self, LoginShell};
use floti_host::testkit::{HostProcess, TestClient, TestDirs, record_test_host};
use floti_protocol::channels::sessions::{SessionList, SessionStart, StartSessionRequest};

const TERMINAL: &[&str] = &["terminal"];

/// What the stand-in login shell sets, which the session's line shows.
const LOGIN_MARK: &str = "from-the-login-shell";

/// Writes the stand-in `$SHELL`: as a login shell (`-l -i -c <line>`) it
/// does what `login` says, then runs the line; otherwise it is `/bin/sh`.
fn stand_in_shell(dirs: &TestDirs, login: &str) -> PathBuf {
    let folder = dirs.folder("login shell");
    let shell = folder.join("fake shell");
    std::fs::write(
        &shell,
        format!(
            "#!/bin/sh\nif [ \"$1\" = \"-l\" ]; then\n{login}\nexec /bin/sh -c \"$4\"\nfi\nexec /bin/sh \"$@\"\n"
        ),
    )
    .expect("write the stand-in shell");
    let made = Command::new("chmod")
        .arg("755")
        .arg(&shell)
        .status()
        .expect("run chmod");
    assert!(made.success(), "chmod the stand-in shell");
    shell
}

/// A `floti host` over `dirs` whose `$SHELL` is `shell`.
fn host(dirs: &TestDirs, shell: &Path) -> HostProcess {
    record_test_host(&dirs.floti_endpoint(), &dirs.data);
    let mut command = dirs.floti_command(env!("CARGO_BIN_EXE_floti"));
    command
        .arg("host")
        .env("SHELL", shell)
        .env_remove(login_env::TEST_OFF_VAR);
    HostProcess::spawn(command)
}

/// Starts a shell session, types `line` into it and answers what it had
/// written once `done` holds.
async fn session_line(
    dirs: &TestDirs,
    client: &mut TestClient,
    line: &str,
    done: impl Fn(&str) -> bool,
) -> String {
    let folder = dirs.folder("a session");
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            cwd: folder.to_string_lossy().into_owned(),
            backend: client.plain_backend(),
            cols: 200,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .expect("the session starts");
    client.attach(1, session.id).await;
    client.read_stream_until(1, |bytes| !bytes.is_empty()).await;
    client.type_into(1, format!("{line}\r").as_bytes()).await;
    let bytes = client
        .read_stream_until(1, |bytes| done(&String::from_utf8_lossy(bytes)))
        .await;
    String::from_utf8_lossy(&bytes).into_owned()
}

/// What the session's shell prints about its environment.
const SHOW: &str = "echo \"path=$PATH term=$TERM login=$FLOTI_TEST_LOGIN end\"";

#[tokio::test(flavor = "multi_thread")]
async fn a_session_gets_the_login_shells_path_and_variables_with_floti_s_own_on_top() {
    if !login_env::Native.reads_login_shell() {
        eprintln!("SKIPPED: this OS reads no login shell");
        return;
    }
    let dirs = TestDirs::new();
    let login_bin = dirs.folder("login bin");
    let shell = stand_in_shell(
        &dirs,
        &format!(
            "echo 'Welcome! a startup file printed this'\nPATH='{}':\"$PATH\"; export PATH\nFLOTI_TEST_LOGIN={LOGIN_MARK}; export FLOTI_TEST_LOGIN\nTERM=dumb; export TERM",
            login_bin.display()
        ),
    );
    let host = host(&dirs, &shell);
    let mut client = TestClient::connect(&dirs.floti_endpoint(), TERMINAL).await;

    let shown = session_line(&dirs, &mut client, SHOW, |text| {
        text.contains(&format!("login={LOGIN_MARK} end"))
    })
    .await;
    assert!(
        shown.contains(&format!("path={}:", login_bin.display())),
        "the login shell's PATH first: {shown}"
    );
    assert!(
        shown.contains(&format!("term=xterm-256color login={LOGIN_MARK} end")),
        "Floti's TERM over the login shell's: {shown}"
    );
    host.stop(client).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_shell_that_fails_leaves_sessions_the_host_s_environment_and_says_why_once() {
    if !login_env::Native.reads_login_shell() {
        eprintln!("SKIPPED: this OS reads no login shell");
        return;
    }
    let dirs = TestDirs::new();
    let shell = stand_in_shell(
        &dirs,
        "FLOTI_TEST_LOGIN=never; export FLOTI_TEST_LOGIN\necho 'a broken startup file'\nexit 3",
    );
    let host = host(&dirs, &shell);
    let mut client = TestClient::connect(&dirs.floti_endpoint(), TERMINAL).await;

    let shown = session_line(&dirs, &mut client, SHOW, |text| text.contains("login= end")).await;
    assert!(shown.contains("term=xterm-256color"), "{shown}");
    let (_, log) = host.stop(client).await;
    assert_eq!(log.matches(NOT_READ).count(), 1, "said once: {log}");
    assert!(log.contains("printed no environment"), "{log}");
}

/// What the host log says when the login shell's environment was not read.
const NOT_READ: &str = "the login shell's environment was not read";

#[tokio::test(flavor = "multi_thread")]
async fn a_login_shell_that_hangs_holds_up_neither_the_socket_nor_a_launch_past_the_bound() {
    if !login_env::Native.reads_login_shell() {
        eprintln!("SKIPPED: this OS reads no login shell");
        return;
    }
    let dirs = TestDirs::new();
    let started = dirs.folder("login shell").join("started");
    let shell = stand_in_shell(
        &dirs,
        &format!(
            "FLOTI_TEST_LOGIN=never; export FLOTI_TEST_LOGIN\n: > '{}'\nexec sleep 600",
            started.display()
        ),
    );
    let host = host(&dirs, &shell);
    let mut client = TestClient::connect(&dirs.floti_endpoint(), TERMINAL).await;
    // The host answers while its login shell hangs: the read is not given up
    // yet, which takes the whole bound.
    client
        .request::<SessionList>(&())
        .await
        .expect("the host answers");
    assert!(!dirs.host_log().contains(NOT_READ), "{}", dirs.host_log());

    // A launch waits for the bound, then starts with the host's own.
    let shown = session_line(&dirs, &mut client, SHOW, |text| text.contains("login= end")).await;
    assert!(shown.contains("term=xterm-256color"), "{shown}");
    assert!(started.exists(), "the stand-in login shell ran");
    let (_, log) = host.stop(client).await;
    assert_eq!(log.matches(NOT_READ).count(), 1, "said once: {log}");
    assert!(log.contains("did not finish within 10 s"), "{log}");
}
