//! What sessions changed, by records written as Claude Code writes them and
//! rows as the host keeps them.

use std::io::Write as _;

use serde_json::json;

use super::*;
use crate::agent::{ClaudeCodeBackend, claude_code::ClaudeCodeSettings};
use crate::platform::process_tree::Native as NativeTree;
use crate::session::{
    NewSessionRow, ParentLink, SessionExit, SessionId, SessionLedger, SessionOrigin,
};
use crate::testkit::TestDirs;

/// The id of the conversation called `name` here: Claude Code's are UUIDs.
fn id_of(name: &str) -> String {
    let sum = name
        .bytes()
        .fold(7_u64, |sum, byte| (sum * 31 + u64::from(byte)) % (1 << 40));
    format!("00000000-0000-4000-8000-{sum:012x}")
}

struct World {
    changed: ChangedBySession,
    clock: Arc<Mutex<Instant>>,
    records: PathBuf,
    project: PathBuf,
    /// Last: fields drop in order.
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let config_dir = dirs.home.join(".claude");
        let records = config_dir.join("projects").join("p");
        std::fs::create_dir_all(&records).unwrap();
        let store = Arc::new(Mutex::new(Store::open(&dirs.data).unwrap()));
        let project = dirs.folder("a project");
        let clock = Arc::new(Mutex::new(Instant::now()));
        Self {
            changed: changed_in(&store, config_dir, &dirs.home, &clock),
            clock,
            records,
            project,
            dirs,
        }
    }

    /// Nothing in memory, as after a restart.
    fn restart(&mut self) {
        self.changed = changed_in(
            &self.changed.store,
            self.dirs.home.join(".claude"),
            &self.dirs.home,
            &self.clock,
        );
    }

    fn pass(&self, time: Duration) {
        *lock(&self.clock) += time;
    }

    /// Whatever is read of `conversation` fails: a folder has its record's name.
    fn break_record(&self, conversation: &str) {
        std::fs::create_dir(self.record(conversation)).unwrap();
    }

    fn mend_record(&self, conversation: &str) {
        std::fs::remove_dir(self.record(conversation)).unwrap();
    }

    /// Writes over the record without its size and time changing, which only
    /// a read would tell.
    fn overwrite(&self, conversation: &str, from: &str, to: &str) {
        let record = self.record(conversation);
        let before = RecordStamp::of(&record).unwrap();
        let text = std::fs::read_to_string(&record).unwrap();
        std::fs::write(&record, text.replace(from, to)).unwrap();
        let options = std::fs::OpenOptions::new().write(true).open(&record);
        let file = options.unwrap();
        file.set_modified(before.modified.unwrap()).unwrap();
        drop(file);
        assert_eq!(RecordStamp::of(&record), Some(before));
    }

    fn start(
        &self,
        name: &str,
        cwd: &Path,
        parent: Option<(SessionId, Option<&str>)>,
    ) -> SessionId {
        self.changed
            .store
            .started(&NewSessionRow {
                name: name.to_owned(),
                cwd: cwd.to_path_buf(),
                argv: Vec::new(),
                conversation_id: Some(id_of(name)),
                backend: BackendId::claude_code(),
                origin: SessionOrigin {
                    parent: parent.map(|(session, command)| ParentLink {
                        session,
                        conversation_id: None,
                        name: name.to_owned(),
                        command: command.map(str::to_owned),
                        outlive: false,
                        can_start: true,
                        worktree: false,
                    }),
                    ..SessionOrigin::default()
                },
            })
            .unwrap()
    }

    fn end(&self, session: SessionId) {
        let exit = SessionExit {
            code: 0,
            signal: None,
        };
        self.changed.store.finished(session, &exit).unwrap();
    }

    fn worktree(&self, name: &str) -> PathBuf {
        let folder = self.project.join(".floti").join("worktrees").join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn record(&self, conversation: &str) -> PathBuf {
        self.records.join(format!("{}.jsonl", id_of(conversation)))
    }

    /// `conversation` puts `text` where the first line of `path` was, at
    /// second `at`.
    fn edits(&self, conversation: &str, id: &str, at: u64, path: &Path, text: &str) {
        let call = json!({
            "type": "assistant", "uuid": id,
            "timestamp": format!("2026-10-09T08:00:{at:02}.000Z"),
            "message": { "content": [{
                "type": "tool_use", "id": format!("call {id}"), "name": "Edit",
                "input": { "file_path": path },
            }] },
        });
        let result = json!({
            "type": "user", "uuid": format!("{id} done"),
            "timestamp": format!("2026-10-09T08:00:{at:02}.500Z"),
            "message": { "content": [{
                "type": "tool_result", "tool_use_id": format!("call {id}"), "content": "ok",
            }] },
            "toolUseResult": {
                "filePath": path,
                "structuredPatch": [{
                    "oldStart": 1, "newStart": 1, "lines": ["-before", format!("+{text}")],
                }],
            },
        });
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.record(conversation))
            .unwrap();
        writeln!(file, "{call}\n{result}").unwrap();
    }

    fn open(&self, session: SessionId) -> Listing {
        let session = session.0.unsigned_abs();
        self.changed.listing(session, &Arc::default()).unwrap()
    }

    /// The list once every record is read, and how many looks read one.
    fn whole(&self, listing: &mut Listing) -> usize {
        self.changed.look_at(listing, MayRead::Nothing).unwrap();
        let mut reads = 0;
        while !listing.told.whole {
            self.changed.look_at(listing, MayRead::One).unwrap();
            reads += 1;
        }
        reads
    }

    fn page(&self, session: SessionId, path: &Path, before: Option<&str>) -> FileEditsPage {
        let request = FileEditsRequest {
            host_session_id: session.0.unsigned_abs(),
            path: path.display().to_string(),
            before: before.map(str::to_owned),
            limit: 2,
        };
        self.changed.edits(&request, |_| None).unwrap()
    }
}

