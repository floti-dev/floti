use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use floti_protocol::Knowable;
use rusqlite::Connection;

use super::{Cached, LOCKS_DIR, plain_path, reader, registry};
use crate::platform::file_holders::{FileHolders, Holder};
use crate::testkit::TestDirs;

const SERVER: u32 = 21016;
const OPEN: &str = "01a2b3c4-0000-7000-8000-00000000000a";
const FRESH: &str = "01a2b3c4-0000-7000-8000-00000000000b";
const LEFT: &str = "01a2b3c4-0000-7000-8000-00000000000c";
const HELPER: &str = "01a2b3c4-0000-7000-8000-00000000000d";

/// Holders as a test says, by file name; a file it names nothing for is held
/// by nobody. Every path asked is kept, file by file or in one question.
#[derive(Default)]
struct Holders {
    by_file: HashMap<String, Knowable<Vec<Holder>>>,
    asked: Mutex<Vec<PathBuf>>,
    asked_together: Mutex<Vec<Vec<PathBuf>>>,
}

impl Holders {
    fn held(mut self, thread: &str) -> Self {
        self.by_file.insert(
            format!("{thread}.lock"),
            Knowable::Known(vec![Holder {
                pid: SERVER,
                started: Some("134415426835582184".into()),
            }]),
        );
        self
    }

    /// How many questions it was asked: file by file, and together.
    fn calls(&self) -> (usize, usize) {
        (
            self.asked.lock().unwrap().len(),
            self.asked_together.lock().unwrap().len(),
        )
    }
}

impl FileHolders for Holders {
    fn any_held(&self, paths: &[&Path]) -> Knowable<bool> {
        self.asked_together
            .lock()
            .unwrap()
            .push(paths.iter().map(|path| path.to_path_buf()).collect());
        let mut any = false;
        for path in paths {
            let name = path.file_name().unwrap().to_str().unwrap();
            match self.by_file.get(name) {
                Some(Knowable::Unknown) => return Knowable::Unknown,
                Some(Knowable::Known(holders)) => any |= !holders.is_empty(),
                None => {}
            }
        }
        Knowable::Known(any)
    }

    fn holders(&self, path: &Path) -> Knowable<Vec<Holder>> {
        self.asked.lock().unwrap().push(path.to_owned());
        let name = path.file_name().unwrap().to_str().unwrap();
        self.by_file
            .get(name)
            .cloned()
            .unwrap_or(Knowable::Known(Vec::new()))
    }
}

/// A Codex config folder with a lock file for each of `threads`, Codex's own
/// coordination lock, and credentials beside them.
fn home(dirs: &TestDirs, threads: &[&str]) -> PathBuf {
    let home = dirs.root().join("codex home");
    let locks = home.join(LOCKS_DIR);
    std::fs::create_dir_all(&locks).unwrap();
    std::fs::write(locks.join(".coordination.lock"), "").unwrap();
    for thread in threads {
        std::fs::write(locks.join(format!("{thread}.lock")), "").unwrap();
    }
    std::fs::write(home.join("auth.json"), "{}").unwrap();
    std::fs::create_dir_all(home.join(".sandbox-secrets")).unwrap();
    home
}

/// `state_<n>.sqlite` under `home` in WAL mode, as Codex keeps it, with a
/// `threads` table in Codex 0.177.3's shape (the columns read, and the ones
/// never read) and `rows`: id, cwd, source. Open as Codex has it while it
/// runs, until the connection answered is dropped.
fn state(home: &Path, n: u32, rows: &[(&str, &str, &str)]) -> Connection {
    let db = Connection::open(home.join(format!("state_{n}.sqlite"))).unwrap();
    db.execute_batch(
        "PRAGMA journal_mode = WAL;
        CREATE TABLE threads (id TEXT PRIMARY KEY, rollout_path TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0, source TEXT NOT NULL, cwd TEXT NOT NULL,
            title TEXT NOT NULL DEFAULT '', cli_version TEXT NOT NULL DEFAULT '',
            first_user_message TEXT NOT NULL DEFAULT '', created_at_ms INTEGER, name TEXT,
            preview TEXT NOT NULL DEFAULT '');",
    )
    .unwrap();
    for (id, cwd, source) in rows {
        db.execute(
            "INSERT INTO threads (id, source, cwd, cli_version, created_at_ms, title, name, preview, first_user_message)
             VALUES (?1, ?2, ?3, '0.177.3', 1797069088000, 'TITLE', 'NAME', 'PREVIEW', 'FIRST')",
            (id, source, cwd),
        )
        .unwrap();
    }
    db
}

