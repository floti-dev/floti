use std::sync::Mutex;

use floti_protocol::BackendId;
use serde_json::json;

use super::*;
use crate::agent::rules::{LaunchRules, PathStyle, RuleSet, SessionFolders};
use crate::platform::path_style::{Native as NativePaths, PathSpelling as _};
use crate::server::events::Events;
use crate::server::features::Reach;
use crate::store::Store;
use crate::testkit::{TestDirs, link_folder};
use crate::workspace::reading::Readable;
use crate::workspace::roots::KnownRoots;

/// Session 3, which runs in `folder`, over a book of its own.
struct OneSession {
    folder: PathBuf,
    book: Arc<ArtifactBook>,
    writes: bool,
    rules: Option<Box<LaunchRules>>,
}

impl ArtifactWorld for OneSession {
    fn book(&self) -> Result<Arc<ArtifactBook>, String> {
        Ok(Arc::clone(&self.book))
    }

    fn session(&self, id: u64) -> Result<(PathBuf, Maker), String> {
        assert_eq!(id, 3);
        let by = Maker {
            session: Some(id),
            title: Some("Sync".to_owned()),
            backend: BackendId::new("codex"),
        };
        Ok((self.folder.clone(), by))
    }

    fn opens_as(&self, _id: u64) -> Result<DesktopCaller, String> {
        unreachable!("no window is attached")
    }

    fn may_write(&self, _id: u64, path: &Path) -> bool {
        assert!(path.starts_with(self.folder.join(".floti").join("artifacts")));
        self.writes
    }

    fn delete(&self, id: u64, artifact: &str) -> Result<String, String> {
        assert_eq!(id, 3);
        self.book.delete_held(artifact)
    }

    fn unread(&self, _id: u64, folder: &Path) -> Result<Unread, String> {
        Ok(Unread::new(self.rules.clone(), folder))
    }
}

struct Fixture {
    /// Before the folder its database is in, so that it is let go of first.
    tools: ArtifactTools,
    book: Arc<ArtifactBook>,
    folder: PathBuf,
    _dirs: TestDirs,
}

fn fixture(writes: bool) -> Fixture {
    ruled(writes, None)
}

/// A session with `rules`, in Floti's grammar, in a mode that allows only
/// what a rule does.
fn ruled(writes: bool, rules: Option<&str>) -> Fixture {
    let dirs = TestDirs::new();
    let folder = dirs.folder("a project");
    let store = Arc::new(Mutex::new(Store::open(&dirs.data).unwrap()));
    let known = folder.display().to_string();
    let roots = KnownRoots::new(Arc::clone(&store), move || vec![known.clone()]);
    let book = ArtifactBook::open(
        &dirs.data,
        store,
        Reach::new(Arc::new(Readable::new(Arc::new(roots), Vec::new)), Vec::new),
    )
    .unwrap();
    let book = Arc::new(book);
    let tools = ArtifactTools::new(Arc::new(DesktopRelay::new(
        &Arc::new(Events::new()),
        Arc::new(Mutex::new(Default::default())),
        |_| None,
    )));
    tools.switch(true, true);
    tools.answer_from(Arc::new(OneSession {
        folder: folder.clone(),
        book: Arc::clone(&book),
        writes,
        rules: rules.map(|text| {
            let (working, home) = (folder.to_str().unwrap(), dirs.home.to_str().unwrap());
            Box::new(LaunchRules {
                mode: PermissionMode::DontAsk,
                folders: SessionFolders::new(NativePaths.style(), working, Vec::new(), home)
                    .unwrap(),
                rules: RuleSet::parse(text).unwrap(),
            })
        }),
    }));
    Fixture {
        tools,
        book,
        folder,
        _dirs: dirs,
    }
}

impl Fixture {
    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.folder.join(name), text).unwrap();
    }

    async fn publish(&self, arguments: Value) -> Result<String, String> {
        self.tools.publish(3, object(arguments)).await
    }

    async fn read(&self, arguments: Value) -> Result<String, String> {
        self.tools.read(object(arguments)).await
    }
}

fn object(value: Value) -> JsonObject {
    value.as_object().cloned().expect("an object")
}

/// The id a publish answered with.
fn id_of(answer: &str) -> String {
    let rest = answer.strip_prefix("Published ").expect("a publish");
    rest.split_once(',').expect("its id").0.to_owned()
}

