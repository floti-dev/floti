//! What `floti restart` says and in which order it does things, against a
//! computer that is made up.

use floti_protocol::{KEEPER_LINK_VERSION, PROTOCOL_VERSION};

use super::*;
use crate::testkit::TestDirs;
use crate::update::run_file::{self, Look};

/// A computer whose host, desktop and user are what a test says, and what was
/// done on it.
struct Fake {
    host: Option<RestartState>,
    /// The version of the host that comes back, if one does.
    back: Option<&'static str>,
    held: Result<Vec<Ends>, &'static str>,
    /// What holds from the second look on, where it differs.
    held_later: Option<Vec<Ends>>,
    looks: usize,
    /// What a keeper left by a crash would end with.
    left: Vec<Ends>,
    answer: Option<bool>,
    in_keeper: bool,
    desktop_open: bool,
    /// Whether the desktop quits once it is asked to.
    quits: bool,
    /// Whether it says it stays open, for text that is not saved.
    unsaved: bool,
    follows: Result<(), &'static str>,
    relaunch: Result<Stopped, &'static str>,
    /// A lock another holds, and how often it is waited for.
    lets_go: Option<(usize, RunLock)>,
    /// Whether the data folder is removed at the first pause.
    folder_goes: bool,
    /// How long the host takes to answer, or not to.
    ask_takes: Duration,
    now: Duration,
    did: Vec<String>,
    data: PathBuf,
}

impl Fake {
    fn new(data: &Path) -> Self {
        Self {
            host: Some(state("1.0.0", Some(KEEPER_LINK_VERSION))),
            back: Some("1.0.0"),
            held: Ok(vec![
                Ends::session(3, "Exports".to_owned()),
                Ends::terminal(1, "/work"),
            ]),
            held_later: None,
            looks: 0,
            left: Vec::new(),
            answer: None,
            in_keeper: false,
            desktop_open: false,
            quits: true,
            unsaved: false,
            follows: Ok(()),
            relaunch: Ok(Stopped::Relaunching),
            lets_go: None,
            folder_goes: false,
            ask_takes: Duration::ZERO,
            now: Duration::ZERO,
            did: Vec::new(),
            data: data.to_path_buf(),
        }
    }

    /// Its host's keeper speaks a link this floti does not.
    fn with_another_keeper(mut self) -> Self {
        self.host = Some(state("1.0.0", Some(KEEPER_LINK_VERSION + 1)));
        self
    }

    fn did(&mut self, what: &str) {
        self.did.push(what.to_owned());
    }

    /// The host that ran is gone, and the one that comes back answers.
    fn comes_back(&mut self) {
        self.host = self
            .back
            .map(|version| state(version, Some(KEEPER_LINK_VERSION)));
    }
}

fn state(version: &str, keeper_link: Option<u32>) -> RestartState {
    RestartState {
        host_version: version.to_owned(),
        protocol: PROTOCOL_VERSION,
        sessions: 1,
        keeper_link,
    }
}

impl World for Fake {
    fn ask(&mut self) -> Result<Option<RestartState>, String> {
        self.now += self.ask_takes;
        Ok(self.host.clone())
    }

    fn held(&mut self, _: &RestartState) -> Result<Vec<Ends>, String> {
        self.looks += 1;
        match &self.held_later {
            Some(later) if self.looks > 1 => Ok(later.clone()),
            _ => self.held.clone().map_err(str::to_owned),
        }
    }

    fn left(&mut self) -> Vec<Ends> {
        self.left.clone()
    }

    fn confirm(&mut self, question: &str) -> Option<bool> {
        assert!(question.ends_with("[y/N] "));
        self.answer
    }

    fn in_keeper(&mut self) -> bool {
        self.in_keeper
    }

    fn hand_over(&mut self, agreed: &Agreed) -> Result<(), String> {
        let refused = RunLock::take(&self.data, 1, "", &|_| Knowable::Known(false));
        assert!(refused.is_err(), "the restart apart waits for the lock");
        self.did(&format!("hand over {}", agreed.args().join(" ")));
        Ok(())
    }