fn changed_in(
    store: &Arc<Mutex<Store>>,
    config_dir: PathBuf,
    home: &Path,
    clock: &Arc<Mutex<Instant>>,
) -> ChangedBySession {
    let clock = Arc::clone(clock);
    let settings = ClaudeCodeSettings {
        search_first: Vec::new(),
        program: "claude".into(),
        leading_args: Vec::new(),
        config_dir,
        pass_config_dir: true,
        sign_in_var: None,
    };
    ChangedBySession {
        store: Arc::clone(store),
        backends: vec![Arc::new(ClaudeCodeBackend::new(
            settings,
            Arc::new(NativeTree),
        ))],
        home: Some(home.to_path_buf()),
        followed: Box::new(|_, _, _| None),
        readings: Arc::default(),
        reading: Mutex::default(),
        now: Box::new(move || *lock(&clock)),
    }
}

/// Each file told: its name, lines added and the child that changed it last.
fn told(listing: &Listing) -> Vec<(&str, u32, Option<&str>)> {
    let files = listing.told.files.iter();
    files
        .map(|file| (file.name.as_str(), file.added, file.child.as_deref()))
        .collect()
}

#[test]
fn each_file_is_listed_once_by_its_path_in_the_project_whoever_below_changed_it() {
    let world = World::new();
    let lead = world.start("lead", &world.project, None);
    let (one, two) = (world.worktree("one"), world.worktree("two"));
    let builder = world.start("builder", &one, Some((lead, None)));
    let helper = world.start("helper", &two, Some((builder, None)));
    let command = world.start("tests", &world.project, Some((lead, Some("pnpm test"))));
    world.start("stranger", &world.project, None);
    world.edits("lead", "a", 1, &world.project.join("src").join("a.ts"), "1");
    world.edits("builder", "b", 2, &one.join("src").join("a.ts"), "2");
    world.edits("helper", "c", 3, &two.join("src").join("c.ts"), "3");
    world.edits("lead", "d", 4, &world.dirs.home.join("notes.md"), "4");
    let elsewhere = world.dirs.root().join("else where.txt");
    world.edits("lead", "e", 5, &elsewhere, "5");
    world.edits("tests", "f", 6, &world.project.join("no.ts"), "6");
    world.edits("stranger", "g", 7, &world.project.join("no.ts"), "7");
    world.end(helper);
    world.end(command);

    let mut listing = world.open(lead);
    world.whole(&mut listing);
    assert_eq!(
        told(&listing),
        [
            (elsewhere.to_str().unwrap(), 1, None),
            ("~/notes.md", 1, None),
            ("src/c.ts", 1, Some("helper")),
            ("src/a.ts", 2, Some("builder")),
        ]
    );
    let [.., last] = &listing.told.files[..] else {
        panic!("files");
    };
    let in_project = world.project.join("src").join("a.ts");
    assert_eq!(last.path, in_project.display().to_string());
    let in_worktree = one.join("src").join("a.ts").display().to_string();
    assert_eq!(
        last.file,
        Some(in_worktree),
        "it is there until it is merged"
    );

    // The worktree goes, and its files are the project's.
    std::fs::remove_dir_all(&one).unwrap();
    let event = world.changed.look_at(&mut listing, MayRead::One).unwrap();
    let event = event.expect("a change");
    assert_eq!(event.files.len(), 1);
    assert_eq!(event.files[0].file, None);
    // A child's own view holds what is below it.
    let mut listing = world.open(builder);
    world.whole(&mut listing);
    assert_eq!(
        told(&listing),
        [("src/c.ts", 1, Some("helper")), ("src/a.ts", 1, None)]
    );
}

