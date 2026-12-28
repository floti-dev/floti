//! The book over a store and folders of its own: what it keeps, what it
//! refuses and what it leaves behind.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use floti_protocol::BackendId;
use floti_protocol::channels::artifacts::{KeptArtifactKind, KeptArtifacts};
use floti_protocol::channels::shares::ShareAsker;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::page::READ_MAX;
use super::*;
use crate::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
use crate::platform::folders::{self, FolderOverrides};
use crate::platform::process_tree;
use crate::server::features::shares::Reach as Audience;
use crate::store::Store;
use crate::testkit::{TestDirs, link_file, link_folder};
use crate::workspace::reading::Readable;
use crate::workspace::roots::KnownRoots;

struct World {
    /// The folder the session runs in, which Floti knows.
    folder: PathBuf,
    /// A folder in it that is an agent's own.
    config: PathBuf,
    book: ArtifactBook,
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a project");
        let config = folder.join("agent config");
        std::fs::create_dir(&config).unwrap();
        Self {
            book: open(&dirs, &folder, &config),
            folder,
            config,
            dirs,
        }
    }

    /// The same data folder as the next host opens it.
    fn restarted(self) -> Self {
        let Self {
            folder,
            config,
            book,
            dirs,
        } = self;
        drop(book);
        Self {
            book: open(&dirs, &folder, &config),
            folder,
            config,
            dirs,
        }
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let path = source::under(&self.folder, rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    }

    fn publish(&self, path: &Path) -> Result<Published, String> {
        self.book.publish(&page(path), &|_, _| None)
    }

    fn again(&self, id: &str, path: &Path) -> Published {
        self.book
            .publish(
                &Publish {
                    id: Some(id),
                    ..page(path)
                },
                &|_, _| None,
            )
            .unwrap()
    }

    fn paths(&self, id: &str, version: u32) -> Vec<String> {
        let files = self.book.files(id, version).unwrap().files;
        files.into_iter().map(|file| file.path).collect()
    }

    fn content(&self, id: &str, version: u32, path: &str) -> String {
        let file = self.book.file(id, version, path, 0);
        assert_eq!(file.status, 200, "{path}");
        String::from_utf8(file.body.0).unwrap()
    }

    fn read(&self, id: &str, section: Option<&str>) -> Read {
        let ask = ReadAsk {
            id,
            section,
            ..ReadAsk::default()
        };
        self.book.read(&ask).unwrap().read
    }

    /// What is in the folder the artifacts are kept in.
    fn kept(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dirs.data.join("artifacts"))
            .map(|read| {
                read.map(|entry| entry.unwrap().file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

fn open(dirs: &TestDirs, folder: &Path, config: &Path) -> ArtifactBook {
    let store = Arc::new(Mutex::new(Store::open(&dirs.data).unwrap()));
    let session = folder.display().to_string();
    let roots = KnownRoots::new(Arc::clone(&store), move || vec![session.clone()]);
    let config = config.to_path_buf();
    let sign_in = dirs.home.join("sign-in.html");
    let reading = Readable::new(Arc::new(roots), move || vec![sign_in.clone()]);
    let reach = Reach::new(Arc::new(reading), move || vec![config.clone()]);
    ArtifactBook::open(&dirs.data, store, reach).unwrap()
}

fn page(path: &Path) -> Publish<'_> {
    Publish {
        path,
        title: None,
        summary: None,
        id: None,
        from: None,
        by: Maker {
            session: Some(3),
            title: Some("Sync".to_owned()),
            backend: BackendId::new("codex"),
        },
    }
}

#[test]
fn a_file_is_kept_with_what_it_loads_and_a_version_stays_as_it_was_published() {
    let world = World::new();
    let path = world.write(
        "pages/plan.html",
        "<title>Plan</title><link rel=stylesheet href='css/a.css'><h1>One</h1>",
    );
    world.write(
        "pages/css/a.css",
        "p { background: url('../img/b%20c.png') }",
    );
    world.write("pages/img/b c.png", "a picture");
    world.write("pages/unnamed.txt", "not the page's");

    let first = world.publish(&path).unwrap();
    assert_eq!((first.version, first.title.as_str()), (1, "Plan"));
    assert_eq!(first.problems, Problems::default());
    let id = first.id;
    assert_eq!(
        world.paths(&id, 1),
        ["css/a.css", "img/b c.png", "plan.html"]
    );

    std::fs::write(&path, "<title>Other</title><h1>Two</h1>").unwrap();
    let second = world.again(&id, &path);
    assert_eq!((second.version, second.title.as_str()), (2, "Plan"));

    let world = world.restarted();
    assert_eq!(world.content(&id, 1, "img/b c.png"), "a picture");
    assert!(world.content(&id, 1, "plan.html").contains("One"));
    assert_eq!(world.paths(&id, 2), ["plan.html"]);
    let numbers: Vec<u32> = world
        .book
        .versions(&id)
        .unwrap()
        .iter()
        .map(|version| version.number)
        .collect();
    assert_eq!(numbers, [2, 1]);
    let listed = world.book.list().unwrap().artifacts;
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].version, listed[0].session), (2, Some(3)));
}