    fn desktop(&mut self) -> Option<Vec<(String, String)>> {
        self.desktop_open
            .then(|| vec![("DISPLAY".to_owned(), ":1".to_owned())])
    }

    fn follow(&mut self, _: &RestartState) -> Result<(), String> {
        let Look::Running(run) = run_file::look(&self.data) else {
            panic!("the run file is there for the host to read");
        };
        assert!(run.waiting_for_app);
        self.did("ask the desktop to quit");
        self.follows.map_err(str::to_owned)?;
        if self.unsaved {
            run_file::keep_app_stays(&self.data, run.pid).unwrap();
        }
        self.desktop_open = !self.quits;
        Ok(())
    }

    fn open_desktop(&mut self, display: &[(String, String)]) -> Result<(), String> {
        assert_eq!(display, [("DISPLAY".to_owned(), ":1".to_owned())]);
        let refused = RunLock::take(&self.data, 1, "", &|_| Knowable::Known(false));
        assert!(
            refused.is_err(),
            "no other starts before the desktop is open"
        );
        assert_eq!(run_file::look(&self.data), Look::Absent, "it would quit");
        self.did("open the desktop");
        Ok(())
    }

    fn relaunch(&mut self, _: &RestartState) -> Result<Stopped, String> {
        self.did("relaunch");
        match self.relaunch {
            Ok(Stopped::Relaunching) => self.comes_back(),
            Ok(Stopped::NoHost) => self.host = None,
            Err(_) => {}
        }
        self.relaunch.map_err(str::to_owned)
    }

    fn start(&mut self) -> Result<(), String> {
        self.did("start a host");
        self.comes_back();
        Ok(())
    }

    fn logs(&self) -> &Path {
        Path::new("/logs")
    }

    fn is_alive(&self, _: u32) -> Knowable<bool> {
        Knowable::Known(true)
    }

    fn now(&self) -> Duration {
        self.now
    }

    fn pause(&mut self, wait: Duration) {
        self.now += wait;
        if std::mem::take(&mut self.folder_goes) {
            std::fs::remove_dir_all(&self.data).expect("remove the data folder");
        }
        if let Some((looks, lock)) = self.lets_go.take()
            && looks > 1
        {
            self.lets_go = Some((looks - 1, lock));
        }
    }
}

fn env(vars: &[(&str, &str)]) -> UserEnv {
    UserEnv {
        home: None,
        vars: vars
            .iter()
            .map(|(name, value)| ((*name).into(), (*value).into()))
            .collect(),
    }
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_owned()).collect()
}

/// Runs the command with `given` on `fake`: its exit status and what it said.
fn ran(fake: &mut Fake, given: &[&str]) -> (u8, String) {
    let options = parse(&args(given)).expect("options");
    let data = fake.data.clone();
    let mut out = Vec::new();
    let status = run(&options, &env(&[]), &data, fake, &mut out);
    (status, String::from_utf8(out).unwrap())
}

#[test]
fn it_takes_its_options_and_nothing_else() {
    assert_eq!(parse(&[]), Some(Options::default()));
    assert_eq!(
        parse(&args(&[END_SESSIONS])),
        Some(Options {
            end_sessions: true,
            ..Options::default()
        })
    );
    // As a restart apart is given what the user agreed to.
    let agreed = Agreed::Only(vec!["s3".into(), "t1".into()]);
    assert_eq!(
        parse(&apart_args(Path::new("/data"), &agreed)[1..]),
        Some(Options {
            apart: true,
            agreed: vec!["s3".into(), "t1".into()],
            of: Some("/data".into()),
            ..Options::default()
        })
    );
    for wrong in [&["now"][..], &["--for-session", "7"], &[AGREED], &[OF, ""]] {
        assert_eq!(parse(&args(wrong)), None, "{wrong:?}");
    }
}