/// Another follower may begin to read a record anew just after it was read
/// whole here.
#[test]
fn a_record_of_which_only_the_end_is_read_is_not_taken_for_what_it_changed() {
    let world = World::new();
    let lead = world.start("lead", &world.project, None);
    // Of a record over 4 MB the end is read first.
    let long = "word ".repeat(2_000);
    for n in 0..500 {
        world.edits(
            "lead",
            &format!("e{n}"),
            1,
            &world.project.join("a.ts"),
            &long,
        );
    }
    world.end(lead);
    let mut listing = world.open(lead);
    world
        .changed
        .look_at(&mut listing, MayRead::Nothing)
        .unwrap();
    let key = (BackendId::claude_code(), id_of("lead"));
    let member = &listing.family.members[0];
    let record = listing.records.get_mut(&key).unwrap();
    let backend = world.changed.backend(&key.0).unwrap();
    let mut tail = world.changed.readings.look_in(backend, key.1.clone());
    tail.read_latest().unwrap();
    record.tail = Some(tail);

    let looked = world
        .changed
        .read(Ok(Found::Same), record, &key, member, false);
    assert!(looked.waits && !looked.changed);
    assert!(!record.settled && !record.kept);
    assert_eq!(record.stamp, None);

    world.whole(&mut listing);
    assert_eq!(told(&listing), [("a.ts", 500, None)]);
}

#[test]
fn a_file_that_moved_is_one_file_and_one_made_and_deleted_is_none() {
    let world = World::new();
    let lead = world.start("lead", &world.project, None);
    let touched = |path: &str, change, moved_to: Option<&str>| Touched {
        path: path.to_owned(),
        change,
        moved_to: moved_to.map(str::to_owned),
        added: 1,
        removed: 1,
    };
    let changes = [
        touched("old.ts", EditChange::Changed, None),
        touched("made.ts", EditChange::Added, None),
        touched("old.ts", EditChange::Moved, Some("new.ts")),
        touched("made.ts", EditChange::Deleted, None),
        touched("was.ts", EditChange::Deleted, None),
    ];
    let changes: Vec<Change> = (0..)
        .zip(changes)
        .map(|(at, edit)| Change {
            block: format!("{at}"),
            at,
            edits: vec![edit],
        })
        .collect();
    let mut listing = world.open(lead);
    world.whole(&mut listing);
    let key = (BackendId::claude_code(), id_of("lead"));
    let record = listing.records.get_mut(&key).unwrap();
    record.set(None, changes, &world.project);
    let (files, _) = listing.files(None);
    let files: Vec<_> = files
        .iter()
        .map(|file| (file.name.as_str(), file.added, file.deleted))
        .collect();
    assert_eq!(files, [("was.ts", 1, true), ("new.ts", 2, false)]);
    let fold = listing.fold();
    let moved = Place::of("new.ts", &world.project);
    assert_eq!(
        fold[moved.key.as_str()].edits.len(),
        2,
        "from before it moved too"
    );
}

