//! What a session's list holds, over rows as the host keeps them.

use std::collections::BTreeMap;

use floti_protocol::BackendId;

use super::*;
use crate::session::{
    NewSessionRow, ParentLink, SessionExit, SessionId, SessionLedger, SessionOrigin,
};
use crate::testkit::TestDirs;

struct World {
    book: LinksOf,
    /// Last: fields drop in order.
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let world = Self {
            book: LinksOf(Arc::new(LinkBook::new(Arc::new(Mutex::new(
                Store::open(&dirs.data).unwrap(),
            ))))),
            dirs,
        };
        world.serve(&[("ledger", &["entry", "month"])]);
        world
    }

    fn book(&self) -> &LinkBook {
        &self.book.0
    }

    /// Only these plugins are on, with these tabs.
    fn serve(&self, plugins: &[(&str, &[&str])]) {
        let tabs = plugins.iter().map(|(plugin, tabs)| {
            let tabs = tabs.iter().map(|tab| (*tab).to_owned()).collect();
            ((*plugin).to_owned(), tabs)
        });
        let mut listed = lock(&self.book().listed);
        *listed = (listed.0 + 1, Arc::new(tabs.collect()));
    }

    fn start(&self, name: &str, parent: Option<u64>) -> u64 {
        let id = self
            .book()
            .store
            .started(&NewSessionRow {
                name: name.to_owned(),
                cwd: self.dirs.home.clone(),
                argv: Vec::new(),
                conversation_id: Some(format!("talk {name}")),
                backend: BackendId::claude_code(),
                origin: SessionOrigin {
                    parent: parent.map(|parent| ParentLink {
                        session: session_id(parent).unwrap(),
                        conversation_id: None,
                        name: name.to_owned(),
                        command: None,
                        outlive: false,
                        can_start: true,
                        worktree: false,
                    }),
                    ..SessionOrigin::default()
                },
            })
            .unwrap();
        id.0.unsigned_abs()
    }

    fn end(&self, session: u64) {
        let exit = SessionExit {
            code: 0,
            signal: None,
        };
        let session: SessionId = session_id(session).unwrap();
        self.book().store.finished(session, &exit).unwrap();
    }

    fn link(&self, session: u64, page: &Page, title: &str) {
        self.book()
            .link(session, page, title, Some("Open"), None, 5)
            .unwrap();
    }

    /// Each link as `title` or `title by child`.
    fn list(&self, session: u64) -> Vec<String> {
        said(&self.open(session).told)
    }

    fn open(&self, session: u64) -> Listing {
        let mut listing = self.book.open(session, &Arc::default()).unwrap();
        self.book.look(&mut listing).unwrap();
        listing
    }
}

fn said(links: &[PluginLink]) -> Vec<String> {
    links
        .iter()
        .map(|link| match &link.child {
            Some(child) => format!("{} by {child}", link.title),
            None => link.title.clone(),
        })
        .collect()
}

fn entry(id: &str) -> Page {
    page("ledger", "entry", id)
}

fn page(plugin: &str, tab: &str, id: &str) -> Page {
    Page {
        plugin: plugin.to_owned(),
        tab: tab.to_owned(),
        params: spelled(&with_id(PluginParamValue::Text(id.to_owned()))).unwrap(),
    }
}

fn with_id(id: PluginParamValue) -> PluginParams {
    PluginParams(BTreeMap::from([("id".to_owned(), id)]))
}

#[test]
fn a_list_has_each_page_of_every_session_below_once_as_it_was_linked_last() {
    let world = World::new();
    let lead = world.start("lead", None);
    let child = world.start("child", Some(lead));
    let deep = world.start("deep", Some(child));
    let other = world.start("other", None);
    world.link(lead, &entry("1"), "Rent");
    world.link(deep, &entry("2"), "Power");
    world.link(other, &entry("3"), "Not theirs");
    world.link(child, &entry("1"), "Rent, May");
    world.end(deep);
    world.end(child);
    assert_eq!(world.list(lead), ["Rent, May by child", "Power by deep"]);
    assert_eq!(world.list(deep), ["Power"]);
    // The session's own is the latest again, though the clock stood still.
    world.link(lead, &entry("1"), "Rent");
    assert_eq!(world.list(lead), ["Rent", "Power by deep"]);
}