#[test]
fn the_open_desktop_quits_before_the_host_restarts_and_opens_after() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    fake.desktop_open = true;
    fake.back = Some("1.1.0");
    let (status, said) = ran(&mut fake, &[]);
    assert_eq!(status, 0);
    assert_eq!(
        fake.did,
        ["ask the desktop to quit", "relaunch", "open the desktop"]
    );
    assert_eq!(
        said,
        "Waiting for Floti desktop to quit.\nRestarting Floti host.\nOpening Floti desktop again.\n\
         Floti restarted. Version 1.1.0 is running, where 1.0.0 was.\n"
    );
    // The host that came back follows the run file, so it is told it ended.
    assert_eq!(run_file::look(&dirs.data), Look::Absent);
    assert!(run_file::ended(&dirs.data).is_some_and(|ended| ended.ok));
}

#[test]
fn with_no_desktop_open_only_the_host_restarts() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    let (status, said) = ran(&mut fake, &[]);
    assert_eq!((status, fake.did), (0, vec!["relaunch".to_owned()]));
    assert_eq!(
        said,
        "Restarting Floti host.\nFloti restarted. Version 1.0.0 is running.\n"
    );
}

#[test]
fn a_desktop_that_stays_open_is_said_to_and_not_opened_twice() {
    for (follows, says) in [
        (Err("it was not asked"), "stays open (it was not asked)"),
        (Ok(()), "did not quit, so it stays open"),
        (Ok(()), "has text that is not saved, so it stays open"),
    ] {
        let dirs = TestDirs::new();
        let mut fake = Fake::new(&dirs.data);
        fake.unsaved = says.contains("not saved");
        fake.desktop_open = true;
        fake.quits = false;
        fake.follows = follows;
        let (status, said) = ran(&mut fake, &[]);
        assert_eq!(status, 0);
        assert!(said.contains(says), "{said}");
        assert_eq!(fake.did, ["ask the desktop to quit", "relaunch"]);
    }
}

#[test]
fn with_no_host_running_it_starts_one_and_says_so() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    fake.host = None;
    let (status, said) = ran(&mut fake, &[]);
    assert_eq!((status, fake.did), (0, vec!["start a host".to_owned()]));
    assert_eq!(
        said,
        "No Floti host was running, so one was started: version 1.0.0.\n"
    );
}

#[test]
fn a_host_that_went_meanwhile_is_started() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    fake.relaunch = Ok(Stopped::NoHost);
    assert_eq!(ran(&mut fake, &[]).0, 0);
    assert_eq!(fake.did, ["relaunch", "start a host"]);
}

#[test]
fn a_host_that_does_not_come_back_is_an_error_and_the_desktop_opens_all_the_same() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    fake.desktop_open = true;
    fake.back = None;
    leave_by(&dirs.data, Some(&By::Session(7)));
    let (status, said) = ran(&mut fake, &[APART]);
    assert_eq!(status, 1);
    assert!(!said.contains("Floti restarted"), "{said}");
    assert_eq!(fake.did.last().unwrap(), "open the desktop");
    assert_eq!(run_file::look(&dirs.data), Look::Absent);
    assert_eq!(take_by(&dirs.data), None);
}

#[test]
fn where_sessions_would_end_it_names_them_and_only_a_yes_or_the_option_goes_on() {
    let dirs = TestDirs::new();
    let fake = || Fake::new(&dirs.data).with_another_keeper();
    for (answer, given, status, restarted) in [
        (Some(true), &[][..], 0, true),
        (Some(false), &[], 0, false),
        (None, &[], WOULD_END_EXIT, false),
        (None, &[END_SESSIONS], 0, true),
    ] {
        let mut fake = fake();
        fake.answer = answer;
        let (ended, said) = ran(&mut fake, given);
        assert_eq!(ended, status, "{answer:?} {given:?}: {said}");
        assert_eq!(!fake.did.is_empty(), restarted, "{answer:?} {given:?}");
        assert_eq!(said.contains("Nothing was restarted"), !restarted, "{said}");
        if given.is_empty() {
            assert!(
                said.contains("\n  Exports\n  Terminal in /work\n"),
                "{said}"
            );
        }
    }
    // Nothing runs in it: there is nothing to ask.
    let mut empty = fake();
    empty.held = Ok(Vec::new());
    assert_eq!(ran(&mut empty, &[]).0, 0);
    assert_eq!(empty.did, ["relaunch"]);
}