#[test]
fn the_table_is_floti_artifacts_with_five_tools_a_launch_may_call_and_two_sentences() {
    let fixture = fixture(true);
    let tools = &fixture.tools;
    assert_eq!(tools.name(), "floti-artifacts");
    assert_eq!(tools.route(), "/mcp/artifacts");
    assert_eq!(tools.instructions().matches(". ").count(), 1);
    let listed: Vec<(String, bool)> = tools
        .tools()
        .iter()
        .map(|tool| {
            let notes = tool.annotations.as_ref();
            let reads = notes.and_then(|notes| notes.read_only_hint) == Some(true);
            (tool.name.to_string(), reads)
        })
        .collect();
    let named = |name: &str, reads: bool| (name.to_owned(), reads);
    assert_eq!(
        listed,
        [
            named(ARTIFACT_FIND, true),
            named(ARTIFACT_READ, true),
            named(ARTIFACT_PUBLISH, false),
            named(ARTIFACT_EDIT, false),
            named(ARTIFACT_DELETE, false),
        ]
    );
    let names: Vec<String> = listed.into_iter().map(|(name, _)| name).collect();
    assert_eq!(tools.allowed_tools(), names);
}

#[tokio::test]
async fn an_artifact_is_deleted_by_its_id_and_can_be_brought_back() {
    let fixture = fixture(true);
    fixture.write("plan.md", "# The plan\n\nShip it.\n");
    let id = id_of(&fixture.publish(json!({ "path": "plan.md" })).await.unwrap());
    let said = fixture
        .tools
        .delete(3, object(json!({ "id": id })))
        .await
        .unwrap();
    assert_eq!(said, "Deleted The plan. The user sees a toast with Undo.");
    assert!(fixture.read(json!({ "id": id })).await.is_err());
    let again = fixture.tools.delete(3, object(json!({ "id": id }))).await;
    assert!(again.is_err());
    fixture.book.restore(&id).unwrap();
    assert!(fixture.read(json!({ "id": id })).await.is_ok());
}

/// What each tool answers of a page of 41 KB, in bytes: the publish 32, the
/// outline 319, a section 3.4 KB and what a search says of it 55.
#[tokio::test]
async fn a_long_page_is_answered_by_its_outline_then_a_section_and_never_whole() {
    let fixture = fixture(true);
    let mut page = "# Sync\n\nHow it goes.\n\n".to_owned();
    for number in 1..=12 {
        let words = "The host sends what changed since. ".repeat(97);
        page += &format!("## Part {number}\n\n{words}\n\n");
    }
    fixture.write("sync.md", &page);
    assert!(page.len() > 40_000);

    let answer = fixture
        .publish(json!({ "path": "sync.md", "summary": "How a phone follows the host" }))
        .await
        .unwrap();
    let id = id_of(&answer);
    assert_eq!(answer, format!("Published {id}, version 1."));

    let outline = fixture.read(json!({ "id": id })).await.unwrap();
    let mut lines = outline.lines();
    assert_eq!(lines.next(), Some("Sync (v1)"));
    assert_eq!(lines.next(), Some("How a phone follows the host"));
    assert_eq!(lines.nth(1), Some("Sections, to read by number:"));
    assert_eq!(lines.next(), Some("1. Sync (41 KB)"));
    assert_eq!(lines.next(), Some("  2. Part 1 (4 KB)"));
    assert_eq!(lines.count(), 11);
    assert!(outline.len() < 350, "{} bytes", outline.len());

    // By its number, as text or not, or by its title.
    let section = fixture
        .read(json!({ "id": id, "section": "3" }))
        .await
        .unwrap();
    assert!(section.contains("Part 2"), "{section}");
    assert!(!section.contains("Part 3"), "{section}");
    assert!(section.len() < 3_500, "{} bytes", section.len());
    for named in [json!(3), json!("Part 2")] {
        let same = fixture.read(json!({ "id": id, "section": named })).await;
        assert_eq!(same.as_ref(), Ok(&section), "{named}");
    }

    let source = fixture
        .read(json!({ "id": id, "source": 0 }))
        .await
        .unwrap();
    assert!(
        source.starts_with("sync.md (v1)\n\n# Sync\n"),
        "{}",
        &source[..40]
    );
    assert!(source.ends_with("\n\n[More of it: source 16000]"));
    assert!(source.len() < 16_100);

    let found = fixture
        .tools
        .find(object(json!({ "text": "phone" })))
        .await
        .unwrap();
    assert_eq!(
        found,
        format!("{id} Sync: How a phone follows the host (v1, now)")
    );
    let none = fixture
        .tools
        .find(object(json!({ "text": "tablet" })))
        .await;
    assert_eq!(none.unwrap(), "No artifact found.");
}