#[test]
fn a_folder_is_kept_whole_but_for_what_is_hidden_and_the_hosts_own_files_are_put_in() {
    let world = World::new();
    world.write(
        "site/index.html",
        "<link rel=stylesheet href='floti/page.css'><a href='sub/more.html'>more</a>",
    );
    world.write(
        "site/sub/more.html",
        "<script src='../floti/chart.js'></script>",
    );
    world.write("site/floti/page.css", "an older one");
    world.write("site/.env", "a secret");
    world.write("site/node_modules/x/index.js", "x");
    let site = world.folder.join("site");
    let made = world.publish(&site).unwrap();
    assert_eq!(made.problems, Problems::default());
    assert_eq!(
        world.paths(&made.id, 1),
        [
            "floti/chart.js",
            "floti/page.css",
            "index.html",
            "sub/more.html"
        ]
    );
    assert_eq!(
        world.content(&made.id, 1, PAGE_CSS),
        shipped(PAGE_CSS).unwrap()
    );
}

#[test]
fn what_is_hidden_stays_out_whatever_link_leads_to_it() {
    let world = World::new();
    let index = world.write(
        "site/index.html",
        "<script src='env.txt'></script><img src='assets/key.txt'><img src='shown.txt'>",
    );
    world.write("site/.env", "a secret");
    world.write("site/.private/key.txt", "a secret");
    world.write("site/node_modules/lib/x.js", "x");
    world.write("site/real.txt", "x");
    let site = world.folder.join("site");
    link_file(&site.join(".env"), &site.join("env.txt"));
    link_file(&site.join("real.txt"), &site.join("shown.txt"));
    link_folder(&site.join(".private"), &site.join("assets"));
    link_folder(&site.join("node_modules"), &site.join("modules"));
    link_folder(&site.join("node_modules/lib"), &site.join("lib"));
    link_file(&site.join("node_modules/lib/x.js"), &site.join("x.js"));
    let missing = ["assets/key.txt", "env.txt"];

    let file = world.publish(&index).unwrap();
    assert_eq!(world.paths(&file.id, 1), ["index.html", "shown.txt"]);
    assert_eq!(file.problems.missing, missing);
    let folder = world.publish(&site).unwrap();
    assert_eq!(
        world.paths(&folder.id, 1),
        ["index.html", "real.txt", "shown.txt"]
    );
    assert_eq!(folder.problems.missing, missing);

    world.write(".draft.html", "a secret");
    let page = world.folder.join("page.html");
    link_file(&world.folder.join(".draft.html"), &page);
    let refused = world.publish(&page).unwrap_err();
    assert!(refused.contains("is a hidden file"), "{refused}");
}

#[test]
fn a_version_names_the_session_that_goes_on_with_the_conversation_that_made_it() {
    let world = World::new();
    let id = world
        .publish(&world.write("a.html", "<p>a</p>"))
        .unwrap()
        .id;
    let made_by = || world.book.versions(&id).unwrap()[0].session;
    // Nothing is known of the session, then only the session itself.
    assert_eq!(made_by(), Some(3));
    let sessions = rusqlite::Connection::open(world.dirs.data.join("floti.db")).unwrap();
    let session = |id: u32, backend: &str, started: &str, last: Option<&str>| {
        sessions
            .execute(
                "INSERT INTO sessions (id, name, cwd, argv, status, backend, claude_session_id, \
                 last_claude_session_id) VALUES (?1, 'app', '/w', '[]', 'exited', ?2, ?3, ?4)",
                rusqlite::params![id, backend, started, last],
            )
            .unwrap();
    };
    session(3, "claude-code", "one", None);
    session(4, "claude-code", "another", None);
    session(5, "codex", "one", None);
    assert_eq!(made_by(), Some(3));
    session(6, "claude-code", "ONE", None);
    // It began with the conversation and has gone on to another.
    session(7, "claude-code", "one", Some("another"));
    assert_eq!(made_by(), Some(6));
}

#[test]
fn a_page_is_published_from_any_folder_but_not_a_sign_in_nor_with_one() {
    let world = World::new();
    let elsewhere = world.dirs.folder("elsewhere");
    let page = elsewhere.join("page.html");
    std::fs::write(&page, "<p>there</p>").unwrap();
    let id = world.publish(&page).unwrap().id;
    assert_eq!(world.content(&id, 1, "page.html"), "<p>there</p>");

    let home = &world.dirs.home;
    std::fs::create_dir_all(home).unwrap();
    std::fs::write(home.join("sign-in.html"), "secret").unwrap();
    std::fs::write(home.join("index.html"), "x").unwrap();
    // Under another name it is the same file.
    std::fs::hard_link(home.join("sign-in.html"), elsewhere.join("other.html")).unwrap();
    for path in [
        home.join("sign-in.html"),
        home.clone(),
        elsewhere.join("other.html"),
    ] {
        let refused = world.publish(&path).unwrap_err();
        assert!(refused.contains("holds a sign-in"), "{refused}");
    }
    assert_eq!(world.kept(), [id]);
}