#[test]
fn what_cannot_be_told_is_asked_about_as_if_it_would_end() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data).with_another_keeper();
    fake.held = Err("the host did not answer");
    let (status, said) = ran(&mut fake, &[]);
    assert_eq!(status, WOULD_END_EXIT);
    assert!(
        said.contains("which it did not say (the host did not answer)"),
        "{said}"
    );
    assert_eq!(fake.did, Vec::<String>::new());
    // A yes to that is a yes to whatever it turns out to be.
    fake.held_later = Some(vec![Ends::session(4, "Imports".to_owned())]);
    fake.looks = 0;
    fake.answer = Some(true);
    assert_eq!(ran(&mut fake, &[]).0, 0);
    // A keeper that runs within its host names no link: it ends with it.
    let mut within = Fake::new(&dirs.data);
    within.host = Some(state("1.0.0", None));
    assert_eq!(ran(&mut within, &[]).0, WOULD_END_EXIT);
}

#[test]
fn a_keeper_left_by_a_crash_is_asked_about_before_a_host_starts() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    fake.host = None;
    fake.left = vec![Ends::cannot_tell("Something of the last host")];
    let (status, said) = ran(&mut fake, &[]);
    assert_eq!(status, WOULD_END_EXIT);
    assert!(said.contains("\n  Something of the last host\n"), "{said}");
    assert_eq!(fake.did, Vec::<String>::new());
    assert_eq!(ran(&mut fake, &[END_SESSIONS]).0, 0);
    assert_eq!(fake.did, ["start a host"]);
}

#[test]
fn what_started_since_the_question_and_would_end_stops_the_restart() {
    let dirs = TestDirs::new();
    let started = Ends::session(4, "Imports".to_owned());
    let fake = || {
        let mut fake = Fake::new(&dirs.data).with_another_keeper();
        fake.answer = Some(true);
        fake.desktop_open = true;
        fake
    };
    let mut gives_up = fake();
    gives_up.held_later = Some(vec![Ends::session(3, "Exports".to_owned()), started]);
    let (status, said) = ran(&mut gives_up, &[]);
    assert_eq!(status, WOULD_END_EXIT);
    assert!(said.contains("Imports"), "{said}");
    assert!(said.contains(NOTHING_RESTARTED), "{said}");
    assert_eq!(
        gives_up.did,
        ["ask the desktop to quit", "open the desktop"]
    );
    assert_eq!(run_file::ended(&dirs.data), None, "no update failed");
    // One that ended by itself meanwhile is no reason to.
    let mut goes_on = fake();
    goes_on.held_later = Some(vec![Ends::terminal(1, "/work")]);
    assert_eq!(ran(&mut goes_on, &[]).0, 0);
    // Nor is anything, to whoever said to end whatever runs.
    let mut whatever = fake();
    whatever.held_later = gives_up.held_later;
    assert_eq!(ran(&mut whatever, &[END_SESSIONS]).0, 0);
}

#[test]
fn asked_only_what_would_end_it_restarts_nothing() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data).with_another_keeper();
    let (status, said) = ran(&mut fake, &[ASK]);
    assert_eq!(status, WOULD_END_EXIT);
    assert!(said.contains("Exports"), "{said}");
    assert_eq!(ran(&mut fake, &[ASK, END_SESSIONS]), (0, String::new()));
    assert_eq!(fake.did, Vec::<String>::new());
}

