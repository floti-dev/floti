use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use floti_protocol::Knowable;

use super::{Cached, PRESENCE_DIR, reader, registry};
use crate::platform::file_holders::{FileHolders, Holder};
use crate::testkit::TestDirs;

const AGY: u32 = 30412;
const LIVE: &str = "6f1d2c3b-0000-4000-8000-0000000000a1";
const NO_PROMPT: &str = "6f1d2c3b-0000-4000-8000-0000000000a2";
const ENDED: &str = "6f1d2c3b-0000-4000-8000-0000000000a3";

/// Holders as a test says, by file name; a file it names nothing for is held
/// by nobody. Every question asked is counted.
#[derive(Default)]
struct Holders {
    by_file: HashMap<String, Knowable<Vec<Holder>>>,
    each: Mutex<u32>,
    together: Mutex<u32>,
    unknown: bool,
}

impl Holders {
    fn held(mut self, id: &str, pid: u32) -> Self {
        self.by_file.insert(
            format!("{id}.lock"),
            Knowable::Known(vec![Holder {
                pid,
                started: Some("134415426835582184".into()),
            }]),
        );
        self
    }

    fn calls(&self) -> (u32, u32) {
        (*self.together.lock().unwrap(), *self.each.lock().unwrap())
    }
}

impl FileHolders for Holders {
    fn holders(&self, path: &Path) -> Knowable<Vec<Holder>> {
        *self.each.lock().unwrap() += 1;
        if self.unknown {
            return Knowable::Unknown;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        self.by_file
            .get(&name)
            .cloned()
            .unwrap_or(Knowable::Known(Vec::new()))
    }

    fn any_held(&self, paths: &[&Path]) -> Knowable<bool> {
        *self.together.lock().unwrap() += 1;
        if self.unknown {
            return Knowable::Unknown;
        }
        Knowable::Known(paths.iter().any(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            matches!(self.by_file.get(&name), Some(Knowable::Known(by)) if !by.is_empty())
        }))
    }
}

/// A state root holding a presence lock for each of `ids`, the empty files
/// agy makes, beside the state agy keeps that the registry never reads.
fn state(dirs: &TestDirs, ids: &[&str]) -> PathBuf {
    let state = dirs.folder("agy state");
    let presence = state.join(PRESENCE_DIR);
    std::fs::create_dir_all(&presence).unwrap();
    for id in ids {
        std::fs::write(presence.join(format!("{id}.lock")), "").unwrap();
    }
    std::fs::create_dir_all(state.join("conversations")).unwrap();
    std::fs::write(
        state.join("conversations").join(format!("{LIVE}.db")),
        "not a database",
    )
    .unwrap();
    std::fs::write(state.join("antigravity-oauth-token"), "made-up-token-9f2e").unwrap();
    state
}