#[test]
fn what_floti_does_not_publish_is_refused_with_why_and_leaves_nothing() {
    let world = World::new();
    let outside = world.dirs.folder("elsewhere");
    std::fs::write(outside.join("page.html"), "x").unwrap();
    std::fs::write(world.config.join("page.html"), "x").unwrap();
    world.write("repo/index.html", "x");
    world.write("repo/.git/HEAD", "ref");
    world.write("bare/a.txt", "x");
    world.write("linked/index.html", "<img src='out/page.html'>");
    link_folder(&outside, &world.folder.join("linked").join("out"));
    // The agent's own folder is met on the way into one that holds it.
    world.write("index.html", "x");

    let folder = &world.folder;
    for (path, why) in [
        (
            world.config.join("page.html"),
            "which Floti never publishes",
        ),
        (folder.join("repo"), "holds a .git"),
        (folder.join("bare"), "has no index.html"),
        (folder.join("bare").join("a.txt"), "is not an .html or .md"),
        (folder.join("gone.html"), "could not be read"),
        (folder.join("linked"), "out leads out of the page's folder"),
        (
            folder.join("linked").join("index.html"),
            "out/page.html leads out of the page's folder",
        ),
        (PathBuf::from("index.html"), "is not a full path"),
    ] {
        let refused = world.publish(&path).unwrap_err();
        assert!(refused.contains(why), "{}: {refused}", path.display());
    }
    std::fs::remove_dir_all(folder.join("repo")).unwrap();
    std::fs::remove_dir(folder.join("linked").join("out"))
        .or_else(|_| std::fs::remove_file(folder.join("linked").join("out")))
        .unwrap();
    let refused = world.publish(folder).unwrap_err();
    assert!(refused.contains("which Floti never publishes"), "{refused}");

    assert_eq!(world.kept(), Vec::<String>::new());
    assert!(world.book.list().unwrap().artifacts.is_empty());
}

#[test]
fn every_agents_config_and_credentials_githubs_sign_in_and_flotis_folders_are_kept_out() {
    let dirs = TestDirs::new();
    let config = dirs.folder("claude config");
    let settings = ClaudeCodeSettings {
        search_first: Vec::new(),
        program: "claude".into(),
        leading_args: Vec::new(),
        config_dir: config.clone(),
        pass_config_dir: true,
        sign_in_var: None,
    };
    let backend: Arc<dyn AgentBackend> = Arc::new(ClaudeCodeBackend::new(
        settings,
        Arc::new(process_tree::Native),
    ));
    let credentials = backend.credential_paths();
    assert!(!credentials.is_empty());
    let backends = [backend];
    let folders = FolderOverrides::under(&dirs.folder("floti"))
        .resolve(&folders::Native, &UserEnv::default())
        .unwrap();
    let env = UserEnv {
        home: Some(dirs.home.clone()),
        vars: [
            ("GH_CONFIG_DIR", dirs.home.join("mine")),
            ("XDG_CONFIG_HOME", dirs.home.join("xdg")),
            ("APPDATA", dirs.home.join("roaming")),
        ]
        .map(|(name, path)| (name.into(), path.into()))
        .into(),
    };
    let kept = protected(
        &backends,
        &AgentConfigFolders::of(&backends),
        &folders,
        &env,
    );
    assert!(kept.contains(&config));
    assert!(credentials.iter().all(|path| kept.contains(path)));
    for folder in [&folders.data, &folders.logs, &folders.config] {
        assert!(kept.contains(folder), "{}", folder.display());
    }
    for gh in ["mine", "xdg/gh", "roaming/GitHub CLI", ".config/gh"] {
        let hosts = source::under(&dirs.home, gh).join("hosts.yml");
        assert!(kept.contains(&hosts), "{}", hosts.display());
    }
}

#[test]
fn a_publish_cut_short_leaves_nothing_after_the_next_start() {
    let world = World::new();
    let id = world
        .publish(&world.write("a.html", "<p>a</p>"))
        .unwrap()
        .id;
    let kept = world.dirs.data.join("artifacts");
    // While it copied, before the row of a second version, and before the
    // row of a first.
    let elsewhere = world.dirs.folder("elsewhere");
    std::fs::write(elsewhere.join("mine.txt"), "mine").unwrap();
    for cut in [
        kept.join(".incoming-1"),
        kept.join(&id).join("2"),
        kept.join("0123456789").join("1"),
    ] {
        std::fs::create_dir_all(&cut).unwrap();
        std::fs::write(cut.join("a.html"), "x").unwrap();
        link_folder(&elsewhere, &cut.join("link"));
    }

    let world = world.restarted();
    assert_eq!(world.kept(), [id.as_str()]);
    assert!(!kept.join(&id).join("2").exists());
    assert!(elsewhere.join("mine.txt").exists());
    assert_eq!(world.content(&id, 1, "a.html"), "<p>a</p>");
    assert_eq!(world.again(&id, &world.folder.join("a.html")).version, 2);
}

#[test]
fn the_start_removes_nothing_through_a_link() {
    let world = World::new();
    let id = world
        .publish(&world.write("a.html", "<p>a</p>"))
        .unwrap()
        .id;
    let kept = world.dirs.data.join("artifacts");
    let elsewhere = world.dirs.folder("elsewhere");
    let moved = elsewhere.join(&id);
    std::fs::rename(kept.join(&id), &moved).unwrap();
    std::fs::create_dir(moved.join("mine")).unwrap();
    std::fs::create_dir(elsewhere.join("mine")).unwrap();

    // One artifact's folder is a link, then the folder of them all.
    link_folder(&moved, &kept.join(&id));
    let world = world.restarted();
    assert!(moved.join("mine").exists());
    assert_eq!(world.content(&id, 1, "a.html"), "<p>a</p>");
    crate::platform::links::remove_tree(&crate::platform::links::Native, &kept).unwrap();
    link_folder(&elsewhere, &kept);
    let world = world.restarted();
    assert!(moved.join("mine").exists() && elsewhere.join("mine").exists());
    assert_eq!(world.content(&id, 1, "a.html"), "<p>a</p>");
}