#[test]
fn a_restart_that_would_end_its_own_terminal_runs_apart_from_it() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data).with_another_keeper();
    fake.in_keeper = true;
    assert_eq!(ran(&mut fake, &[END_SESSIONS]).0, 0);
    assert_eq!(fake.did, ["hand over --end-sessions"]);
    fake.did.clear();
    fake.answer = Some(true);
    assert_eq!(ran(&mut fake, &[]).0, 0);
    assert_eq!(fake.did, ["hand over --agreed s3,t1"]);
    fake.did.clear();
    assert_eq!(ran(&mut fake, &[END_SESSIONS, APART]).0, 0);
    assert_eq!(fake.did, ["relaunch"]);
    // One whose sessions go on goes on itself.
    let mut carried = Fake::new(&dirs.data);
    carried.in_keeper = true;
    assert_eq!(ran(&mut carried, &[]).0, 0);
    assert_eq!(carried.did, ["relaunch"]);
}

#[test]
fn a_restart_apart_waits_until_the_one_that_started_it_has_answered() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    let answering = RunLock::take(&dirs.data, 41, "", &|_| Knowable::Known(true)).unwrap();
    fake.lets_go = Some((3, answering));
    assert_eq!(ran(&mut fake, &[APART]).0, 0);
    assert_eq!(fake.did, ["relaunch"]);
}

#[test]
fn a_lock_that_is_not_let_go_ends_the_restart_apart() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    let held = RunLock::take(&dirs.data, 41, "", &|_| Knowable::Known(true)).unwrap();
    fake.lets_go = Some((usize::MAX, held));
    assert_eq!(ran(&mut fake, &[APART]).0, 1);
    assert_eq!(fake.did, Vec::<String>::new());
    assert_eq!(fake.now, LET_GO_WITHIN);
}

#[test]
fn a_host_that_never_answers_again_is_waited_for_a_minute_however_long_each_look_takes() {
    let dirs = TestDirs::new();
    for ask_takes in [Duration::ZERO, Duration::from_secs(15)] {
        let mut fake = Fake::new(&dirs.data);
        fake.back = None;
        fake.ask_takes = ask_takes;
        assert_eq!(ran(&mut fake, &[APART]).0, 1);
        // It is asked twice before it is restarted.
        let waited = fake.now - 2 * ask_takes;
        assert!(waited >= BACK_WITHIN, "{waited:?}");
        assert!(waited <= BACK_WITHIN + ask_takes + BACK_LOOK, "{waited:?}");
    }
}

#[test]
fn a_restart_whose_data_folder_goes_ends_at_once_and_does_not_make_it_again() {
    // While it waits for the lock.
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    let held = RunLock::take(&dirs.data, 41, "", &|_| Knowable::Known(true)).unwrap();
    fake.lets_go = Some((usize::MAX, held));
    fake.folder_goes = true;
    assert_eq!(ran(&mut fake, &[APART]).0, 1);
    assert_eq!(fake.did, Vec::<String>::new());
    assert_eq!(fake.now, LET_GO_LOOK);
    assert!(!dirs.data.exists());

    // While it waits for the host.
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    fake.back = None;
    fake.folder_goes = true;
    assert_eq!(ran(&mut fake, &[APART]).0, 1);
    assert_eq!(fake.did, ["relaunch"]);
    assert_eq!(fake.now, BACK_LOOK);
    assert!(!dirs.data.exists());

    // While the desktop quits: no host is started on it.
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    fake.desktop_open = true;
    fake.quits = false;
    fake.folder_goes = true;
    assert_eq!(ran(&mut fake, &[APART]).0, 1);
    assert_eq!(fake.did, ["ask the desktop to quit"]);
    assert!(!dirs.data.exists());
}

#[test]
fn it_refuses_while_an_update_runs() {
    let dirs = TestDirs::new();
    let _update = RunLock::take(&dirs.data, 41, "Downloading.", &|_| Knowable::Known(true))
        .expect("the update's run file");
    for given in [&[][..], &[ASK]] {
        let mut fake = Fake::new(&dirs.data);
        assert_eq!(ran(&mut fake, given).0, 1);
        assert_eq!(fake.did, Vec::<String>::new());
    }
}