#[test]
fn the_titles_are_those_of_the_running_sessions_each_once() {
    let world = World::new();
    let one = world.start("one", None);
    let two = world.start("two", None);
    let over = world.start("over", None);
    world.link(one, &entry("1"), "Rent");
    world.link(two, &entry("1"), "Rent");
    world.link(two, &entry("2"), "Power");
    world.link(over, &entry("3"), "Water");
    world.end(over);
    assert_eq!(world.book().titles(), ["Power", "Rent"]);
}

#[test]
fn a_follower_is_told_only_what_changed() {
    let world = World::new();
    let session = world.start("one", None);
    world.link(session, &entry("1"), "Rent");
    world.link(session, &entry("2"), "Power");
    let mut listing = world.open(session);
    assert!(world.book.look(&mut listing).unwrap().is_empty());

    let done = Some(Some("Paid"));
    world.book().update(&entry("1"), None, done).unwrap();
    let events = world.book.look(&mut listing).unwrap();
    let [event] = &events[..] else {
        panic!("one event, not {events:?}");
    };
    assert_eq!(
        (said(&event.links), event.gone.len()),
        (vec!["Rent".into()], 0)
    );
    assert_eq!(event.links[0].note.as_deref(), Some("Paid"));
    // It stands where it stood.
    assert_eq!(world.list(session), ["Power", "Rent"]);

    world.book().remove(&entry("2")).unwrap();
    let events = world.book.look(&mut listing).unwrap();
    assert_eq!(events[0].gone, [entry("2").id()]);
    assert!(events[0].links.is_empty());

    // The last link there is goes, and the first comes, as any other does.
    world.book().remove(&entry("1")).unwrap();
    let events = world.book.look(&mut listing).unwrap();
    assert_eq!(events[0].gone, [entry("1").id()]);
    assert!(world.book.look(&mut listing).unwrap().is_empty());
    world.link(session, &entry("3"), "Water");
    let events = world.book.look(&mut listing).unwrap();
    assert_eq!(said(&events[0].links), ["Water"]);
}

#[test]
fn a_plugin_changes_and_removes_its_own_links_in_every_session() {
    let world = World::new();
    world.serve(&[("ledger", &["entry"]), ("notes", &["entry"])]);
    let (one, two) = (world.start("one", None), world.start("two", None));
    let theirs = page("notes", "entry", "1");
    for session in [one, two] {
        world.link(session, &entry("1"), "Rent");
        world.link(session, &theirs, "A note");
    }
    world
        .book()
        .update(&entry("1"), Some("Lease"), None)
        .unwrap();
    for session in [one, two] {
        assert_eq!(world.list(session), ["A note", "Lease"]);
        assert_eq!(world.open(session).told[1].note.as_deref(), Some("Open"));
    }
    world.book().remove(&entry("1")).unwrap();
    for session in [one, two] {
        assert_eq!(world.list(session), ["A note"]);
    }
}

#[test]
fn a_link_is_in_no_list_while_its_plugin_is_off_or_lacks_the_tab() {
    let world = World::new();
    let session = world.start("one", None);
    world.link(session, &entry("1"), "Rent");
    let mut listing = world.open(session);
    for listed in [&[][..], &[("ledger", &["month"][..])]] {
        world.serve(listed);
        assert!(world.list(session).is_empty());
    }
    assert_eq!(
        world.book.look(&mut listing).unwrap()[0].gone,
        [entry("1").id()]
    );
    world.serve(&[("ledger", &["entry"])]);
    assert_eq!(world.list(session), ["Rent"]);
    let events = world.book.look(&mut listing).unwrap();
    assert_eq!(said(&events[0].links), ["Rent"]);
}

#[test]
fn a_link_taken_away_is_gone_from_that_list_alone_until_it_is_linked_again() {
    let world = World::new();
    let lead = world.start("lead", None);
    let child = world.start("child", Some(lead));
    world.link(child, &entry("1"), "Rent");
    world.link(lead, &entry("2"), "Power");
    for page in ["1", "2"] {
        world.book().take(lead, &entry(page).id()).unwrap();
    }
    assert!(world.list(lead).is_empty());
    assert_eq!(world.list(child), ["Rent"]);

    let paid = Some(Some("Paid"));
    world.book().update(&entry("1"), None, paid).unwrap();
    assert!(world.list(lead).is_empty(), "an update brings nothing back");
    world.link(child, &entry("1"), "Rent");
    assert_eq!(world.list(lead), ["Rent by child"]);

    world.book().take(child, &entry("1").id()).unwrap();
    assert!(world.list(child).is_empty());
    assert_eq!(world.list(lead), ["Rent by child"]);
    world.book().take(child, "no such link").unwrap();
}