#[test]
fn markdown_is_shown_as_a_page_and_read_as_text_by_section_as_html_is() {
    let world = World::new();
    let long = "Some words of it. ".repeat(READ_MAX / 30);
    world.write("notes/pic.png", "a picture");
    let path = world.write(
        "notes/way.md",
        &format!(
            "---\ntitle: Which way\nsummary: Two ways to sync\n---\n\n# Ways\n\n\
             ![a picture](pic.png)\n\n<script>alert(1)</script>\n\n\
             ## First\n\n{long}\n\n## Second\n\n{long}\n\n| a | b |\n|---|---|\n| 1 | 2 |\n"
        ),
    );
    let made = world.publish(&path).unwrap();
    assert_eq!(made.title, "Which way");
    let listed = &world.book.list().unwrap().artifacts[0];
    assert_eq!(listed.kind, KeptArtifactKind::Markdown);
    assert_eq!(listed.summary, "Two ways to sync");
    assert_eq!(
        world.paths(&made.id, 1),
        ["floti/page.css", "pic.png", "way.html", "way.md"]
    );
    assert_eq!(world.book.files(&made.id, 1).unwrap().entry, "way.html");
    let shown = world.content(&made.id, 1, "way.html");
    assert!(shown.contains("<h2 id=\"first\">First</h2>"), "{shown}");
    assert!(!shown.contains("alert(1)"));

    let html = world.write(
        "page.html",
        &format!(
            "<h1>Ways</h1><p>intro</p><h2>First</h2><p>{long}</p><h2>Second</h2><p>{long}</p>\
             <table><tr><td>1<td>2</table>"
        ),
    );
    let other = world.publish(&html).unwrap();
    assert_eq!(other.title, "Ways");
    for id in [&made.id, &other.id] {
        let Read::Outline(outline) = world.read(id, None) else {
            panic!("a long page is told by its outline");
        };
        let titles: Vec<&str> = outline.iter().map(|line| line.title.as_str()).collect();
        assert_eq!(titles, ["Ways", "First", "Second"]);
        let Read::Section { text, under } = world.read(id, Some("second")) else {
            panic!("a section");
        };
        assert!(text.starts_with("## Second\n\nSome words"), "{text}");
        assert!(text.ends_with("| 1 | 2 |"), "{text}");
        assert!(under.is_empty());
        assert_eq!(world.read(id, Some("3")), Read::Section { text, under });
        // What does not fit is named, not cut.
        let Read::Section { text, under } = world.read(id, Some("Ways")) else {
            panic!("a section");
        };
        assert!(text.len() < 100, "{text}");
        assert_eq!(under.len(), 2);
    }
    let missing = ReadAsk {
        id: &made.id,
        section: Some("Third"),
        ..ReadAsk::default()
    };
    assert!(
        world
            .book
            .read(&missing)
            .unwrap_err()
            .contains("no section Third")
    );

    // The source, in parts.
    let mut source = String::new();
    let mut from = Some(0);
    while let Some(at) = from {
        let ask = ReadAsk {
            id: &made.id,
            source: Some(at),
            ..ReadAsk::default()
        };
        let Read::Source { path, text, next } = world.book.read(&ask).unwrap().read else {
            panic!("the source");
        };
        assert_eq!(path, "way.md");
        source.push_str(&text);
        from = next;
    }
    assert_eq!(source, std::fs::read_to_string(&path).unwrap());

    let small = world
        .publish(&world.write("small.md", "# Hi\n\nthere"))
        .unwrap();
    assert_eq!(small.title, "Hi");
    assert_eq!(
        world.read(&small.id, None),
        Read::Whole("# Hi\n\nthere".to_owned())
    );
}

#[test]
fn a_chart_in_markdown_stays_with_what_draws_it_and_nothing_else_comes_with_it() {
    let world = World::new();
    let path = world.write(
        "times.md",
        "# Times\n\n<floti-chart type=\"bar\" title=\"By step\" unit=\"min\" stacked \
         onclick=\"alert(1)\" style=\"color:red\">\nStep,Before\nInstall *all*,2.3\n\
         </floti-chart>\n\n<other-chart>x</other-chart>\n",
    );
    let made = world.publish(&path).unwrap();
    assert_eq!(made.problems, Problems::default());
    assert_eq!(
        world.paths(&made.id, 1),
        ["floti/chart.js", "floti/page.css", "times.html", "times.md"]
    );
    let shown = world.content(&made.id, 1, "times.html");
    for attr in [
        "type=\"bar\"",
        "title=\"By step\"",
        "unit=\"min\"",
        "stacked",
    ] {
        assert!(shown.contains(attr), "{attr}: {shown}");
    }
    assert!(shown.contains("Install *all*,2.3"), "{shown}");
    for gone in ["onclick", "color:red", "other-chart"] {
        assert!(!shown.contains(gone), "{gone}: {shown}");
    }
    let Read::Whole(text) = world.read(&made.id, None) else {
        panic!("a short page is read whole");
    };
    assert!(
        text.contains("By step\n\n```\nStep,Before\nInstall"),
        "{text}"
    );
    // A note in the Files view keeps no element of an artifact's.
    let note =
        crate::workspace::render::render_markdown("<floti-chart>a</floti-chart>", None, None);
    assert!(!note.html.contains("floti-chart"));
}

