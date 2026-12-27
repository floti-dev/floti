//! The rows of panels and groups, over a store with sessions in it.

use std::sync::Mutex;

use floti_protocol::BackendId;
use floti_protocol::channels::panels::{
    GROUP_NAME_MAX, GroupAddRequest, KeptPanel, PANELS_PER_OWNER_MAX, PanelAddRequest, PanelOwner,
    PanelShows,
};

use super::book::{self, TerminalName};
use super::*;
use crate::session::{NewSessionRow, SessionExit, SessionId, SessionLedger, SessionOrigin};
use crate::store::Store;
use crate::testkit::TestDirs;

const TERMINAL: TerminalName = (3, 1_700_000_000_000);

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

    /// Starts a session called `name`, and says its row and thread.
    fn session(&self, name: &str) -> (SessionId, String) {
        let id = self
            .store
            .started(&NewSessionRow {
                name: name.to_owned(),
                cwd: self.dirs.folder("work"),
                argv: Vec::new(),
                conversation_id: Some(format!("conversation of {name}")),
                backend: BackendId::new("codex"),
                origin: SessionOrigin::default(),
            })
            .unwrap();
        let thread = self.with(|conn| {
            conn.query_row("SELECT thread FROM sessions WHERE id = ?1", [id.0], |row| {
                row.get(0)
            })
            .unwrap()
        });
        (id, thread)
    }

    fn end(&self, id: SessionId) {
        let exit = SessionExit {
            code: 0,
            signal: None,
        };
        self.store.finished(id, &exit).unwrap();
    }

    fn with<T>(&self, work: impl FnOnce(&mut Connection) -> T) -> T {
        work(self.store.lock().unwrap().connection_mut())
    }

    fn add(&self, request: PanelAddRequest) -> Result<KeptPanel> {
        self.with(|conn| book::add(conn, &request, &BTreeSet::from([TERMINAL])))
    }

    fn group(&self, name: &str, sessions: &[&String]) -> Result<PanelOwner> {
        let request = GroupAddRequest {
            name: name.to_owned(),
            sessions: sessions.iter().map(|session| (*session).clone()).collect(),
        };
        self.with(|conn| book::add_group(conn, &request))
            .map(|group| PanelOwner::Group { group: group.id })
    }

    /// The panels listed for `owner`; `None` when it is not in the list.
    fn listed(&self, owner: &PanelOwner) -> Option<Vec<KeptPanel>> {
        self.with(|conn| book::panels(conn))
            .unwrap()
            .owners
            .into_iter()
            .find_map(|of| (of.owner == *owner).then_some(of.panels))
    }

    fn ids(&self, owner: &PanelOwner) -> Vec<u64> {
        let panels = self.listed(owner).expect("the owner is listed");
        panels.iter().map(|panel| panel.id).collect()
    }
}

fn of(thread: &str) -> PanelOwner {
    PanelOwner::Session {
        session: thread.to_owned(),
    }
}

fn session(thread: &str) -> PanelShows {
    PanelShows::Session {
        session: thread.to_owned(),
    }
}

fn page(address: &str) -> PanelShows {
    PanelShows::Page {
        address: address.to_owned(),
    }
}

fn terminal() -> PanelShows {
    PanelShows::Terminal {
        id: TERMINAL.0,
        started_at_ms: TERMINAL.1,
    }
}

fn beside(owner: &PanelOwner, shows: PanelShows) -> PanelAddRequest {
    PanelAddRequest {
        owner: owner.clone(),
        shows,
        maker: None,
        kept: false,
        replaces: None,
    }
}

fn why<T: std::fmt::Debug>(refused: Result<T>) -> String {
    refused.expect_err("it is refused").to_string()
}

#[test]
fn a_panel_opened_twice_is_one_and_stays_kept_once_it_was() {
    let world = World::new();
    let lead = of(&world.session("lead").1);
    let first = world
        .add(beside(&lead, page("http://localhost:5173")))
        .unwrap();
    assert!(!first.kept);
    let kept = world
        .add(PanelAddRequest {
            kept: true,
            ..beside(&lead, page("http://localhost:5173/"))
        })
        .unwrap();
    assert_eq!((kept.id, kept.kept), (first.id, true));
    let again = world
        .add(beside(&lead, page("http://localhost:5173")))
        .unwrap();
    assert_eq!((again.id, again.kept), (first.id, true));
    assert_eq!(world.ids(&lead), [first.id]);
}