#[test]
fn who_restarted_floti_is_left_for_the_next_host_once() {
    let dirs = TestDirs::new();
    let mut fake = Fake::new(&dirs.data);
    assert_eq!(ran(&mut fake, &[]).0, 0);
    assert_eq!(take_by(&dirs.data), None, "a person's restart names nobody");

    // What the host wrote before it started this one.
    leave_by(&dirs.data, Some(&By::Session(7)));
    assert_eq!(ran(&mut fake, &[APART]).0, 0);
    assert_eq!(take_by(&dirs.data), Some(By::Session(7)));
    assert_eq!(take_by(&dirs.data), None);
    // One that no host took is not told of a person's restart.
    leave_by(&dirs.data, Some(&By::Session(7)));
    assert_eq!(ran(&mut fake, &[]).0, 0);
    assert_eq!(take_by(&dirs.data), None);

    let shell = env(&[(TOKEN_VAR, "secret")]);
    let status = run(
        &Options::default(),
        &shell,
        &dirs.data,
        &mut fake,
        &mut Vec::new(),
    );
    assert_eq!(status, 0);
    assert_eq!(
        take_by(&dirs.data),
        Some(By::Token(hex_digest(b"secret"))),
        "the token itself is never written"
    );
}

#[test]
fn it_refuses_a_host_that_is_not_the_one_that_asked_or_the_sessions_own() {
    let dirs = TestDirs::new();
    let other = dirs.folder("another host");
    let launch = |data: &Path| data.join("launches").join("launch-1");
    let in_session =
        |data: &Path| env(&[(LAUNCH_DIR_ENV, launch(data).to_str().expect("a UTF-8 path"))]);
    let plain = Options::default();
    let of = |data: &Path| Options {
        of: Some(data.to_path_buf()),
        ..Options::default()
    };
    std::fs::create_dir_all(launch(&dirs.data)).unwrap();
    assert_eq!(belongs(&plain, &env(&[]), &dirs.data), Ok(()));
    assert_eq!(belongs(&plain, &in_session(&dirs.data), &dirs.data), Ok(()));
    assert!(belongs(&plain, &in_session(&other), &dirs.data).is_err());
    assert_eq!(
        belongs(&of(&dirs.data), &in_session(&other), &dirs.data),
        Ok(())
    );
    assert!(belongs(&of(&other), &env(&[]), &dirs.data).is_err());
}

#[test]
fn only_what_runs_under_this_hosts_keeper_ends_with_it() {
    let row = |pid, parent_pid, line: &str| ProcessRow {
        pid,
        parent_pid,
        name: "program".to_owned(),
        command_line: Some(line.to_owned()),
    };
    let rows = [
        row(1, 0, "init"),
        row(2, 1, "\"/opt/floti\" keeper \"/my data\" /run"),
        row(3, 2, "sh"),
        row(4, 3, "floti restart"),
        row(5, 1, "floti restart"),
        // A cycle, as a reused id can make one.
        row(6, 7, "a"),
        row(7, 6, "b"),
    ];
    let data = Path::new("/my data");
    assert!(in_the_keeper(&rows, 4, data));
    assert!(!in_the_keeper(&rows, 4, Path::new("/other")));
    assert!(!in_the_keeper(&rows, 4, Path::new("/my")));
    assert!(!in_the_keeper(&rows, 5, data));
    assert!(!in_the_keeper(&rows, 6, data));
}

#[test]
fn a_keeper_left_running_that_does_not_answer_may_hold_something() {
    let dirs = TestDirs::new();
    let folders = dirs.folders();
    let keeper = |data: &Path| ProcessRow {
        pid: 2,
        parent_pid: 1,
        name: "floti".to_owned(),
        command_line: Some(format!("floti keeper \"{}\" /run", data.display())),
    };
    let cannot_tell = |rows| {
        let ends = left_by_a_crash(&folders, rows);
        ends.iter().any(|end| end.key == Ends::CANNOT_TELL)
    };
    assert!(cannot_tell(Ok(vec![keeper(&folders.data)])));
    assert!(cannot_tell(Err(crate::Error::io(
        "list the processes",
        std::io::Error::other("refused")
    ))));
    assert!(!cannot_tell(Ok(vec![keeper(Path::new("/other"))])));
    assert!(!cannot_tell(Ok(Vec::new())));
}
