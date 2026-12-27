//! A session's row read back as the protocol's record: a child names its
//! parent and its agent, a session with neither says none.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use floti_protocol::BackendId;
use rusqlite::params;

use super::*;
use crate::session::{NewSessionRow, ParentLink, SessionOrigin};
use crate::testkit::{PATIENCE, TestDirs};

struct World {
    store: Mutex<Store>,
    /// Last: fields drop in order, and the folder goes only once the store is closed.
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let store = Mutex::new(Store::open(&dirs.data).unwrap());
        Self { store, dirs }
    }

    fn start(&self, name: &str, parent: Option<ParentLink>) -> SessionId {
        self.start_as(name, parent, None)
    }

    /// A session started as `agent`, by its parent or by a person.
    fn start_as(&self, name: &str, parent: Option<ParentLink>, agent: Option<&str>) -> SessionId {
        let row = NewSessionRow {
            name: name.to_owned(),
            cwd: self.dirs.folder("work"),
            argv: vec!["--name".to_owned(), name.to_owned()],
            conversation_id: Some(format!("conversation-of-{name}")),
            backend: BackendId::claude_code(),
            origin: SessionOrigin {
                parent,
                agent: agent.map(str::to_owned),
                ..SessionOrigin::default()
            },
        };
        self.store.started(&row).unwrap()
    }

    fn record(&self, id: SessionId) -> SessionRecord {
        read_record(&self.store.lock().unwrap(), id).unwrap()
    }

    fn execute(&self, sql: &str, id: SessionId) {
        self.store
            .lock()
            .unwrap()
            .connection()
            .execute(sql, params![id.0])
            .unwrap();
    }
}

fn link(parent: SessionId, name: &str) -> ParentLink {
    ParentLink {
        session: parent,
        conversation_id: Some("conversation-of-lead".to_owned()),
        name: name.to_owned(),
        command: None,
        outlive: false,
        can_start: false,
        worktree: false,
    }
}

#[test]
fn a_childs_record_says_whether_it_outlives_its_parent_and_the_mode_it_was_launched_in() {
    let world = World::new();
    let parent = world.start("lead", None);
    let keeps_going = ParentLink {
        outlive: true,
        ..link(parent, "builder")
    };
    let child = world.start("lead-builder", Some(keeps_going));
    let ends_with_it = world.start("lead-reviewer", Some(link(parent, "reviewer")));
    world.execute(
        &format!(
            "UPDATE sessions SET permission_mode = '{}' WHERE id = ?1",
            permission_mode_name(PermissionMode::Plan)
        ),
        child,
    );

    let child = world.record(child);
    assert!(child.outlive);
    assert_eq!(child.permission_mode, Some(PermissionMode::Plan));

    // A child that ends with its parent, and a session launched with no mode,
    // say neither.
    let ends_with_it = world.record(ends_with_it);
    assert!(!ends_with_it.outlive);
    assert_eq!(ends_with_it.permission_mode, None);
    assert_eq!(world.record(parent).permission_mode, None);
}

#[test]
fn a_profile_row_keeps_remote_control_only_when_it_is_on() {
    let world = World::new();
    let store = world.store.lock().unwrap();
    let insert = |name: &str, remote_control: Option<bool>| {
        store
            .connection()
            .execute(
                "INSERT INTO profiles (name, root, remote_control) VALUES (?1, 'C:\\work', ?2)",
                params![name, remote_control],
            )
            .unwrap();
        store.connection().last_insert_rowid()
    };
    let on = insert("on", Some(true));
    let off = insert("off", Some(false));
    let unset = insert("unset", None);

    let read = |id: i64| {
        read_profile(&store, u64::try_from(id).unwrap())
            .unwrap()
            .unwrap()
            .remote_control
    };
    assert_eq!(read(on), Some(true));
    assert_eq!(read(off), None);
    assert_eq!(read(unset), None);
}