#[test]
fn an_ended_sessions_record_is_read_once_and_one_at_a_time_and_not_again_after_a_restart() {
    let mut world = World::new();
    let lead = world.start("lead", &world.project, None);
    for (name, at) in [("first", 1), ("second", 2)] {
        let child = world.start(name, &world.project, Some((lead, None)));
        let file = world.project.join(format!("{name}.ts"));
        world.edits(name, name, at, &file, "1");
        world.end(child);
    }
    let unrecorded = world.start("unrecorded", &world.project, Some((lead, None)));
    world.end(unrecorded);
    world.end(lead);

    let mut listing = world.open(lead);
    world
        .changed
        .look_at(&mut listing, MayRead::Nothing)
        .unwrap();
    assert_eq!((told(&listing), listing.told.whole), (Vec::new(), false));
    let mut lengths = Vec::new();
    while !listing.told.whole {
        world.changed.look_at(&mut listing, MayRead::One).unwrap();
        lengths.push(told(&listing).len());
    }
    // The session itself, which has no record, then the latest below it.
    assert_eq!(lengths, [0, 0, 1, 2]);

    world.overwrite("second", "second.ts", "unread.ts");
    world.restart();
    let mut listing = world.open(lead);
    assert_eq!(world.whole(&mut listing), 0);
    let both = [
        ("second.ts", 1, Some("second")),
        ("first.ts", 1, Some("first")),
    ];
    assert_eq!(told(&listing), both);

    // What was read stands when the record goes, and it is looked for once.
    std::fs::remove_file(world.record("second")).unwrap();
    world.restart();
    let mut listing = world.open(lead);
    assert_eq!(world.whole(&mut listing), 1);
    assert_eq!(told(&listing), both);
    world.restart();
    let mut listing = world.open(lead);
    assert_eq!(world.whole(&mut listing), 0);
    assert_eq!(told(&listing), both);
}

#[test]
fn what_a_running_session_changes_comes_as_it_is_recorded_and_is_kept_once_it_rests() {
    let mut world = World::new();
    let lead = world.start("lead", &world.project, None);
    let file = world.project.join("a.ts");
    world.edits("lead", "a", 1, &file, "1");
    let mut listing = world.open(lead);
    world.whole(&mut listing);
    assert_eq!(told(&listing), [("a.ts", 1, None)]);
    let look = |listing: &mut Listing| world.changed.look_at(listing, MayRead::Nothing).unwrap();
    assert_eq!(look(&mut listing), None);

    world.edits("lead", "b", 2, &file, "2");
    let event = look(&mut listing).expect("a change");
    assert_eq!((event.files[0].added, event.gone.len()), (2, 0));
    let key = (BackendId::claude_code(), id_of("lead"));
    let is_kept = || {
        let store = world.changed.store();
        kept(store.connection(), &key).unwrap().is_some()
    };
    assert!(!is_kept());
    for _ in 0..QUIET_LOOKS {
        look(&mut listing);
    }
    assert!(is_kept());

    // The last of it is read when it ends.
    world.edits("lead", "c", 3, &file, "3");
    world.end(lead);
    look(&mut listing);
    assert_eq!(told(&listing), [("a.ts", 3, None)]);
    world.restart();
    assert_eq!(world.whole(&mut world.open(lead)), 0);
}