#[test]
fn a_panel_takes_the_place_of_one_that_was_not_kept_and_of_no_other() {
    let world = World::new();
    let lead = of(&world.session("lead").1);
    let other = of(&world.session("other").1);
    let add = |owner: &PanelOwner, address: &str, replaces: Option<u64>| {
        world
            .add(PanelAddRequest {
                replaces,
                ..beside(owner, page(address))
            })
            .unwrap()
            .id
    };
    let one = add(&lead, "http://a.example", None);
    let two = add(&lead, "http://b.example", None);
    let elsewhere = add(&other, "http://a.example", None);

    let instead = add(&lead, "http://c.example", Some(one));
    assert_eq!(world.ids(&lead), [instead, two], "in the place it had");

    world.with(|conn| book::keep(conn, two)).unwrap();
    let after_kept = add(&lead, "http://d.example", Some(two));
    let after_others = add(&lead, "http://e.example", Some(elsewhere));
    assert_eq!(world.ids(&lead), [instead, two, after_kept, after_others]);
    assert_eq!(world.ids(&other), [elsewhere]);
}

#[test]
fn a_panel_that_cannot_be_opened_is_refused_and_leaves_the_list_as_it_was() {
    let world = World::new();
    let thread = world.session("lead").1;
    let lead = of(&thread);
    let there = world.add(beside(&lead, terminal())).unwrap();
    let nobody = "0000";
    let refusals = [
        (
            beside(&of(nobody), terminal()),
            "does not know that session",
        ),
        (beside(&lead, session(nobody)), "does not know that session"),
        (
            beside(
                &PanelOwner::Group {
                    group: nobody.into(),
                },
                terminal(),
            ),
            "no such group",
        ),
        (beside(&lead, session(&thread)), "beside itself"),
        (beside(&lead, page("file:///work/a.html")), "a web page"),
        (beside(&lead, page("not an address")), "a web page"),
        (
            beside(
                &lead,
                PanelShows::File {
                    path: "notes.md".into(),
                },
            ),
            "not a whole path",
        ),
        (
            beside(
                &lead,
                PanelShows::Terminal {
                    id: TERMINAL.0,
                    started_at_ms: TERMINAL.1 + 1,
                },
            ),
            "Terminal 3 is not open",
        ),
        (
            PanelAddRequest {
                maker: Some(nobody.into()),
                replaces: Some(there.id),
                ..beside(&lead, page("http://a.example"))
            },
            "does not know that session",
        ),
    ];
    for (request, reason) in refusals {
        let said = why(world.add(request.clone()));
        assert!(said.contains(reason), "{request:?}: {said}");
    }
    assert_eq!(world.ids(&lead), [there.id]);
}

#[test]
fn a_path_or_an_address_past_what_a_list_can_carry_is_refused() {
    let world = World::new();
    let lead = of(&world.session("lead").1);
    let start = "http://a.example/";
    let whole = format!("{start}{}", "a".repeat(book::SHOWN_MAX - start.len()));
    let there = world.add(beside(&lead, page(&whole))).unwrap();
    // It is as long as it is kept, where one letter may take six characters.
    let letters = format!("{start}{}", "é".repeat(book::SHOWN_MAX / 6));
    let folder = world.dirs.folder("work");
    let path = folder.join("a".repeat(book::SHOWN_MAX));
    let path = path.to_str().unwrap().to_owned();
    for (shows, reason) in [
        (page(&format!("{whole}a")), "That address is too long"),
        (page(&letters), "That address is too long"),
        (PanelShows::File { path }, "That path is too long"),
    ] {
        assert!(why(world.add(beside(&lead, shows))).contains(reason));
    }
    assert_eq!(world.ids(&lead), [there.id]);
}

#[test]
fn an_address_is_kept_without_the_name_and_password_in_it() {
    let world = World::new();
    let lead = of(&world.session("lead").1);
    let kept = world
        .add(beside(&lead, page("https://me:secret@example.com/a?b=c#d")))
        .unwrap();
    assert_eq!(kept.shows, page("https://example.com/a?b=c#d"));
}

#[test]
fn an_owner_has_so_many_panels_and_no_more() {
    let world = World::new();
    let lead = of(&world.session("lead").1);
    let mut last = 0;
    for at in 0..PANELS_PER_OWNER_MAX {
        let added = world.add(beside(&lead, page(&format!("http://a.example/{at}"))));
        last = added.unwrap().id;
    }
    let more = PanelAddRequest {
        replaces: None,
        ..beside(&lead, page("http://a.example/more"))
    };
    assert!(why(world.add(more.clone())).contains("the most there can be"));
    // One that takes another's place adds none.
    let instead = PanelAddRequest {
        replaces: Some(last),
        ..more
    };
    world.add(instead).unwrap();
    assert_eq!(world.ids(&lead).len(), PANELS_PER_OWNER_MAX);
}