#[test]
fn a_publish_says_what_is_missing_and_what_no_viewer_gives_the_page() {
    let world = World::new();
    world.write(
        "a.css",
        "@import 'gone.css'; p { background: url(https://x.example/i.png) }",
    );
    world.write("other.html", "x");
    let path = world.write(
        "page.html",
        "<link rel=stylesheet href=a.css><img src='gone.png'><img src='/top.png'>\
         <script src='https://cdn.example/x.js'></script><a href='https://x.example'>out</a>\
         <a href='other.html'>other</a><script>fetch('data.json')</script>",
    );
    let made = world.publish(&path).unwrap();
    assert_eq!(
        made.problems,
        Problems {
            missing: ["/top.png", "gone.css (in a.css)", "gone.png", "other.html",]
                .map(str::to_owned)
                .to_vec(),
            outside: [
                "https://cdn.example/x.js",
                "https://x.example/i.png (in a.css)"
            ]
            .map(str::to_owned)
            .to_vec(),
            blocked: vec!["a script makes a request".to_owned()],
        }
    );
    assert_eq!(world.paths(&made.id, 1), ["a.css", "page.html"]);
}

#[test]
fn a_version_made_from_an_older_one_is_refused_with_the_newests_number() {
    let world = World::new();
    let path = world.write("a.html", "a");
    let id = world.publish(&path).unwrap().id;
    let from = |from| Publish {
        id: Some(&id),
        from: Some(from),
        title: Some("Renamed"),
        ..page(&path)
    };
    let second = world.book.publish(&from(1), &|_, _| None).unwrap();
    assert_eq!((second.version, second.title.as_str()), (2, "Renamed"));
    let refused = world.book.publish(&from(1), &|_, _| None).unwrap_err();
    assert!(refused.contains("newest version is 2, not 1"), "{refused}");
    let unknown = Publish {
        id: Some("none"),
        ..page(&path)
    };
    assert_eq!(
        world.book.publish(&unknown, &|_, _| None).unwrap_err(),
        "There is no artifact none."
    );
    assert_eq!(world.kept(), [id.as_str()]);
}

#[test]
fn every_change_is_told_and_a_deleted_artifact_is_gone_with_its_files() {
    let world = World::new();
    let told: Arc<Mutex<Vec<KeptArtifacts>>> = Arc::default();
    let hears = Arc::clone(&told);
    world
        .book
        .on_change(move |list| hears.lock().unwrap().push(list.clone()));
    let path = world.write("a.html", "a");
    let id = world.publish(&path).unwrap().id;
    world.again(&id, &path);

    let png = b"\x89PNG\r\n\x1a\nfirst";
    world.book.draw(&id, 2, png).unwrap();
    world.book.draw(&id, 2, b"\x89PNG\r\n\x1a\nlater").unwrap();
    let picture = world.book.picture(&id, 2).unwrap().unwrap();
    assert_eq!(picture.content_type, "image/png");
    assert_eq!(picture.body.0, png);
    assert_eq!(world.book.picture(&id, 1), Ok(None));
    assert!(world.book.draw(&id, 1, b"<svg>").is_err());
    assert!(world.book.draw(&id, 3, png).is_err());

    world.book.delete(&id).unwrap();
    assert_eq!(world.kept(), Vec::<String>::new());
    assert_eq!(world.book.file(&id, 1, "a.html", 0).status, 404);
    assert!(world.book.delete(&id).is_err());

    let seen: Vec<Option<(u32, bool)>> = told
        .lock()
        .unwrap()
        .iter()
        .map(|list| {
            let first = list.artifacts.first();
            first.map(|artifact| (artifact.version, artifact.picture))
        })
        .collect();
    assert_eq!(
        seen,
        [Some((1, false)), Some((2, false)), Some((2, true)), None]
    );
}

#[test]
fn a_file_is_served_by_the_path_its_version_lists_and_no_other() {
    let world = World::new();
    let id = world.publish(&world.write("a.html", "abcdef")).unwrap().id;
    let part = world.book.file(&id, 1, "a.html", 4);
    assert_eq!((part.total_bytes, part.body.0.as_slice()), (6, &b"ef"[..]));
    assert_eq!(part.content_type, "text/html; charset=utf-8");
    std::fs::write(world.dirs.data.join("artifacts").join("secret"), "x").unwrap();
    for path in ["../../secret", "", "A.html/..", "b.html"] {
        assert_eq!(world.book.file(&id, 1, path, 0).status, 404, "{path}");
    }
    assert_eq!(world.book.file("..", 1, "secret", 0).status, 404);
}