#[test]
fn a_childs_record_names_its_parent_by_row_and_name_and_carries_its_agent() {
    let world = World::new();
    let parent = world.start("lead", None);
    let child = world.start_as(
        "lead-reviewer",
        Some(link(parent, "reviewer")),
        Some("reviewer"),
    );

    let child = world.record(child);
    assert_eq!(child.parent_id, Some(parent.0 as u64));
    assert_eq!(child.parent_name.as_deref(), Some("lead"));
    assert_eq!(child.agent.as_deref(), Some("reviewer"));
}

#[test]
fn a_command_childs_record_carries_its_command_and_once_it_exited_its_exit_code() {
    let world = World::new();
    let parent = world.start("lead", None);
    let mut running = link(parent, "tests");
    running.command = Some("pnpm test --filter core".to_owned());
    let child = world.start("lead-tests", Some(running));

    let record = world.record(child);
    assert_eq!(record.command.as_deref(), Some("pnpm test --filter core"));
    assert_eq!(record.agent, None);
    assert_eq!(record.exit_code, None, "still running: no code yet");

    world
        .store
        .finished(
            child,
            &SessionExit {
                code: 3,
                signal: None,
            },
        )
        .unwrap();
    let record = world.record(child);
    assert_eq!(record.command.as_deref(), Some("pnpm test --filter core"));
    assert_eq!(record.exit_code, Some(3));
    assert_eq!(record.status, SessionStatus::Exited);
}

#[test]
fn a_command_that_exited_above_i32_is_listed_and_told_as_the_signed_code_powershell_says() {
    // Windows reports 0xC0000005 as a u32; the ledger keeps it as given in an
    // i64 column, and a row an earlier build wrote reads the same value.
    let world = World::new();
    let parent = world.start("lead", None);
    let mut running = link(parent, "tests");
    running.command = Some("pnpm test".to_owned());
    let child = world.start("lead-tests", Some(running));
    world.store.finished(child, &exit(0xC000_0005)).unwrap();
    let column: i64 = world
        .store
        .lock()
        .unwrap()
        .connection()
        .query_row(
            "SELECT exit_code FROM sessions WHERE id = ?1",
            [child.0],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        column, 3_221_225_477,
        "the row holds the code as the OS gave it"
    );

    let record = world.record(child);
    assert_eq!(record.exit_code, Some(-1_073_741_819));
    // A 2.0 reader reads the same number: the field is a signed 32-bit one.
    let json = serde_json::to_value(&record).unwrap();
    assert_eq!(json["exitCode"], -1_073_741_819);

    let largest = world.start("lead-all", None);
    world.store.finished(largest, &exit(u32::MAX)).unwrap();
    assert_eq!(world.record(largest).exit_code, Some(-1));
}

#[test]
fn an_agent_childs_record_and_a_session_started_by_a_person_carry_no_command() {
    let world = World::new();
    let parent = world.start("lead", None);
    let child = world.start("lead-reviewer", Some(link(parent, "reviewer")));
    assert_eq!(world.record(child).command, None);
    assert_eq!(world.record(parent).command, None);

    // A blank column reads as none, as a blank agent does.
    world.execute("UPDATE sessions SET command = '  ' WHERE id = ?1", child);
    assert_eq!(world.record(child).command, None);
}

#[test]
fn a_session_started_by_a_person_carries_no_parent_and_no_agent() {
    let world = World::new();
    let alone = world.record(world.start("alone", None));
    assert_eq!(alone.parent_id, None);
    assert_eq!(alone.parent_name, None);
    assert_eq!(alone.agent, None);
}

#[test]
fn a_parents_label_is_the_name_its_child_shows_and_clearing_it_shows_the_name_again() {
    let world = World::new();
    let parent = world.start("lead", None);
    let child = world.start("lead-reviewer", Some(link(parent, "reviewer")));

    set_label(&world.store.lock().unwrap(), parent, Some("PR review")).unwrap();
    assert_eq!(
        world.record(child).parent_name.as_deref(),
        Some("PR review")
    );

    set_label(&world.store.lock().unwrap(), parent, Some("")).unwrap();
    assert_eq!(world.record(child).parent_name.as_deref(), Some("lead"));
}