#[test]
fn a_followed_conversation_is_not_read_beside_its_reader() {
    let mut world = World::new();
    let lead = world.start("lead", &world.project, None);
    let path = world.project.join("a.ts").display().to_string();
    let stamp = |len| RecordStamp {
        file: "record".into(),
        len,
        modified: None,
    };
    world.changed.followed = Box::new(move |_, conversation, held| {
        assert_eq!(conversation, id_of("lead"));
        let change = Change {
            block: "a".to_owned(),
            at: 1,
            edits: vec![Touched {
                path: path.clone(),
                change: EditChange::Changed,
                moved_to: None,
                added: 4,
                removed: 0,
            }],
        };
        Some((held != Some(&stamp(1))).then(|| (stamp(1), vec![change])))
    });
    let mut listing = world.open(lead);
    assert_eq!(world.whole(&mut listing), 0);
    assert_eq!(told(&listing), [("a.ts", 4, None)]);
}

#[test]
fn a_files_edits_come_latest_first_in_pages_and_hold_when_the_worktree_is_gone() {
    let world = World::new();
    let lead = world.start("lead", &world.project, None);
    let worktree = world.worktree("builder");
    let builder = world.start("builder", &worktree, Some((lead, None)));
    let (file, in_worktree) = (world.project.join("a.ts"), worktree.join("a.ts"));
    world.edits("lead", "a", 1, &file, "one");
    world.edits("builder", "b", 2, &in_worktree, "two");
    world.edits("builder", "other", 3, &worktree.join("b.ts"), "no");
    world.edits("lead", "c", 4, &file, "three");
    world.end(builder);
    std::fs::remove_dir_all(&worktree).unwrap();

    let line = |edit: &RecordedEdit| {
        assert_eq!(edit.edit.path, file.display().to_string());
        (edit.session.clone(), edit.edit.hunks[0].lines[1].clone())
    };
    let said = |session: &str, line: &str| (session.to_owned(), line.to_owned());
    // However the file is named.
    let page = world.page(lead, &in_worktree, None);
    let lines: Vec<_> = page.edits.iter().map(line).collect();
    assert_eq!(lines, [said("lead", "+three"), said("builder", "+two")]);
    assert_eq!((page.lost, page.edits[1].at % 60_000), (0, 2_000));
    let page = world.page(lead, &file, page.earlier.as_deref());
    let lines: Vec<_> = page.edits.iter().map(line).collect();
    assert_eq!(lines, [said("lead", "+one")]);
    assert_eq!(page.earlier, None);

    // An edit no record holds is counted, and the others are told.
    std::fs::remove_file(world.record("builder")).unwrap();
    let page = world.page(lead, &file, None);
    assert_eq!((page.edits.len(), page.lost), (1, 1));
    let request = FileEditsRequest {
        host_session_id: lead.0.unsigned_abs(),
        path: world.project.join("untouched.ts").display().to_string(),
        before: None,
        limit: 2,
    };
    assert!(world.changed.edits(&request, |_| None).is_err());
}

#[test]
fn a_session_brought_back_is_one_session_with_what_it_did_before() {
    let world = World::new();
    let first = world.start("first", &world.project, None);
    let child = world.start("child", &world.project, Some((first, None)));
    world.edits("first", "a", 1, &world.project.join("a.ts"), "1");
    world.edits("child", "b", 2, &world.project.join("b.ts"), "1");
    world.end(child);
    world.end(first);
    let again = world.start("again", &world.project, None);
    let store = world.changed.store();
    let threads = "UPDATE sessions SET thread = 'one' WHERE id IN (?1, ?2)";
    store
        .connection()
        .execute(threads, [first.0, again.0])
        .unwrap();
    drop(store);
    world.edits("again", "c", 3, &world.project.join("a.ts"), "1");
    // A fork begins with what it was forked from.
    world.edits("again", "a", 1, &world.project.join("a.ts"), "1");
    let mut listing = world.open(again);
    world.whole(&mut listing);
    assert_eq!(
        told(&listing),
        [("a.ts", 2, None), ("b.ts", 1, Some("child"))]
    );
}

