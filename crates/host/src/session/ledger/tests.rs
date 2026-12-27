//! What a session's row keeps of its Remote Control name and of the starts it
//! has been allowed beyond the setting, and the lasting id it is given.

use std::sync::Mutex;

use floti_protocol::BackendId;

use super::*;
use crate::testkit::TestDirs;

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

    fn start(&self, name: &str, remote_control_name: Option<&str>) -> SessionId {
        let row = NewSessionRow {
            name: name.to_owned(),
            cwd: self.dirs.folder("work"),
            argv: vec![],
            conversation_id: None,
            backend: BackendId::claude_code(),
            origin: SessionOrigin {
                remote_control_name: remote_control_name.map(str::to_owned),
                ..SessionOrigin::default()
            },
        };
        self.store.started(&row).unwrap()
    }
}

#[test]
fn a_session_row_keeps_the_name_it_runs_with_remote_control_under() {
    let world = World::new();
    let named = world.start("api-refactor", Some("api-refactor"));
    let plain = world.start("scratch", None);
    let store = world.store.lock().unwrap();

    assert_eq!(
        remote_control_name(&store, named).unwrap().as_deref(),
        Some("api-refactor")
    );
    assert_eq!(remote_control_name(&store, plain).unwrap(), None);
    assert_eq!(remote_control_name(&store, SessionId(9_999)).unwrap(), None);
}

#[test]
fn allowing_a_parent_more_starts_adds_to_that_parent_alone() {
    let world = World::new();
    let first = world.start("lead", None);
    let second = world.start("other", None);
    let store = world.store.lock().unwrap();

    assert_eq!(extra_starts(&store, first).unwrap(), 0);
    assert_eq!(allow_starts(&store, first, 16).unwrap(), Some(16));
    assert_eq!(allow_starts(&store, first, 16).unwrap(), Some(32));
    assert_eq!(extra_starts(&store, first).unwrap(), 32);
    assert_eq!(extra_starts(&store, second).unwrap(), 0);

    // A row that is not there has nothing to allow.
    assert_eq!(allow_starts(&store, SessionId(9_999), 16).unwrap(), None);
    assert_eq!(extra_starts(&store, SessionId(9_999)).unwrap(), 0);
}

impl World {
    /// Starts a session in `conversation` that goes on with `goes_on`, and
    /// says its row and thread.
    fn goes_on(
        &self,
        conversation: Option<&str>,
        goes_on: Option<SessionId>,
    ) -> (SessionId, Option<String>) {
        let id = self
            .store
            .started(&NewSessionRow {
                name: "api".to_owned(),
                cwd: self.dirs.folder("work"),
                argv: vec![],
                conversation_id: conversation.map(str::to_owned),
                backend: BackendId::claude_code(),
                origin: SessionOrigin {
                    goes_on,
                    ..SessionOrigin::default()
                },
            })
            .unwrap();
        (id, self.thread(id))
    }

    fn thread(&self, id: SessionId) -> Option<String> {
        let store = self.store.lock().unwrap();
        let read = "SELECT thread FROM sessions WHERE id = ?1";
        store
            .connection()
            .query_row(read, [id.0], |row| row.get(0))
            .unwrap()
    }

    /// Session `id` clears its conversation for `next`.
    fn clear(&self, id: SessionId, next: &str) {
        let store = self.store.lock().unwrap();
        let write = "UPDATE sessions SET last_claude_session_id = ?2 WHERE id = ?1";
        let changed = store.connection().execute(write, params![id.0, next]);
        assert_eq!(changed.unwrap(), 1);
    }

    fn end(&self, id: SessionId) {
        let exit = SessionExit {
            code: 0,
            signal: None,
        };
        self.store.finished(id, &exit).unwrap();
    }
}

#[test]
fn a_session_keeps_its_lasting_id_through_a_clear_and_every_resume() {
    let world = World::new();
    let (first, thread) = world.goes_on(Some("a"), None);
    let (_, other) = world.goes_on(Some("z"), None);
    assert!(thread.is_some() && other.is_some() && thread != other);

    world.clear(first, "b");
    assert_eq!(world.thread(first), thread);
    world.end(first);
    let (second, again) = world.goes_on(Some("b"), None);
    assert_eq!(again, thread, "by the conversation it was cleared to");
    world.end(second);
    let (_, again) = world.goes_on(Some("a"), None);
    assert_eq!(again, thread, "by the one it began in");
}

#[test]
fn two_sessions_that_run_never_have_one_lasting_id() {
    let world = World::new();
    let (first, thread) = world.goes_on(Some("a"), None);
    world.clear(first, "b");
    // The conversation it left, resumed while it goes on in another.
    let (second, left) = world.goes_on(Some("a"), None);
    assert!(left.is_some() && left != thread);
    world.end(first);
    world.end(second);
    // Each conversation goes on with the session that was in it last.
    assert_eq!(world.goes_on(Some("b"), None).1, thread);
    assert_eq!(world.goes_on(Some("a"), None).1, left);
}

#[test]
fn a_session_brought_back_with_no_conversation_has_the_lasting_id_of_its_row() {
    let world = World::new();
    let (first, thread) = world.goes_on(None, None);
    world.end(first);
    assert_ne!(world.goes_on(None, None).1, thread);
    assert_eq!(world.goes_on(None, Some(first)).1, thread);
}

#[test]
fn rows_an_older_host_wrote_are_given_the_lasting_id_of_the_work_they_went_on_with() {
    let world = World::new();
    let (before, thread) = world.goes_on(Some("a"), None);
    world.clear(before, "b");
    world.end(before);
    let (alone, _) = world.goes_on(Some("z"), None);
    let (resumed, _) = world.goes_on(Some("b"), None);
    let (beside, _) = world.goes_on(Some("b"), None);
    let forget = |ids: &[SessionId]| {
        let store = world.store.lock().unwrap();
        for id in ids {
            store
                .connection()
                .execute("UPDATE sessions SET thread = NULL WHERE id = ?1", [id.0])
                .unwrap();
        }
    };
    forget(&[alone, resumed, beside]);
    let give = || crate::server::records::give_threads(&world.store.lock().unwrap()).unwrap();

    give();
    assert_eq!(world.thread(before), thread);
    assert_eq!(world.thread(resumed), thread);
    let given = [alone, beside].map(|id| world.thread(id));
    assert!(given.iter().all(Option::is_some));
    assert!(!given.contains(&thread), "two that run never share one");
    assert_ne!(given[0], given[1]);

    // Nothing is left to give at the next start.
    give();
    assert_eq!([alone, beside].map(|id| world.thread(id)), given);
}

#[test]
fn a_command_has_no_lasting_id() {
    let world = World::new();
    let (parent, _) = world.goes_on(Some("a"), None);
    let command = NewSessionRow {
        name: "tests".to_owned(),
        cwd: world.dirs.folder("work"),
        argv: vec![],
        conversation_id: None,
        backend: BackendId::new("shell"),
        origin: SessionOrigin {
            parent: Some(ParentLink {
                session: parent,
                conversation_id: None,
                name: "tests".to_owned(),
                command: Some("pnpm test".to_owned()),
                outlive: false,
                can_start: false,
                worktree: false,
            }),
            ..SessionOrigin::default()
        },
    };
    let command = world.store.started(&command).unwrap();
    assert_eq!(world.thread(command), None);
}