#[tokio::test]
async fn a_short_page_is_answered_whole_and_an_older_version_says_so() {
    let fixture = fixture(true);
    fixture.write("a.md", "# Plan\n\nFirst.\n");
    let id = id_of(&fixture.publish(json!({ "path": "a.md" })).await.unwrap());
    fixture.write("a.md", "# Plan\n\nSecond.\n");
    fixture
        .publish(json!({ "path": "a.md", "id": id, "from": 1 }))
        .await
        .unwrap();
    let whole = fixture.read(json!({ "id": id })).await.unwrap();
    assert!(whole.starts_with("Plan (v2)\n\n"), "{whole}");
    assert!(whole.contains("Second."), "{whole}");
    let older = fixture
        .read(json!({ "id": id, "version": 1 }))
        .await
        .unwrap();
    assert!(older.starts_with("Plan (v1, newest is v2)\n\n"), "{older}");
    assert!(older.contains("First."), "{older}");

    // From a version that is no longer the newest.
    let refused = fixture
        .publish(json!({ "path": "a.md", "id": id, "from": 1 }))
        .await
        .unwrap_err();
    assert!(refused.contains("newest version is 2"), "{refused}");
}

#[tokio::test]
async fn a_publish_says_what_is_wrong_with_the_page_a_line_a_kind() {
    let fixture = fixture(true);
    fixture.write(
        "a.html",
        "<title>A</title><img src='gone.png'><script src='https://example.com/x.js'></script>",
    );
    let answer = fixture.publish(json!({ "path": "a.html" })).await.unwrap();
    let id = id_of(&answer);
    assert_eq!(
        answer,
        format!(
            "Published {id}, version 1.\nMissing: gone.png\n\
             From outside, so not loaded: https://example.com/x.js"
        )
    );
    let many = Published {
        id: "a".to_owned(),
        version: 1,
        title: String::new(),
        problems: Problems {
            missing: (1..=12).map(|number| number.to_string()).collect(),
            ..Problems::default()
        },
    };
    assert!(publish_answer(&many).ends_with("Missing: 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more"));
}

#[tokio::test]
async fn a_publish_takes_no_file_a_rule_denies_the_session_to_read() {
    let fixture = ruled(true, Some("deny: read(secret/**)"));
    let secret = fixture.folder.join("secret");
    std::fs::create_dir(&secret).unwrap();
    std::fs::write(secret.join("notes.md"), "# Notes").unwrap();
    std::fs::write(secret.join("x.png"), "x").unwrap();
    link_folder(&secret, &fixture.folder.join("shown"));
    fixture.write("names.html", "<img src='secret/x.png'>");
    fixture.write("links.html", "<img src='shown/x.png'>");
    for (path, denied) in [
        ("secret/notes.md", secret.join("notes.md")),
        ("shown/notes.md", fixture.folder.join("shown/notes.md")),
        ("names.html", secret.join("x.png")),
        ("links.html", fixture.folder.join("shown").join("x.png")),
    ] {
        let refused = fixture.publish(json!({ "path": path })).await.unwrap_err();
        assert!(refused.contains("read(secret/**)"), "{path}: {refused}");
        let named = refused.split(" was not published").next().unwrap();
        assert_eq!(Path::new(named), denied, "{path}");
    }
    let none = fixture.tools.find(JsonObject::new()).await;
    assert_eq!(none.unwrap(), "No artifact found.");

    // What no rule names is published in any mode.
    fixture.write("plain.md", "# Plain");
    fixture
        .publish(json!({ "path": "plain.md" }))
        .await
        .unwrap();
}

#[tokio::test]
async fn an_edit_gives_a_copy_and_its_version_and_none_where_nothing_may_be_written() {
    let writes = fixture(true);
    writes.write("a.md", "# Plan\n");
    let id = id_of(&writes.publish(json!({ "path": "a.md" })).await.unwrap());
    let copy = writes.folder.join(".floti").join("artifacts").join(&id);
    let answer = writes.tools.edit(3, object(json!({ "id": id }))).await;
    assert_eq!(
        answer.unwrap(),
        format!("{}, version 1", copy.join("a.md").display())
    );

    let plans = fixture(false);
    plans.write("a.md", "# Plan\n");
    let id = id_of(&plans.publish(json!({ "path": "a.md" })).await.unwrap());
    let refused = plans.tools.edit(3, object(json!({ "id": id }))).await;
    assert!(refused.unwrap_err().contains("mode"));
    assert!(!plans.folder.join(".floti").exists());
}

