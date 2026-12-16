use std::ffi::OsString;
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use super::*;

fn os(text: &str) -> OsString {
    OsString::from(text)
}

fn text_pairs(entries: Vec<(Vec<u8>, Vec<u8>)>) -> Vec<(String, String)> {
    entries
        .into_iter()
        .map(|(name, value)| {
            (
                String::from_utf8(name).unwrap(),
                String::from_utf8(value).unwrap(),
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------
// What the login shell prints
// ---------------------------------------------------------------------------

#[test]
fn a_marker_is_new_each_time_and_only_one_new_marker_makes_is_printed_for() {
    let (one, two) = (new_marker(), new_marker());
    assert_ne!(one, two);
    assert!(is_marker(&one), "{one}");
    for not in ["", "floti-login-env-", "floti-login-env-xyz", "other-0123"] {
        assert!(!is_marker(not), "{not:?}");
    }
}

#[test]
fn what_is_written_parses_back_with_values_holding_newlines_and_equals_signs() {
    let marker = new_marker();
    let mut out = Vec::new();
    write_env(
        &marker,
        [
            (os("PATH"), os("/usr/local/bin:/usr/bin")),
            (os("MULTI"), os("first line\nsecond line\n")),
            (os("EQUALS"), os("a=b=c")),
            (os("EMPTY"), os("")),
        ],
        &mut out,
    )
    .unwrap();
    assert_eq!(
        text_pairs(parse(&out, &marker).expect("both markers")),
        [
            ("PATH".to_owned(), "/usr/local/bin:/usr/bin".to_owned()),
            ("MULTI".to_owned(), "first line\nsecond line\n".to_owned()),
            ("EQUALS".to_owned(), "a=b=c".to_owned()),
            ("EMPTY".to_owned(), String::new()),
        ]
    );
}

#[test]
fn what_startup_files_print_before_and_after_the_markers_is_left_out() {
    let marker = new_marker();
    let mut out = b"Welcome!\nlast login: today\nPATH=/junk\0NOT=this\0".to_vec();
    write_env(&marker, [(os("PATH"), os("/opt/homebrew/bin"))], &mut out).unwrap();
    out.extend_from_slice(b"\0LATER=junk\nlogout\n");
    assert_eq!(
        text_pairs(parse(&out, &marker).expect("both markers")),
        [("PATH".to_owned(), "/opt/homebrew/bin".to_owned())]
    );
}

#[test]
fn nothing_is_parsed_until_both_markers_have_arrived() {
    let marker = new_marker();
    let mut out = Vec::new();
    write_env(&marker, [(os("PATH"), os("/bin"))], &mut out).unwrap();
    for cut in [0, 3, marker.len(), out.len() - 1] {
        assert_eq!(parse(&out[..cut], &marker), None, "cut at {cut}");
    }
    assert!(parse(b"no markers at all", &marker).is_none());
}

#[test]
fn an_entry_with_no_name_or_no_equals_sign_is_left_out() {
    let marker = "floti-login-env-00";
    let out = format!("{marker}\0=C:=C:\\\0noequals\0KEPT=yes\0{marker}");
    assert_eq!(
        text_pairs(parse(out.as_bytes(), marker).unwrap()),
        [("KEPT".to_owned(), "yes".to_owned())]
    );
}

// ---------------------------------------------------------------------------
// The login shell's command on macOS and Linux
// ---------------------------------------------------------------------------

fn args(command: &Command) -> Vec<String> {
    command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_login_shell_is_shell_run_interactive_and_login_and_execs_floti_in_its_place() {
    let inherited = vec![
        (os("SHELL"), os("/bin/zsh")),
        (os("PATH"), os("/usr/bin:/bin")),
    ];
    let command = posix::command(
        &inherited,
        Path::new("/opt/floti dir/floti"),
        "floti-login-env-0a",
    )
    .expect("a command");
    assert_eq!(command.get_program(), "/bin/zsh");
    assert_eq!(
        args(&command),
        [
            "-l",
            "-i",
            "-c",
            "exec '/opt/floti dir/floti' login-env floti-login-env-0a"
        ]
    );
    let env: Vec<_> = command.get_envs().collect();
    assert!(
        env.iter()
            .any(|(name, value)| *name == "PATH" && *value == Some("/usr/bin:/bin".as_ref())),
        "{env:?}"
    );
}

#[test]
fn no_shell_a_relative_shell_or_an_unquotable_floti_is_a_reason_not_a_command() {
    let floti = Path::new("/usr/local/bin/floti");
    let why = |inherited: &[(OsString, OsString)], floti: &Path| {
        posix::command(inherited, floti, "floti-login-env-00")
            .err()
            .expect("refused")
    };
    assert!(why(&[], floti).contains("$SHELL is not set"));
    assert!(why(&[(os("SHELL"), os(""))], floti).contains("$SHELL is not set"));
    assert!(why(&[(os("SHELL"), os("zsh"))], floti).contains("not a full path"));
    let shell = [(os("SHELL"), os("/bin/sh"))];
    assert!(why(&shell, Path::new("/it's/floti")).contains("cannot be quoted"));
    assert!(why(&shell, Path::new("/back\\slash/floti")).contains("cannot be quoted"));
}

// ---------------------------------------------------------------------------
// Reading it in the background, within the bound
// ---------------------------------------------------------------------------

/// What a read in a test reported and ended.
#[derive(Default, Clone)]
struct Seen {
    reported: Arc<Mutex<Vec<String>>>,
    ended: Arc<Mutex<Vec<u32>>>,
}

impl Seen {
    fn reported(&self) -> Vec<String> {
        self.reported.lock().unwrap().clone()
    }

    fn ended(&self) -> Vec<u32> {
        self.ended.lock().unwrap().clone()
    }
}

/// A read through `read` whose bound passes when the returned sender is
/// sent to (or dropped).
fn reading(
    read: impl FnOnce(&LoginEnv) -> Result<Vars, String> + Send + 'static,
) -> (LoginEnv, mpsc::Sender<()>, Seen) {
    let (expire, expired) = mpsc::channel::<()>();
    let seen = Seen::default();
    let (reported, ended) = (Arc::clone(&seen.reported), Arc::clone(&seen.ended));
    let env = LoginEnv::start(
        read,
        move |env| {
            let _ = expired.recv();
            env.give_up("the login shell did not finish within the bound");
        },
        move |shell| ended.lock().unwrap().push(shell),
        move |why| reported.lock().unwrap().push(why.to_owned()),
    );
    (env, expire, seen)
}

#[test]
fn a_launch_waits_for_the_read_and_gets_the_login_shells_variables() {
    let (release, released) = mpsc::channel::<()>();
    let (env, expire, seen) = reading(move |_| {
        let _ = released.recv();
        Ok(vec![(os("PATH"), os("/usr/local/bin:/usr/bin"))])
    });
    let waiter = {
        let env = env.clone();
        std::thread::spawn(move || env.wait())
    };
    release.send(()).unwrap();
    let vars = waiter.join().unwrap().expect("the login shell's");
    assert_eq!(*vars, [(os("PATH"), os("/usr/local/bin:/usr/bin"))]);
    // The bound passing after the read changes nothing.
    drop(expire);
    assert!(env.wait().is_some());
    assert!(seen.reported().is_empty(), "{:?}", seen.reported());
}

#[test]
fn a_shell_that_hangs_is_given_up_at_the_bound_ended_and_reported_once() {
    let (in_shell, shell_started) = mpsc::channel::<()>();
    let (env, expire, seen) = reading(move |env| {
        assert!(env.started(4242));
        in_shell.send(()).unwrap();
        // Hangs until the bound gives it up and ends its tree; then its
        // output closes and the read fails.
        assert_eq!(env.wait(), None);
        Err("the login shell printed no environment".to_owned())
    });
    shell_started.recv().unwrap();
    expire.send(()).unwrap();
    assert_eq!(env.wait(), None, "sessions keep their own");
    assert_eq!(seen.ended(), [4242]);
    assert_eq!(
        seen.reported(),
        ["the login shell did not finish within the bound"]
    );
}

#[test]
fn a_shell_that_fails_leaves_sessions_their_own_environment_and_is_reported_once() {
    let (env, expire, seen) = reading(|_| Err("$SHELL is not set".to_owned()));
    assert_eq!(env.wait(), None);
    drop(expire);
    // The bound's thread has run: a second wait sees the same, and nothing
    // more was reported or ended.
    assert_eq!(env.wait(), None);
    assert_eq!(seen.reported(), ["$SHELL is not set"]);
    assert!(seen.ended().is_empty());
}

#[test]
fn a_shell_that_starts_after_the_read_was_given_up_is_told_to_end_itself() {
    let (expired_first, wait_for_expiry) = mpsc::channel::<()>();
    let (outcome, started) = mpsc::channel::<bool>();
    let (env, expire, seen) = reading(move |env| {
        let _ = wait_for_expiry.recv();
        outcome.send(env.started(7)).unwrap();
        Err("it was given up on".to_owned())
    });
    expire.send(()).unwrap();
    assert_eq!(env.wait(), None);
    expired_first.send(()).unwrap();
    assert!(!started.recv().unwrap(), "the read was given up already");
    assert!(seen.ended().is_empty(), "the reader ends its own shell");
    assert_eq!(seen.reported().len(), 1, "{:?}", seen.reported());
}

#[test]
fn nothing_and_read_vars_never_wait() {
    assert_eq!(LoginEnv::nothing().wait(), None);
    let vars = vec![(os("A"), os("b"))];
    assert_eq!(LoginEnv::of(vars.clone()).wait().as_deref(), Some(&vars));
}