#[test]
fn a_record_that_cannot_be_read_is_counted_and_tried_again_further_and_further_apart() {
    let world = World::new();
    let lead = world.start("lead", &world.project, None);
    for name in ["good", "bad"] {
        let child = world.start(name, &world.project, Some((lead, None)));
        world.end(child);
    }
    world.end(lead);
    world.edits("good", "a", 1, &world.project.join("a.ts"), "1");
    world.break_record("bad");
    let state = |listing: &Listing| {
        let told = &listing.told;
        (told.files.len(), told.whole, told.unread)
    };
    let look = |listing: &mut Listing| world.changed.look_at(listing, MayRead::One).unwrap();

    let mut listing = world.open(lead);
    world.whole(&mut listing);
    assert_eq!(state(&listing), (1, true, 1));
    // The next try fails too, and the one after it is as far again.
    world.pass(RETRY_FIRST);
    assert_eq!(look(&mut listing), None);
    world.mend_record("bad");
    world.edits("bad", "b", 2, &world.project.join("b.ts"), "1");
    world.pass(RETRY_FIRST);
    assert_eq!(look(&mut listing), None, "it is not due");
    world.pass(RETRY_FIRST);
    let reading = lock(&world.changed.reading);
    assert_eq!(look(&mut listing), None, "nothing waits on it");
    drop(reading);
    let event = look(&mut listing).expect("a change");
    assert_eq!((event.files.len(), event.whole, event.unread), (1, true, 0));
    assert_eq!(state(&listing), (2, true, 0));
}

#[test]
fn a_file_the_followed_list_has_not_reached_is_looked_for_beside_it() {
    let world = World::new();
    let lead = world.start("lead", &world.project, None);
    for name in ["first", "second", "third"] {
        let child = world.start(name, &world.project, Some((lead, None)));
        world.end(child);
    }
    world.end(lead);
    let file = |name: &str| world.project.join(name);
    world.edits("first", "a", 1, &file("a.ts"), "1");
    world.edits("second", "b", 2, &file("b.ts"), "1");
    world.break_record("third");
    let ask = |listing: &Listing, name: &str| {
        let request = FileEditsRequest {
            host_session_id: lead.0.unsigned_abs(),
            path: file(name).display().to_string(),
            before: None,
            limit: 2,
        };
        world.changed.edits(&request, |page| Some(page(listing)))
    };

    let mut listing = world.open(lead);
    world
        .changed
        .look_at(&mut listing, MayRead::Nothing)
        .unwrap();
    assert!(!listing.told.whole);
    assert_eq!(ask(&listing, "b.ts").unwrap().edits[0].session, "second");
    let unknown = ask(&listing, "none.ts").unwrap_err();
    assert_eq!(unknown, "1 session couldn’t be read.");
    // What was read beside the list is not read again for it.
    world.overwrite("first", "a.ts", "z.ts");
    world.whole(&mut listing);
    assert_eq!(
        told(&listing),
        [("b.ts", 1, Some("second")), ("a.ts", 1, Some("first"))]
    );
    assert_eq!(ask(&listing, "none.ts").unwrap_err(), unknown);

    world.mend_record("third");
    world.pass(RETRY_FIRST);
    world.changed.look_at(&mut listing, MayRead::One).unwrap();
    let changed_not = ask(&listing, "none.ts").unwrap_err();
    assert_eq!(changed_not, "This session has not changed this file.");
}

#[test]
fn rows_that_could_not_be_read_are_read_at_the_next_look() {
    let world = World::new();
    let lead = world.start("lead", &world.project, None);
    let mut listing = world.open(lead);
    let rename = |from: &str, to: &str| {
        let store = world.changed.store();
        let renamed = format!("ALTER TABLE {from} RENAME TO {to}");
        store.connection().execute(&renamed, []).unwrap();
    };
    rename("session_changes", "away");
    let look = |listing: &mut Listing| world.changed.look_at(listing, MayRead::Nothing);
    assert!(look(&mut listing).is_err());
    assert_eq!(listing.read_at, None);
    rename("away", "session_changes");
    look(&mut listing).unwrap();
    assert_eq!(listing.records.len(), 1);
}