#[test]
fn panels_and_groups_are_put_in_the_order_asked_and_the_rest_follow() {
    let world = World::new();
    let lead = of(&world.session("lead").1);
    let ids: Vec<u64> = ["a", "b", "c"]
        .map(|at| {
            let shows = page(&format!("http://{at}.example"));
            world.add(beside(&lead, shows)).unwrap().id
        })
        .into();
    let asked = [ids[2], 9_999, ids[0], ids[2]];
    world.with(|conn| book::order(conn, &lead, &asked)).unwrap();
    assert_eq!(world.ids(&lead), [ids[2], ids[0], ids[1]]);

    for name in ["one", "two", "three"] {
        world.group(name, &[]).unwrap();
    }
    let groups = || world.with(|conn| book::groups(conn)).unwrap().groups;
    let third = groups()[2].id.clone();
    world
        .with(|conn| book::order_groups(conn, &["gone".to_owned(), third]))
        .unwrap();
    let names: Vec<String> = groups().into_iter().map(|group| group.name).collect();
    assert_eq!(names, ["three", "one", "two"]);
}

#[test]
fn a_session_is_in_two_groups_and_removing_one_ends_nothing() {
    let world = World::new();
    let (row, thread) = world.session("api");
    let lead = of(&thread);
    let mine = world.add(beside(&lead, terminal())).unwrap().id;
    let first = world.group(" Release ", &[&thread, &thread]).unwrap();
    let second = world.group("Release", &[&thread]).unwrap();
    for group in [&first, &second] {
        let panels = world.listed(group).unwrap();
        assert_eq!(panels.len(), 1);
        assert!(panels[0].kept);
        assert_eq!(panels[0].shows, session(&thread));
        let shown = panels[0].session.as_ref().unwrap();
        assert_eq!(
            (shown.id, shown.name.as_str(), shown.backend.as_str()),
            (row.0 as u64, "api", "codex")
        );
    }
    let PanelOwner::Group { group } = &first else {
        unreachable!()
    };
    world.with(|conn| book::remove_group(conn, group)).unwrap();
    assert_eq!(world.listed(&first), None);
    assert_eq!(world.listed(&second).unwrap().len(), 1);
    assert_eq!(
        world.ids(&lead),
        [mine],
        "the session runs, with its panels"
    );
    // Removed already is done.
    world.with(|conn| book::remove_group(conn, group)).unwrap();
}

#[test]
fn a_group_has_a_name_of_a_length_a_list_can_show() {
    let world = World::new();
    assert!(why(world.group("  ", &[])).contains("needs a name"));
    let long = "é".repeat(GROUP_NAME_MAX + 1);
    assert!(why(world.group(&long, &[])).contains("at most 60 characters"));
    assert!(why(world.group("a", &[&"0000".to_owned()])).contains("does not know"));
    let groups = world.with(|conn| book::groups(conn)).unwrap().groups;
    assert_eq!(groups, [], "a refused group is not made");

    let whole = "é".repeat(GROUP_NAME_MAX);
    let PanelOwner::Group { group } = world.group(&whole, &[]).unwrap() else {
        unreachable!()
    };
    world
        .with(|conn| book::rename_group(conn, &group, " Launch "))
        .unwrap();
    let groups = world.with(|conn| book::groups(conn)).unwrap().groups;
    assert_eq!(groups[0].name, "Launch");
    let missing = world.with(|conn| book::rename_group(conn, "0000", "Launch"));
    assert!(why(missing).contains("no such group"));
}

#[test]
fn a_session_that_ends_leaves_the_list_and_stays_in_its_groups_to_be_resumed() {
    let world = World::new();
    let (row, thread) = world.session("api");
    world.add(beside(&of(&thread), terminal())).unwrap();
    let group = world.group("Release", &[&thread]).unwrap();
    world.end(row);
    assert_eq!(world.listed(&of(&thread)), None);
    let panels = world.listed(&group).unwrap();
    assert_eq!(
        panels[0]
            .session
            .as_ref()
            .unwrap()
            .conversation_id
            .as_deref(),
        Some("conversation of api")
    );

    // The same conversation, resumed.
    let (_, again) = world.session("api");
    assert_eq!(again, thread);
    assert_eq!(world.listed(&of(&thread)).unwrap().len(), 1);
}

#[test]
fn a_terminals_panels_go_everywhere_when_it_ends() {
    let world = World::new();
    let lead = of(&world.session("lead").1);
    let group = world.group("Release", &[]).unwrap();
    let stays = world.add(beside(&lead, page("http://a.example"))).unwrap();
    for owner in [&lead, &group] {
        world.add(beside(owner, terminal())).unwrap();
    }
    let ended = |running: &[TerminalName]| {
        let running = running.iter().copied().collect();
        world
            .with(|conn| book::end_terminals(conn, &running))
            .unwrap();
    };
    ended(&[TERMINAL]);
    assert_eq!(world.ids(&lead).len(), 2);
    // A later terminal under its number is another one.
    ended(&[(TERMINAL.0, TERMINAL.1 + 1)]);
    assert_eq!(world.ids(&lead), [stays.id]);
    assert!(world.ids(&group).is_empty());
}