/// The names of the files in `folder`, sorted.
fn files_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_held_lock_is_a_live_session_keyed_by_its_thread_and_held_by_the_shared_server() {
    let dirs = TestDirs::new();
    let home = home(&dirs, &[OPEN, FRESH, LEFT, HELPER]);
    let _codex = state(
        &home,
        5,
        &[
            (OPEN, r"\\?\C:\work\api", "cli"),
            (LEFT, r"\\?\C:\work\left", "cli"),
            (
                HELPER,
                r"\\?\C:\work\api",
                r#"{"subagent":{"other":"guardian"}}"#,
            ),
        ],
    );
    // An older state database is not read.
    let _older = state(&home, 4, &[(FRESH, r"C:\old", "cli")]);
    let holders = Holders::default().held(OPEN).held(FRESH).held(HELPER);

    let Knowable::Known(live) = registry(&home, &holders) else {
        panic!("the registry could be read");
    };
    let keys: Vec<_> = live.iter().map(|record| record.key.as_str()).collect();
    // The one left unheld is not live, a sub-agent's thread is another
    // session's, and Codex's coordination lock is no thread.
    assert_eq!(keys, [OPEN, FRESH]);

    let open = &live[0];
    assert_eq!(open.file, format!("{OPEN}.lock"));
    assert_eq!(open.pid, SERVER);
    assert_eq!(open.proc_start.as_deref(), Some("134415426835582184"));
    assert!(open.shared_process);
    assert!(!open.details_pending);
    assert_eq!(open.conversation_id.as_deref(), Some(OPEN));
    assert_eq!(open.cwd.as_deref(), Some(r"C:\work\api"));
    assert_eq!(open.entrypoint.as_deref(), Some("cli"));
    assert_eq!(open.version.as_deref(), Some("0.177.3"));
    assert_eq!(open.started_at_ms, Some(1_797_069_088_000));
    // Codex's own name for it is a summary of the conversation: never read.
    assert_eq!(open.name, None);
    assert_eq!(open.activity, None);

    let fresh = &live[1];
    assert!(fresh.details_pending, "no row until its first message");
    assert_eq!(fresh.cwd, None);
    assert!(fresh.started_at_ms.is_some(), "from the lock file");

    let text = format!("{live:?}");
    for never in ["TITLE", "NAME", "PREVIEW", "FIRST"] {
        assert!(!text.contains(never), "{never} in {text}");
    }
    // Only the lock folder is asked about: no credential is opened or asked.
    let locks = home.join(LOCKS_DIR);
    for asked in holders.asked.lock().unwrap().iter() {
        assert_eq!(asked.parent(), Some(locks.as_path()), "{}", asked.display());
    }
}

#[test]
fn no_lock_folder_is_none_and_a_holder_that_cannot_be_asked_is_unknown() {
    let dirs = TestDirs::new();
    let empty = dirs.root().join("never ran");
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(
        registry(&empty, &Holders::default()),
        Knowable::Known(Vec::new())
    );

    let home = home(&dirs, &[OPEN]);
    let mut holders = Holders::default();
    holders
        .by_file
        .insert(format!("{OPEN}.lock"), Knowable::Unknown);
    assert_eq!(registry(&home, &holders), Knowable::Unknown);
}

#[test]
fn with_no_state_database_a_live_thread_has_an_unknown_folder_not_a_pending_one() {
    let dirs = TestDirs::new();
    let home = home(&dirs, &[OPEN]);
    let Knowable::Known(live) = registry(&home, &Holders::default().held(OPEN)) else {
        panic!("the registry could be read");
    };
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].cwd, None);
    assert!(!live[0].details_pending);
}

#[test]
fn a_long_path_folder_reads_as_a_person_writes_it() {
    assert_eq!(plain_path(r"\\?\C:\work"), r"C:\work");
    assert_eq!(plain_path(r"\\?\UNC\server\share\x"), r"\\server\share\x");
    assert_eq!(plain_path("/home/me/work"), "/home/me/work");
}