#[test]
fn a_copy_to_change_has_the_source_alone_and_a_changed_one_is_not_written_over() {
    let world = World::new();
    world.write("pic.png", "a picture");
    let path = world.write("way.md", "# Way\n\n![p](pic.png)");
    let id = world.publish(&path).unwrap().id;
    let copy = world.book.edit_copy(&id, &world.folder).unwrap();
    let copies = world.folder.join(".floti").join("artifacts");
    assert_eq!(copy.path, copies.join(&id).join("way.md"));
    assert_eq!(copy.version, 1);
    assert!(copies.join(&id).join("pic.png").exists());
    assert!(!copies.join(&id).join("way.html").exists());
    assert!(!copies.join(&id).join("floti").exists());
    assert_eq!(
        std::fs::read_to_string(copies.join(".gitignore")).unwrap(),
        "*\n"
    );

    std::fs::write(&copy.path, "# Changed").unwrap();
    let refused = world.book.edit_copy(&id, &world.folder).unwrap_err();
    assert!(refused.contains("never published"), "{refused}");
    world.again(&id, &copy.path);
    let next = world.book.edit_copy(&id, &world.folder).unwrap();
    assert_eq!(next.version, 2);
    // Version 2 names no picture, so its copy has none.
    assert!(!copies.join(&id).join("pic.png").exists());

    let away = world.dirs.folder("elsewhere");
    let linked = world.dirs.folder("linked session");
    link_folder(&away, &linked.join(".floti"));
    assert!(world.book.edit_copy(&id, &linked).is_err());
}

#[test]
fn a_search_finds_every_word_in_what_an_artifact_says_with_titles_first() {
    let world = World::new();
    let ids = [
        ("a.html", "<title>Sync plan</title>"),
        (
            "b.html",
            "<title>Other</title><p>how to SYNC over a plan</p>",
        ),
        ("c.html", "<title>Third</title>"),
    ]
    .map(|(name, html)| world.publish(&world.write(name, html)).unwrap().id);
    let found = |text| -> Vec<String> {
        let found = world.book.find(text).unwrap();
        found.into_iter().map(|artifact| artifact.id).collect()
    };
    assert_eq!(found(Some("sync Plan")), ids[..2]);
    assert_eq!(found(Some("nothing")), Vec::<String>::new());
    assert_eq!(found(None).len(), 3);
}

// ---------------------------------------------------------------------------
// The links, and what they open
// ---------------------------------------------------------------------------

const NAME: &str = "computer.example.ts.net";

/// What a listener answers `method path` asked under `host`: its status, its
/// headers in lower case, and its body.
async fn answer(at: SocketAddr, method: &str, path: &str, host: &str) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(at).await.unwrap();
    let ask = format!("{method} {path} HTTP/1.1\r\n{host}Connection: close\r\n\r\n");
    stream.write_all(ask.as_bytes()).await.unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).await.unwrap();
    let end = bytes
        .windows(4)
        .position(|at| at == b"\r\n\r\n")
        .expect("an answer's headers");
    let head = String::from_utf8(bytes[..end].to_vec()).unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_lowercase(), bytes.split_off(end + 4))
}

async fn get(at: SocketAddr, path: &str) -> (u16, String) {
    let host = format!("Host: {NAME}:7440\r\n");
    let (status, _, body) = answer(at, "GET", path, &host).await;
    (status, String::from_utf8(body).unwrap())
}