#[tokio::test]
async fn a_call_is_refused_for_its_shape_naming_what_is_wrong() {
    let fixture = fixture(true);
    let unknown = fixture
        .publish(json!({ "path": "a.md", "name": "x" }))
        .await;
    assert!(unknown.unwrap_err().contains("`name`"));
    let nothing = fixture.publish(json!({})).await;
    assert!(nothing.unwrap_err().contains("`path`"));
    let of_none = fixture.publish(json!({ "path": "a.md", "from": 1 })).await;
    assert!(of_none.unwrap_err().contains("id"));
    let section = fixture.read(json!({ "id": "a", "section": [1] })).await;
    assert!(section.unwrap_err().contains("section"));
    let gone = fixture.read(json!({ "id": "a" })).await;
    assert_eq!(gone.unwrap_err(), "There is no artifact a.");
}

#[test]
fn an_outline_too_long_leaves_out_the_deepest_and_says_how_many() {
    let line = |number: usize, depth: u8| SectionLine {
        number,
        depth,
        title: format!("S{number}"),
        bytes: 10,
    };
    let mut sections = Vec::new();
    for top in 0..10 {
        let number = top * 11 + 1;
        sections.push(line(number, 2));
        sections.extend((1..=10).map(|under| line(number + under, 3)));
    }
    let told = outline(&sections);
    assert_eq!(told.lines().count(), 11);
    assert!(told.starts_with("1. S1 (10 B)\n12. S12 (10 B)\n"), "{told}");
    assert!(told.ends_with("\n100 more are not listed."), "{told}");
    // All at one depth, there are only so many.
    let flat: Vec<SectionLine> = (1..=100).map(|number| line(number, 1)).collect();
    assert_eq!(outline(&flat).lines().count(), OUTLINE_MAX + 1);
}

#[test]
fn an_age_is_in_its_largest_unit() {
    let made = "2026-12-26T10:00:00.000Z";
    let at = parse_instant(made).unwrap();
    for (minutes, told) in [
        (0, "now"),
        (59, "59m ago"),
        (60, "1h ago"),
        (2900, "2d ago"),
    ] {
        assert_eq!(age(made, at + minutes * 60_000), told);
    }
}

#[test]
fn a_copy_is_written_in_every_mode_but_the_ones_that_forbid_it_as_the_agent_runs_now() {
    use PermissionMode::{AcceptEdits, Auto, BypassPermissions, DontAsk, Manual, Plan};
    let rules = |mode, text: &str| {
        Rules::Read(Box::new(LaunchRules {
            mode,
            folders: SessionFolders::new(PathStyle::Posix, "/work/app", Vec::new(), "/home/me")
                .unwrap(),
            rules: RuleSet::parse(text).unwrap(),
        }))
    };
    let path = Path::new("/work/app/.floti/artifacts/a");
    for (mode, may) in [
        (Plan, false),
        (DontAsk, false),
        (Manual, true),
        (AcceptEdits, true),
        (BypassPermissions, true),
        (Auto, true),
    ] {
        assert_eq!(
            writes(rules(mode, ""), None, || None, path),
            may,
            "{mode:?}"
        );
        // With no rules to read, by the mode it was launched in.
        let unread = Rules::Unreadable { mode: None };
        assert_eq!(writes(unread, None, || Some(mode), path), may, "{mode:?}");
    }
    // The plan was agreed to, and the session went on in another mode; or it
    // went into planning.
    assert!(writes(rules(Plan, ""), Some(AcceptEdits), || None, path));
    assert!(!writes(rules(Manual, ""), Some(Plan), || None, path));
    // A rule forbids it in any mode, and one allows it where the mode asks
    // nobody.
    let denied = rules(BypassPermissions, "deny: write(**)");
    assert!(!writes(denied, None, || None, path));
    assert!(writes(
        rules(DontAsk, "allow: write(**)"),
        None,
        || None,
        path
    ));
}

#[tokio::test]
async fn a_version_of_a_public_artifact_is_said_to_be_seen_by_everybody() {
    use crate::server::features::Audience;
    use floti_protocol::channels::shares::ShareAsker;

    let fixture = fixture(true);
    fixture.write("page.html", "<title>P</title>one");
    let answer = fixture.publish(json!({ "path": "page.html" })).await;
    let id = id_of(&answer.unwrap());
    let next = json!({ "path": "page.html", "id": id });
    let user = ShareAsker::User;
    for (reach, says) in [(Audience::Tailnet, false), (Audience::Public, true)] {
        fixture.book.link(&id, reach, 443, user).unwrap();
        let answer = fixture.publish(next.clone()).await.unwrap();
        assert_eq!(answer.contains("public link"), says, "{answer}");
    }
}