#[test]
fn a_child_keeps_naming_its_parent_after_the_parent_ended_and_what_the_row_keeps_for_the_link() {
    let world = World::new();
    let parent = world.start("lead", None);
    let mut kept = link(parent, "reviewer");
    kept.outlive = true;
    kept.can_start = true;
    let child = world.start("lead-reviewer", Some(kept));

    world
        .store
        .finished(
            parent,
            &SessionExit {
                code: 0,
                signal: None,
            },
        )
        .unwrap();
    let record = world.record(child);
    assert_eq!(record.parent_id, Some(parent.0 as u64));
    assert_eq!(record.parent_name.as_deref(), Some("lead"));

    let (name, conversation, outlive, can_start): (String, String, bool, bool) = world
        .store
        .lock()
        .unwrap()
        .connection()
        .query_row(
            "SELECT child_name, parent_conversation_id, outlive, can_start \
             FROM sessions WHERE id = ?1",
            [child.0],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(name, "reviewer");
    assert_eq!(conversation, "conversation-of-lead");
    assert!(outlive && can_start);
}

#[test]
fn a_session_without_a_link_keeps_the_defaults_for_outlive_and_can_start() {
    let world = World::new();
    let alone = world.start("alone", None);
    let (outlive, can_start, child_name): (bool, bool, Option<String>) = world
        .store
        .lock()
        .unwrap()
        .connection()
        .query_row(
            "SELECT outlive, can_start, child_name FROM sessions WHERE id = ?1",
            [alone.0],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert!(!outlive && !can_start);
    assert_eq!(child_name, None);
}

fn exit(code: u32) -> SessionExit {
    SessionExit { code, signal: None }
}

#[test]
fn a_session_the_host_ends_reads_stopped_before_its_program_exits_and_one_that_exits_by_itself_does_not()
 {
    let world = World::new();
    let stopped = world.start("stopped", None);
    let alone = world.start("alone", None);
    assert!(!world.record(stopped).stopped);

    // Marked while it still runs, so the exit that follows is the host's doing.
    world.store.ending(stopped);
    let marked = world.record(stopped);
    assert_eq!(marked.status, SessionStatus::Running);
    assert!(marked.stopped);

    world.store.finished(stopped, &exit(143)).unwrap();
    world.store.finished(alone, &exit(0)).unwrap();
    assert!(world.record(stopped).stopped);
    assert_eq!(world.record(stopped).status, SessionStatus::Exited);
    assert!(!world.record(alone).stopped);
    assert_eq!(world.record(alone).exit_code, Some(0));
}

#[test]
fn ending_a_session_that_already_ended_marks_nothing() {
    let world = World::new();
    let done = world.start("done", None);
    world.store.finished(done, &exit(0)).unwrap();
    world.store.ending(done);
    assert!(!world.record(done).stopped);
}

#[test]
fn a_deliberate_stop_records_each_row_exited_and_stopped_and_leaves_an_ended_row_alone() {
    let world = World::new();
    let running = world.start("running", None);
    let done = world.start("done", None);
    world.store.finished(done, &exit(0)).unwrap();

    record_stopped(
        &world.store.lock().unwrap(),
        &[running, done],
        StoppedBy::Floti,
    )
    .unwrap();
    let record = world.record(running);
    assert_eq!(record.status, SessionStatus::Exited);
    assert!(record.stopped);
    assert_eq!(record.ended_by, Some(EndedBy::Floti));
    assert!(!world.record(done).stopped);
    assert_eq!(world.record(done).ended_by, Some(EndedBy::Exited));
}

#[test]
fn a_record_says_how_its_session_ended_and_who_stopped_it_once_it_has_exited() {
    let world = World::new();
    let by_itself = world.start("by-itself", None);
    let parent = world.start("lead", None);
    let stopped_by_parent = world.start("lead-victim", Some(link(parent, "victim")));
    let stopped_by_floti = world.start("lead-follower", Some(link(parent, "follower")));
    let stopped_by_person = world.start("by-a-person", None);
    let unnamed = world.start("unnamed", None);
    let lost = world.start("lost", None);

    let stop = |id: SessionId, by: Option<StoppedBy>| {
        if let Some(by) = by {
            record_stopping(&world.store.lock().unwrap(), id, by, false).unwrap();
        }
        // Nothing is said of a session until it has ended.
        assert_eq!(world.record(id).ended_by, None);
        world.store.ending(id);
        world.store.finished(id, &exit(1)).unwrap();
    };
    world.store.finished(by_itself, &exit(2)).unwrap();
    stop(stopped_by_parent, Some(StoppedBy::Parent));
    stop(stopped_by_floti, Some(StoppedBy::Floti));
    stop(stopped_by_person, Some(StoppedBy::Person));
    // A stop nobody named is a person's.
    stop(unnamed, None);
    record_lost(&world.store.lock().unwrap(), lost).unwrap();

    let by_itself = world.record(by_itself);
    assert_eq!(by_itself.ended_by, Some(EndedBy::Exited));
    assert_eq!(by_itself.exit_code, Some(2));
    for (id, by) in [
        (stopped_by_parent, EndedBy::Parent),
        (stopped_by_floti, EndedBy::Floti),
        (stopped_by_person, EndedBy::Person),
        (unnamed, EndedBy::Person),
    ] {
        let record = world.record(id);
        assert!(record.stopped, "{by:?}");
        assert_eq!(record.ended_by, Some(by));
    }
    assert_eq!(world.record(lost).ended_by, None);
    assert_eq!(world.record(parent).ended_by, None, "it runs");
}

#[test]
fn the_first_to_say_who_is_stopping_a_session_is_who_stopped_it() {
    let world = World::new();
    let parent = world.start("lead", None);
    let child = world.start("lead-victim", Some(link(parent, "victim")));
    let quitting = world.start("quitting", None);
    let store = world.store.lock().unwrap();
    // The parent stops it, and a person's Stop arrives while it is ending.
    record_stopping(&store, child, StoppedBy::Parent, false).unwrap();
    record_stopping(&store, child, StoppedBy::Person, true).unwrap();
    // A person was stopping it when the host was stopped.
    record_stopping(&store, quitting, StoppedBy::Person, true).unwrap();
    record_stopped(&store, &[child, quitting], StoppedBy::Floti).unwrap();
    // A session that has ended is not stopped by anyone after.
    record_stopping(&store, child, StoppedBy::Floti, true).unwrap();
    drop(store);

    assert_eq!(world.record(child).ended_by, Some(EndedBy::Parent));
    assert_eq!(world.record(quitting).ended_by, Some(EndedBy::Person));
    // The parent's stop came first, and did not keep it.
    assert!(!world.record(child).kept);
    // A session no session started is never kept.
    assert!(!world.record(quitting).kept);
}

#[test]
fn a_child_stopped_with_keep_or_by_a_person_is_kept_once_it_has_exited_and_any_other_end_is_not() {
    let world = World::new();
    let parent = world.start("lead", None);
    let kept = world.start("lead-kept", Some(link(parent, "kept")));
    let by_person = world.start("lead-watched", Some(link(parent, "watched")));
    let let_go = world.start("lead-done", Some(link(parent, "done")));
    let by_itself = world.start("lead-quitter", Some(link(parent, "quitter")));
    let with_parent = world.start("lead-follower", Some(link(parent, "follower")));
    let stop = |id: SessionId, by: StoppedBy, keep: bool| {
        record_stopping(&world.store.lock().unwrap(), id, by, keep).unwrap();
        // A child is drawn as a stopped row only once it has exited.
        assert!(!world.record(id).kept);
        world.store.ending(id);
        world.store.finished(id, &exit(1)).unwrap();
    };
    stop(kept, StoppedBy::Parent, true);
    stop(by_person, StoppedBy::Person, true);
    stop(let_go, StoppedBy::Parent, false);
    stop(with_parent, StoppedBy::Floti, false);
    world.store.finished(by_itself, &exit(0)).unwrap();

    assert!(world.record(kept).kept);
    assert!(world.record(by_person).kept);
    for id in [let_go, by_itself, with_parent] {
        assert!(!world.record(id).kept, "{id}");
    }
    assert!(is_kept(&world.store.lock().unwrap(), kept).unwrap());
    assert!(!is_kept(&world.store.lock().unwrap(), let_go).unwrap());
}

#[test]
fn the_kept_children_listed_are_those_of_the_parents_named_and_clearing_takes_only_kept_ones() {
    let world = World::new();
    let running = world.start("lead", None);
    let gone = world.start("old-lead", None);
    let kept = world.start("lead-kept", Some(link(running, "kept")));
    let orphan = world.start("old-lead-kept", Some(link(gone, "kept")));
    let let_go = world.start("lead-done", Some(link(running, "done")));
    let still_running = world.start("lead-busy", Some(link(running, "busy")));
    for (id, keep) in [(kept, true), (orphan, true), (let_go, false)] {
        record_stopping(&world.store.lock().unwrap(), id, StoppedBy::Parent, keep).unwrap();
        world.store.ending(id);
        world.store.finished(id, &exit(1)).unwrap();
    }
    // A running child that a stop is under way for is not listed yet.
    record_stopping(
        &world.store.lock().unwrap(),
        still_running,
        StoppedBy::Parent,
        true,
    )
    .unwrap();

    let store = world.store.lock().unwrap();
    assert_eq!(kept_children_of(&store, &[running]).unwrap(), vec![kept]);
    assert_eq!(
        kept_children_of(&store, &[running, gone]).unwrap(),
        vec![kept, orphan]
    );
    assert!(kept_children_of(&store, &[]).unwrap().is_empty());

    // Only a kept row counts; a second clear finds nothing.
    assert_eq!(clear_kept(&store, &[kept, let_go, running]).unwrap(), 1);
    assert_eq!(clear_kept(&store, &[kept]).unwrap(), 0);
    assert!(kept_children_of(&store, &[running]).unwrap().is_empty());
    drop(store);
    // Nothing else of the row changed: it is still the child that ended.
    let record = world.record(kept);
    assert!(!record.kept);
    assert_eq!(record.ended_by, Some(EndedBy::Parent));
    assert_eq!(record.parent_id, Some(u64::try_from(running.0).unwrap()));
}

#[test]
fn deleting_a_parents_row_leaves_its_child_with_no_parent_and_keeps_the_conversation_to_find_it_by()
{
    let world = World::new();
    let parent = world.start("lead", None);
    let child = world.start_as(
        "lead-reviewer",
        Some(link(parent, "reviewer")),
        Some("reviewer"),
    );

    world.execute("DELETE FROM sessions WHERE id = ?1", parent);

    let record = world.record(child);
    assert_eq!(record.parent_id, None);
    assert_eq!(record.parent_name, None);
    assert_eq!(record.agent.as_deref(), Some("reviewer"));
    let conversation: Option<String> = world
        .store
        .lock()
        .unwrap()
        .connection()
        .query_row(
            "SELECT parent_conversation_id FROM sessions WHERE id = ?1",
            [child.0],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(conversation.as_deref(), Some("conversation-of-lead"));
}

#[test]
fn a_title_set_on_a_row_is_on_its_record_and_another_rows_is_untouched() {
    let world = World::new();
    let alpha = world.start("alpha", None);
    let beta = world.start("beta", None);
    assert_eq!(world.record(alpha).title, None);

    let store = world.store.lock().unwrap();
    assert!(set_title(&store, alpha, "Agents page: edit and delete agents").unwrap());
    // A row that is not there is said, not made.
    assert!(!set_title(&store, SessionId(9_999), "Nobody").unwrap());
    drop(store);

    assert_eq!(
        world.record(alpha).title.as_deref(),
        Some("Agents page: edit and delete agents")
    );
    assert_eq!(world.record(beta).title, None);
}

#[test]
fn a_session_that_resumes_a_titled_conversation_starts_with_its_newest_title() {
    let world = World::new();
    let first = world.start("alpha", None);
    {
        let store = world.store.lock().unwrap();
        set_title(&store, first, "Old work").unwrap();
    }
    let second = world.start("alpha", None);
    assert_eq!(world.record(second).title.as_deref(), Some("Old work"));
    {
        let store = world.store.lock().unwrap();
        set_title(&store, second, "New work").unwrap();
    }
    // The row that last held the conversation is the newest; a later row in
    // it starts with that row's title.
    world.execute(
        "UPDATE sessions SET claude_session_id = 'moved-on', \
         last_claude_session_id = 'conversation-of-alpha' WHERE id = ?1",
        second,
    );
    let third = world.start("alpha", None);
    assert_eq!(world.record(third).title.as_deref(), Some("New work"));
    // Another conversation starts untitled.
    assert_eq!(world.record(world.start("beta", None)).title, None);
}

#[test]
fn a_session_follows_the_default_level_until_it_is_given_one_and_keeps_that_when_it_is_resumed() {
    use NotifyLevel::{Every, NeedsMe, Off};
    let world = World::new();
    let notify = |id| {
        let notify = world.record(id).notify.unwrap();
        (notify.level, notify.is_default)
    };
    let choose = |id, level| {
        assert!(set_notify(&world.store.lock().unwrap(), id, level).unwrap());
    };
    let default = |level: &str| {
        let store = world.store.lock().unwrap();
        let sql = "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('notifyDefault', ?1)";
        store.connection().execute(sql, [level]).unwrap();
    };
    let lead = world.start("lead", None);
    let child = world.start("reviewer", Some(link(lead, "reviewer")));
    assert_eq!(notify(lead), (Every, true));
    // It reports to its parent when it finishes.
    assert_eq!(notify(child), (NeedsMe, true));
    default("\"off\"");
    assert_eq!((notify(lead), notify(child)), ((Off, true), (Off, true)));

    choose(child, Some(Every));
    choose(lead, Some(NeedsMe));
    default("\"every\"");
    assert_eq!(notify(child), (Every, false));
    // The host starts again, and the conversation is resumed.
    *world.store.lock().unwrap() = Store::open(&world.dirs.data).unwrap();
    assert_eq!(notify(lead), (NeedsMe, false));
    let resumed = world.start("lead", None);
    assert_eq!(notify(resumed), (NeedsMe, false));
    // Following the default again goes on too, whatever an older row had.
    choose(resumed, None);
    assert_eq!(notify(world.start("lead", None)), (Every, true));
    assert_eq!(notify(world.start("other", None)), (Every, true));
}

#[test]
fn a_command_has_no_level() {
    let world = World::new();
    let lead = world.start("lead", None);
    let tests = ParentLink {
        command: Some("pnpm test".to_owned()),
        ..link(lead, "tests")
    };
    let tests = world.start("tests", Some(tests));
    let store = world.store.lock().unwrap();
    assert!(!set_notify(&store, tests, Some(NotifyLevel::Off)).unwrap());
    assert!(!set_notify(&store, SessionId(9_999), None).unwrap());
    drop(store);
    assert_eq!(world.record(tests).notify, None);
}

/// A client reading the restore offer holds it and then takes the store. A
/// session lost at that moment waits for the offer, and must not keep the
/// store from the reader while it does: each would wait on the other for
/// good, and with them everything else that needs the store.
#[test]
fn a_session_lost_while_the_restore_offer_is_read_leaves_the_store_to_the_reader() {
    let world = World::new();
    let id = world.start("lead", None);
    let World { store, dirs: _dirs } = world;
    let ledger = Arc::new(HostLedger::new(Arc::new(store)));

    let reading = ledger.offer();
    let losing = std::thread::spawn({
        let ledger = Arc::clone(&ledger);
        move || ledger.lost(id)
    });
    let store = ledger.shared_store();
    let deadline = Instant::now() + PATIENCE;
    while !store
        .try_lock()
        .is_ok_and(|store| running_ids(&store).unwrap().is_empty())
    {
        assert!(
            Instant::now() < deadline,
            "the store is held by the lost session, which waits for the offer"
        );
        std::thread::yield_now();
    }
    drop(reading);

    losing.join().unwrap().unwrap();
    let offered: Vec<_> = ledger.offer().iter().flatten().map(|row| row.id).collect();
    assert_eq!(offered, [id]);
}

#[test]
fn a_lost_command_is_not_offered_for_restore_and_an_agents_child_is() {
    let world = World::new();
    let lead = world.start("lead", None);
    let command = |name: &str| {
        let link = ParentLink {
            command: Some("pnpm test".to_owned()),
            ..link(lead, name)
        };
        world.start(name, Some(link))
    };
    let with_its_keeper = command("tests");
    let with_the_host = command("build");
    let builder = world.start("builder", Some(link(lead, "builder")));
    let World { store, dirs: _dirs } = world;
    let ledger = HostLedger::new(Arc::new(store));

    // With nothing else lost there is no offer to answer.
    ledger.lost(with_its_keeper).unwrap();
    assert_eq!(*ledger.offer(), None);
    assert_eq!(ledger.lost_at(), None);

    let lost = reconcile_running(&ledger.store(), &[]).unwrap();
    assert!(lost.iter().any(|row| row.id == with_the_host));
    ledger.offer_lost(lost);
    let offered: Vec<_> = ledger.offer().iter().flatten().map(|row| row.id).collect();
    assert_eq!(offered, [lead, builder]);
}

#[test]
fn the_crashed_sessions_are_the_newest_that_no_later_session_goes_on_from() {
    let world = World::new();
    let crash = |name: &str| {
        let id = world.start(name, None);
        world.store.finished(id, &exit(3)).unwrap();
        id
    };
    let listed = || crashed_sessions(&world.store.lock().unwrap()).unwrap();
    let ids = || -> Vec<i64> {
        let listed = listed();
        listed
            .iter()
            .map(|record| i64::try_from(record.id).unwrap())
            .collect()
    };
    // The same conversation as another session's.
    let goes_on = |id: SessionId, name: &str| {
        world.execute(
            &format!(
                "UPDATE sessions SET claude_session_id = 'conversation-of-{name}' WHERE id = ?1"
            ),
            id,
        );
    };

    // One that exits as done, one that was stopped, a command and a plain session.
    let done = world.start("done", None);
    world.store.finished(done, &exit(0)).unwrap();
    let stopped = world.start("stopped", None);
    world.store.ending(stopped);
    world.store.finished(stopped, &exit(3)).unwrap();
    world.execute(
        "UPDATE sessions SET command = 'pnpm test' WHERE id = ?1",
        crash("command"),
    );
    world.execute(
        "UPDATE sessions SET backend = 'shell' WHERE id = ?1",
        crash("plain"),
    );
    world.execute(
        "UPDATE sessions SET ended_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-8 days') WHERE id = ?1",
        crash("long ago"),
    );
    assert_eq!(ids(), [0; 0]);

    // One cleared since it started is told by the conversation it was in last.
    let cleared = crash("cleared");
    world.execute(
        "UPDATE sessions SET last_claude_session_id = 'after' WHERE id = ?1",
        cleared,
    );
    assert_eq!(ids(), [cleared.0]);
    assert_eq!(listed()[0].conversation_id.as_deref(), Some("after"));
    // Resuming what it was in before is no resume of it.
    goes_on(crash("before"), "cleared");
    assert_eq!(ids().len(), 2);

    // Resumed, it is gone while that runs and after it ended, and what goes on
    // from it is there if it crashes too.
    let first = crash("first");
    assert_eq!(ids()[0], first.0);
    let second = world.start("second", None);
    goes_on(second, "first");
    assert_eq!(ids().len(), 2);
    world.store.finished(second, &exit(0)).unwrap();
    assert_eq!(ids().len(), 2);
    let third = crash("third");
    goes_on(third, "first");
    assert_eq!((ids()[0], ids().len()), (third.0, 3));
    // An older session that moved to it holds it, too.
    world.execute(
        "UPDATE sessions SET status = 'running', last_claude_session_id = 'conversation-of-first' \
         WHERE id = ?1",
        done,
    );
    assert_eq!(ids().len(), 2);

    let newest: Vec<i64> = (0..25).map(|at| crash(&format!("many {at}")).0).collect();
    assert_eq!(ids(), newest.into_iter().rev().take(20).collect::<Vec<_>>());
}

#[test]
fn a_childs_crash_is_the_users_only_once_it_had_outlived_its_parent() {
    let world = World::new();
    let lead = world.start("lead", None);
    let crash = |name: &str, outlive: bool| {
        let parent = ParentLink {
            outlive,
            ..link(lead, name)
        };
        let id = world.start(name, Some(parent));
        world.store.finished(id, &exit(1)).unwrap();
        id
    };
    let ended_at = |id: SessionId, minutes_ago: u32| {
        world.execute(
            &format!(
                "UPDATE sessions SET ended_at = \
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-{minutes_ago} minutes') WHERE id = ?1"
            ),
            id,
        );
    };
    let listed = || -> Vec<u64> {
        crashed_sessions(&world.store.lock().unwrap())
            .unwrap()
            .iter()
            .map(|record| record.id)
            .collect()
    };
    let told = |id: SessionId| {
        let record = world.record(id);
        users_crash(&world.store.lock().unwrap(), &record).unwrap()
    };

    let child = crash("builder", false);
    let keeps_going = crash("server", true);
    assert_eq!((told(child), told(keeps_going)), (None, None));
    assert_eq!(listed(), [0; 0]);

    // The lead ending later makes neither the user's.
    ended_at(child, 30);
    ended_at(keeps_going, 30);
    world.store.finished(lead, &exit(0)).unwrap();
    ended_at(lead, 20);
    assert_eq!(listed(), [0; 0]);

    let outlived = crash("watcher", true);
    assert_eq!(told(outlived), Some(1));
    assert_eq!(listed(), [u64::try_from(outlived.0).unwrap()]);
}

#[test]
fn every_lost_parent_comes_before_the_sessions_it_started_and_the_rest_keep_their_order() {
    let world = World::new();
    let lead = world.start("lead", None);
    let builder = world.start("builder", Some(link(lead, "builder")));
    let helper = ParentLink {
        conversation_id: Some("conversation-of-builder".to_owned()),
        ..link(builder, "helper")
    };
    let helper = world.start("helper", Some(helper));
    let other = world.start("other", None);
    // Its link names a row that is not among them, and the lead's conversation.
    let gone = world.start("gone", None);
    let second = world.start("second", Some(link(gone, "second")));
    world.store.finished(gone, &exit(0)).unwrap();

    let mut lost = reconcile_running(&world.store.lock().unwrap(), &[]).unwrap();
    lost.reverse();
    let order: Vec<SessionId> = parents_first(lost.iter().collect(), |row| *row)
        .iter()
        .map(|row| row.id)
        .collect();
    assert_eq!(order, [other, lead, second, builder, helper]);
}