/// The id of the link `artifact` has for `reach`.
fn link_of(book: &ArtifactBook, artifact: &str, reach: Audience) -> Option<String> {
    let links = book.links().unwrap();
    links
        .into_iter()
        .find(|link| link.artifact == artifact && link.reach == reach)
        .map(|link| link.id)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_opens_the_newest_version_for_its_reach_until_it_is_stopped_and_nothing_else_does() {
    let world = World::new();
    let page = world.write("page.html", "<title>P</title><img src='a b.svg'>one");
    world.write("a b.svg", "<svg/>");
    let id = world.publish(&page).unwrap().id;
    let other = world.write("other.html", "<title>Other</title>other");
    let other = world.publish(&other).unwrap().id;
    let (user, agent) = (ShareAsker::User, ShareAsker::Agent);
    world.book.link(&id, Audience::Tailnet, 7440, user).unwrap();
    world.book.link(&id, Audience::Tailnet, 1, agent).unwrap();
    world
        .book
        .link(&other, Audience::Public, 443, agent)
        .unwrap();
    let links = world.book.links().unwrap();
    assert_eq!(links.len(), 2, "a second ask leaves the link as it is");
    assert_eq!((links[0].port, links[0].by), (7440, user));
    let link = link_of(&world.book, &id, Audience::Tailnet).unwrap();
    let public = link_of(&world.book, &other, Audience::Public).unwrap();
    assert!(link.len() >= 22 && link != public);

    let world = world.restarted();
    page_again(&world, &id);
    let book = Arc::new(world.book);
    let tailnet = open_door(Arc::downgrade(&book), Audience::Tailnet, NAME).unwrap();
    let internet = open_door(Arc::downgrade(&book), Audience::Public, NAME).unwrap();
    assert!(tailnet.at.ip().is_loopback() && internet.at.ip().is_loopback());
    let (status, body) = get(tailnet.at, &format!("/{link}/")).await;
    assert!(status == 200 && body.contains("two"), "{body}");
    assert_eq!(
        get(tailnet.at, &format!("/{link}/a%20b.svg?x=1")).await,
        (200, "<svg/>".to_owned())
    );
    assert_eq!(get(internet.at, &format!("/{public}/")).await.0, 200);
    for path in [
        "/",
        "/artifacts",
        &format!("/{id}/"),
        &format!("/{link}/other.html"),
        &format!("/{link}/../{link}/none"),
        &format!("/{link}/%2e%2e/page.html"),
        &format!("/{link}/%zz"),
        &format!("//{link}//"),
        // Another reach's.
        &format!("/{public}/"),
    ] {
        assert_eq!(get(tailnet.at, path).await.0, 404, "{path}");
    }
    assert_eq!(get(internet.at, &format!("/{link}/")).await.0, 404);

    let at = format!("/{link}/");
    let named = format!("Host: {}\r\n", NAME.to_uppercase());
    let (status, head, body) = answer(tailnet.at, "HEAD", &at, &named).await;
    assert_eq!((status, body.len()), (200, 0));
    for header in [
        "content-security-policy: sandbox",
        "connect-src 'none'",
        "content-type: text/html; charset=utf-8",
        "referrer-policy: no-referrer",
        "x-robots-tag: noindex",
        "x-content-type-options: nosniff",
        "cache-control: no-cache",
    ] {
        assert!(head.contains(header), "{header}: {head}");
    }
    let tag = head.lines().find_map(|line| line.strip_prefix("etag: "));
    let known = format!("{named}If-None-Match: W/{}\r\n", tag.unwrap());
    let (status, _, body) = answer(tailnet.at, "GET", &at, &known).await;
    assert_eq!((status, body.len()), (304, 0));
    let (status, head, _) = answer(tailnet.at, "GET", at.trim_end_matches('/'), &named).await;
    assert!(status == 308 && head.contains(&format!("location: {}", at.to_lowercase())));
    assert_eq!(answer(tailnet.at, "POST", &at, &named).await.0, 404);
    for host in [
        "127.0.0.1",
        "evil.example.com",
        "computer.example.ts.net.evil.example.com",
    ] {
        let host = format!("Host: {host}\r\n");
        assert_eq!(answer(tailnet.at, "GET", &at, &host).await.0, 404, "{host}");
    }

    // Stopped, it answers no more, and shared again it is at another address.
    assert!(!book.unlink(&id, Some(Audience::Public)).unwrap());
    assert_eq!(get(tailnet.at, &at).await.0, 200, "the other is left");
    assert!(!book.is_public(&id) && book.is_public(&other));
    assert!(book.unlink(&id, None).unwrap());
    assert!(book.unlink("none", None).unwrap_err().contains("none"));
    assert_eq!(get(tailnet.at, &at).await.0, 404);
    book.link(&id, Audience::Tailnet, 7440, user).unwrap();
    assert_eq!(get(tailnet.at, &at).await.0, 404);
    assert_ne!(link_of(&book, &id, Audience::Tailnet), Some(link));
    // And a deleted one has none.
    let mut moved = book.links_moved();
    moved.borrow_and_update();
    book.delete(&other).unwrap();
    assert!(moved.has_changed().unwrap());
    assert_eq!(link_of(&book, &other, Audience::Public), None);
    assert_eq!(get(internet.at, &format!("/{public}/")).await.0, 404);
    let unknown = book.link("none", Audience::Public, 443, agent);
    assert!(unknown.unwrap_err().contains("none"));
}

#[test]
fn what_an_agent_deleted_comes_back_with_its_versions_and_links_until_the_host_stops() {
    let world = World::new();
    let path = world.write("a.html", "<title>Plan</title>one");
    let id = world.publish(&path).unwrap().id;
    world.write("a.html", "<title>Plan</title>two");
    world.again(&id, &path);
    let agent = ShareAsker::Agent;
    world.book.link(&id, Audience::Public, 443, agent).unwrap();
    let link = link_of(&world.book, &id, Audience::Public);

    assert_eq!(world.book.delete_held(&id).as_deref(), Ok("Plan"));
    assert_eq!(world.book.file(&id, 1, "a.html", 0).status, 404);
    assert_eq!(link_of(&world.book, &id, Audience::Public), None);
    assert!(world.book.delete_held(&id).is_err());

    world.book.restore(&id).unwrap();
    assert!(world.content(&id, 1, "a.html").contains("one"));
    assert!(world.content(&id, 2, "a.html").contains("two"));
    assert_eq!(link_of(&world.book, &id, Audience::Public), link);
    assert_eq!(world.kept(), std::slice::from_ref(&id));
    assert!(world.book.restore(&id).is_err(), "it is back already");

    world.book.delete_held(&id).unwrap();
    let world = world.restarted();
    assert_eq!(world.kept(), Vec::<String>::new());
    assert!(world.book.restore(&id).is_err());
}

#[test]
fn only_the_last_ten_deleted_artifacts_are_held() {
    let world = World::new();
    let path = world.write("a.html", "a");
    let ids: Vec<String> = (0..11).map(|_| world.publish(&path).unwrap().id).collect();
    for id in &ids {
        world.book.delete_held(id).unwrap();
    }
    assert_eq!(world.kept().len(), 10);
    assert!(world.book.restore(&ids[0]).is_err());
    world.book.restore(&ids[1]).unwrap();
}

/// Publishes a next version of the page `id`, which says two.
fn page_again(world: &World, id: &str) {
    let page = world.write("page.html", "<title>P</title><img src='a b.svg'>two");
    assert_eq!(world.again(id, &page).version, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shared_markdown_artifact_opens_as_its_page_and_never_as_its_source() {
    let world = World::new();
    let page = world.write("notes.md", "# Notes\n\nSome **text**.");
    let id = world.publish(&page).unwrap().id;
    let user = ShareAsker::User;
    world.book.link(&id, Audience::Tailnet, 7440, user).unwrap();
    let link = link_of(&world.book, &id, Audience::Tailnet).unwrap();
    let files = world.paths(&id, 1);
    assert!(files.iter().any(|path| path == "notes.md"), "{files:?}");
    let book = Arc::new(world.book);
    let door = open_door(Arc::downgrade(&book), Audience::Tailnet, NAME).unwrap();
    let (status, body) = get(door.at, &format!("/{link}/")).await;
    assert!(
        status == 200 && body.contains("<strong>text</strong>"),
        "{body}"
    );
    for path in ["notes.md", "notes%2emd", "NOTES.md"] {
        assert_eq!(get(door.at, &format!("/{link}/{path}")).await.0, 404);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_of_several_pieces_arrives_whole() {
    let world = World::new();
    let page = world.write("page.html", "<title>P</title><img src='big.svg'>");
    let len = serve::PIECE_LEN * 3 + 17;
    let big: String = ('a'..='z').cycle().take(len).collect();
    world.write("big.svg", &big);
    let id = world.publish(&page).unwrap().id;
    let user = ShareAsker::User;
    world.book.link(&id, Audience::Public, 443, user).unwrap();
    let link = link_of(&world.book, &id, Audience::Public).unwrap();
    let book = Arc::new(world.book);
    let door = open_door(Arc::downgrade(&book), Audience::Public, NAME).unwrap();
    let host = format!("Host: {NAME}\r\n");
    let (status, head, body) = answer(door.at, "GET", &format!("/{link}/big.svg"), &host).await;
    assert_eq!(status, 200);
    assert!(head.contains(&format!("content-length: {len}")), "{head}");
    assert!(body == big.as_bytes());
}

/// The start of what a listener answers `path`, on a connection that takes no
/// more of it yet.
async fn begin(at: SocketAddr, path: &str) -> TcpStream {
    let mut stream = TcpStream::connect(at).await.unwrap();
    let ask = format!("GET {path} HTTP/1.1\r\nHost: {NAME}\r\nConnection: close\r\n\r\n");
    stream.write_all(ask.as_bytes()).await.unwrap();
    let mut start = [0; 12];
    stream.read_exact(&mut start).await.unwrap();
    assert_eq!(&start, b"HTTP/1.1 200");
    stream
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_a_download_under_way_and_the_stop_of_another_does_not() {
    let world = World::new();
    let page = world.write("page.html", "<title>P</title><img src='big.svg'>");
    // More than a connection's buffers hold on either side.
    let len = 11 * 1024 * 1024;
    world.write("big.svg", &"x".repeat(len));
    let id = world.publish(&page).unwrap().id;
    let other = world.write("other.html", "<title>Other</title>");
    let other = world.publish(&other).unwrap().id;
    for id in [&id, &other] {
        let agent = ShareAsker::Agent;
        world.book.link(id, Audience::Public, 443, agent).unwrap();
    }
    let path = format!(
        "/{}/big.svg",
        link_of(&world.book, &id, Audience::Public).unwrap()
    );
    let book = Arc::new(world.book);
    let door = open_door(Arc::downgrade(&book), Audience::Public, NAME).unwrap();

    let mut goes_on = begin(door.at, &path).await;
    book.unlink(&other, None).unwrap();
    let mut rest = Vec::new();
    goes_on.read_to_end(&mut rest).await.unwrap();
    assert!(rest.len() > len, "{}", rest.len());

    let mut ends = begin(door.at, &path).await;
    book.unlink(&id, None).unwrap();
    let mut rest = Vec::new();
    // Cut off, whichever way the OS says so.
    let _ = ends.read_to_end(&mut rest).await;
    assert!(rest.len() < len, "{}", rest.len());
}

#[tokio::test(start_paused = true)]
async fn a_connection_on_which_nothing_moves_is_given_up() {
    let (moves, seen) = tokio::sync::watch::channel(());
    let begun = tokio::time::Instant::now();
    let given_up = tokio::spawn(serve::stalled(seen));
    for _ in 0..3 {
        tokio::time::sleep(serve::STALLED_AFTER / 2).await;
        moves.send_replace(());
    }
    given_up.await.unwrap();
    assert_eq!(begun.elapsed(), serve::STALLED_AFTER * 5 / 2);
}

#[test]
fn a_links_address_is_not_printed() {
    let link = ArtifactLink {
        artifact: "a1".to_owned(),
        reach: Audience::Public,
        id: "k7secret".to_owned(),
        port: 443,
        by: ShareAsker::User,
    };
    let printed = format!("{link:?}");
    assert!(
        printed.contains("a1") && !printed.contains("k7"),
        "{printed}"
    );
}