#[test]
fn a_session_keeps_the_latest_fifty_of_its_own() {
    let world = World::new();
    let (session, other) = (world.start("one", None), world.start("two", None));
    world.link(other, &entry("0"), "Theirs");
    for n in 0..=MOST_KEPT {
        world.link(session, &entry(&n.to_string()), &n.to_string());
    }
    let list = world.list(session);
    assert_eq!(list.len(), MOST_KEPT as usize);
    assert_eq!(list.last().map(String::as_str), Some("1"));
    assert_eq!(world.list(other), ["Theirs"]);
}

#[test]
fn an_agent_opens_a_page_by_its_words_or_its_title() {
    let world = World::new();
    let session = world.start("one", None);
    let none = world.book().opening(session, "L-1").unwrap_err();
    assert!(none.contains("has no plugin pages"), "{none}");
    let leave = |id: &str, title: &str, text: Option<&str>| {
        let book = world.book();
        book.link(session, &entry(id), title, None, text, 5)
            .unwrap();
    };
    leave("1", "L-1 Rent", Some("L-1"));
    leave("2", "Power", None);
    for (named, id) in [("l-1", "1"), ("L-1 Rent", "1"), ("power", "2")] {
        let opened = world.book().opening(session, named).unwrap();
        assert_eq!(
            opened,
            DesktopOpen::Plugin {
                plugin: "ledger".to_owned(),
                tab: "entry".to_owned(),
                params: with_id(PluginParamValue::Text(id.to_owned())),
                title: (if id == "1" { "L-1 Rent" } else { "Power" }).to_owned(),
            }
        );
    }
    let unknown = world.book().opening(session, "L-9").unwrap_err();
    assert!(unknown.contains("Power, L-1"), "{unknown}");
}

#[test]
fn parameters_have_one_spelling_and_are_what_a_tab_takes() {
    let of = |value| spelled(&with_id(value));
    let two = PluginParams(BTreeMap::from([
        ("b".to_owned(), PluginParamValue::Number(7.0)),
        ("a".to_owned(), PluginParamValue::Flag(true)),
    ]));
    assert_eq!(spelled(&two).unwrap(), r#"{"a":true,"b":7}"#);
    assert_eq!(of(PluginParamValue::Number(0.5)).unwrap(), r#"{"id":0.5}"#);
    let longest = "x".repeat(PARAM_VALUE_MAX);
    assert!(of(PluginParamValue::Text(longest.clone())).is_ok());
    assert!(of(PluginParamValue::Text(longest + "x")).is_err());
    assert!(of(PluginParamValue::Number(f64::NAN)).is_err());
    let named = |key: &str| {
        let params = BTreeMap::from([(key.to_owned(), PluginParamValue::Flag(true))]);
        spelled(&PluginParams(params))
    };
    assert!(named("x.y_z-1").is_ok());
    assert!(named("a b").is_err() && named("").is_err());
    let many = (0..=PARAMS_MOST).map(|n| (n.to_string(), PluginParamValue::Flag(true)));
    assert!(spelled(&PluginParams(many.collect())).is_err());
}

#[test]
fn a_text_is_one_line_and_cut() {
    assert_eq!(line("  In\n progress ", 60).as_deref(), Some("In progress"));
    assert_eq!(line("Zażółć", 4).as_deref(), Some("Zażó"));
    assert_eq!(line(" \n ", 60), None);
}

#[test]
fn a_session_that_is_not_there_has_no_list() {
    let world = World::new();
    assert!(world.book.open(404, &Arc::default()).is_err());
    let refused = world.book().link(404, &entry("1"), "Rent", None, None, 5);
    // Told to a plugin, which learns no session's number.
    assert_eq!(refused.unwrap_err(), "The session is not there any more.");
}