/// Every file under `dir`, with its size, in order.
fn listing(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                stack.push(path);
            } else {
                out.push((path.clone(), entry.metadata().unwrap().len()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn each_held_presence_lock_is_a_live_agy_keyed_by_its_conversation_and_an_unheld_one_is_not() {
    let dirs = TestDirs::new();
    let state = state(&dirs, &[LIVE, NO_PROMPT, ENDED]);
    let presence = state.join(PRESENCE_DIR);
    // Not presence locks: another file, and a folder named like one.
    std::fs::write(presence.join("notes.txt"), "").unwrap();
    std::fs::create_dir(presence.join("folder.lock")).unwrap();
    let holders = Holders::default().held(LIVE, AGY).held(NO_PROMPT, AGY + 1);

    let Knowable::Known(live) = registry(&state, &holders) else {
        panic!("a readable folder is known");
    };
    let keys: Vec<(&str, u32)> = live
        .iter()
        .map(|record| (record.key.as_str(), record.pid))
        .collect();
    assert_eq!(keys, [(LIVE, AGY), (NO_PROMPT, AGY + 1)]);
    let record = &live[0];
    assert_eq!(record.file, format!("{LIVE}.lock"));
    assert_eq!(record.conversation_id.as_deref(), Some(LIVE));
    assert!(!record.shared_process, "the holder is agy's own process");
    assert!(!record.details_pending);
    assert_eq!(record.proc_start.as_deref(), Some("134415426835582184"));
    assert_eq!(record.cwd, None, "no metadata names its folder");
    assert_eq!(
        record.started_at_ms, None,
        "a resume reopens the same file, so its age is not the process's"
    );
}

#[test]
fn reading_the_registry_writes_nothing_in_the_state_root() {
    let dirs = TestDirs::new();
    let state = state(&dirs, &[LIVE, ENDED]);
    let before = listing(&state);
    let holders = Holders::default().held(LIVE, AGY);
    let _ = registry(&state, &holders);
    assert_eq!(listing(&state), before);
}

#[test]
fn no_presence_folder_is_known_and_empty_and_an_os_that_cannot_say_is_unknown() {
    let dirs = TestDirs::new();
    let empty = dirs.folder("fresh state");
    assert_eq!(
        registry(&empty, &Holders::default()),
        Knowable::Known(Vec::new())
    );

    let state = state(&dirs, &[LIVE]);
    let cannot = Holders {
        unknown: true,
        ..Holders::default()
    };
    assert_eq!(registry(&state, &cannot), Knowable::Unknown);
}

#[test]
fn with_nothing_held_the_os_is_asked_once_and_no_file_on_its_own() {
    let dirs = TestDirs::new();
    let state = state(&dirs, &[LIVE, NO_PROMPT, ENDED]);
    let holders = Holders::default();
    assert_eq!(registry(&state, &holders), Knowable::Known(Vec::new()));
    assert_eq!(holders.calls(), (1, 0));
}

#[test]
fn the_registry_is_read_on_its_own_cadence_and_every_pass_between_reads_its_last_answer() {
    let dirs = TestDirs::new();
    let state = state(&dirs, &[LIVE, ENDED]);
    let holders = Arc::new(Holders::default().held(LIVE, AGY));
    let clock = Arc::new(Mutex::new(Instant::now()));
    let at = Arc::clone(&clock);
    let registry = Cached::with(
        reader(state, Arc::clone(&holders) as Arc<dyn FileHolders>),
        Duration::from_secs(3),
        Box::new(move || *at.lock().unwrap()),
        Box::new(|read| {
            read();
            true
        }),
    );

    let first = registry.get();
    assert!(matches!(&first, Knowable::Known(live) if live.len() == 1));
    assert_eq!(holders.calls(), (1, 2));
    // The activity pass runs every 750 ms; the OS is asked once in 3 s.
    for _ in 0..3 {
        *clock.lock().unwrap() += Duration::from_millis(750);
        assert_eq!(registry.get(), first);
    }
    assert_eq!(holders.calls(), (1, 2));
    *clock.lock().unwrap() += Duration::from_millis(750);
    assert_eq!(registry.get(), first);
    assert_eq!(holders.calls(), (2, 4));
}

#[test]
fn a_live_agy_is_in_the_folder_its_conversation_started_in_and_one_not_yet_named_is_unknown() {
    let dirs = TestDirs::new();
    let state = state(&dirs, &[LIVE, NO_PROMPT]);
    let started_in = dirs.folder("started in");
    let added = dirs.folder("an added folder");
    let uri = |path: &Path| url::Url::from_directory_path(path).unwrap().to_string();
    std::fs::create_dir_all(state.join("cache")).unwrap();
    // agy names the folder it started in first and every `--add-dir` after;
    // the second conversation has no entry yet.
    std::fs::write(
        state.join("cache").join("conversation_metadata.json"),
        serde_json::json!({
            "conversations": {
                LIVE.to_uppercase(): {
                    "summary": {
                        "ID": LIVE,
                        "WorkspaceURIs": [uri(&started_in), uri(&added)],
                    }
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    let holders = Holders::default().held(LIVE, AGY).held(NO_PROMPT, AGY + 1);

    let Knowable::Known(live) = registry(&state, &holders) else {
        panic!("a readable folder is known");
    };
    let folders: Vec<(&str, Option<PathBuf>)> = live
        .iter()
        .map(|record| (record.key.as_str(), record.cwd.as_ref().map(PathBuf::from)))
        .collect();
    assert_eq!(folders, [(LIVE, Some(started_in)), (NO_PROMPT, None)]);
}