#[test]
fn a_state_database_codex_does_not_have_open_is_never_opened_and_nothing_appears_beside_it() {
    let dirs = TestDirs::new();
    let home = home(&dirs, &[OPEN]);
    // Codex wrote it and has ended: its WAL files went with it.
    drop(state(&home, 5, &[(OPEN, r"\\?\C:\work\api", "cli")]));
    let before = files_in(&home);
    assert!(
        !before.iter().any(|name| name.ends_with("-wal")),
        "{before:?}"
    );

    let Knowable::Known(live) = registry(&home, &Holders::default().held(OPEN)) else {
        panic!("the registry could be read");
    };
    assert_eq!(
        files_in(&home),
        before,
        "nothing is written into Codex's folder"
    );
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].cwd, None, "its folder is unknown, not read");
    assert!(!live[0].details_pending);
}

#[test]
fn with_nothing_held_the_os_is_asked_once_and_no_database_is_opened() {
    let dirs = TestDirs::new();
    let home = home(&dirs, &[OPEN, FRESH, LEFT]);
    let codex = state(&home, 5, &[(OPEN, r"\\?\C:\work\api", "cli")]);
    let holders = Holders::default();
    assert_eq!(registry(&home, &holders), Knowable::Known(Vec::new()));
    assert_eq!(holders.calls(), (0, 1), "one question, no file asked alone");
    assert_eq!(holders.asked_together.lock().unwrap()[0].len(), 3);
    drop(codex);
}

/// A registry read on a clock the test steps, each read run in place.
fn cached(home: &Path, holders: &Arc<Holders>, clock: &Arc<Mutex<Instant>>) -> Cached {
    let clock = Arc::clone(clock);
    Cached::with(
        reader(
            home.to_path_buf(),
            Arc::clone(holders) as Arc<dyn FileHolders>,
        ),
        Duration::from_secs(3),
        Box::new(move || *clock.lock().unwrap()),
        Box::new(|read| {
            read();
            true
        }),
    )
}

#[test]
fn the_registry_is_read_on_its_own_cadence_and_every_pass_between_reads_its_last_answer() {
    let dirs = TestDirs::new();
    let home = home(&dirs, &[OPEN, LEFT]);
    let _codex = state(&home, 5, &[(OPEN, r"\\?\C:\work\api", "cli")]);
    let holders = Arc::new(Holders::default().held(OPEN));
    let start = Instant::now();
    let clock = Arc::new(Mutex::new(start));
    let registry = cached(&home, &holders, &clock);
    let step = |by: Duration| *clock.lock().unwrap() += by;

    // The first pass reads it: one question, then each file.
    let first = registry.get();
    assert!(matches!(&first, Knowable::Known(live) if live.len() == 1));
    assert_eq!(holders.calls(), (2, 1));
    // Passes 750 ms apart within the cadence ask the OS nothing.
    for _ in 0..3 {
        step(Duration::from_millis(750));
        assert_eq!(registry.get(), first);
    }
    assert_eq!(holders.calls(), (2, 1));
    // Once the cadence has passed, the next pass reads it again.
    step(Duration::from_millis(750));
    assert_eq!(registry.get(), first);
    assert_eq!(holders.calls(), (4, 2));
}

#[test]
fn a_read_still_under_way_is_not_started_again_and_its_last_answer_stands() {
    let dirs = TestDirs::new();
    let home = home(&dirs, &[OPEN]);
    let holders = Arc::new(Holders::default().held(OPEN));
    let clock = Arc::new(Mutex::new(Instant::now()));
    let held: Arc<Mutex<Vec<crate::agent::lock_registry::Read>>> = Arc::default();
    let parked = Arc::clone(&held);
    let at = Arc::clone(&clock);
    let registry = Cached::with(
        reader(home.clone(), Arc::clone(&holders) as Arc<dyn FileHolders>),
        Duration::from_secs(3),
        Box::new(move || *at.lock().unwrap()),
        Box::new(move |read| {
            parked.lock().unwrap().push(read);
            true
        }),
    );
    let first = registry.get();
    assert_eq!(holders.calls(), (1, 1), "the first answer is read in place");

    *clock.lock().unwrap() += Duration::from_secs(4);
    assert_eq!(registry.get(), first, "the last answer, while one is read");
    *clock.lock().unwrap() += Duration::from_secs(4);
    assert_eq!(registry.get(), first);
    assert_eq!(held.lock().unwrap().len(), 1, "one read at a time");

    let read = held.lock().unwrap().pop().unwrap();
    read();
    assert_eq!(holders.calls(), (2, 2));
}
