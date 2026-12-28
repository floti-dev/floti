//! `floti update --preview`: which preview it picks, what it refuses, and
//! that it replaces floti and the app together.

use super::*;
use crate::add::{desktop_file, desktop_sums_name};
use crate::update::preview::{PER_PAGE, floti_file, floti_sums_name, newest, page_url};

const NEWER: &str = "2.1.0-preview.2";

/// A release as GitHub lists it, holding `files`.
fn listed(version: &str, files: &[String]) -> serde_json::Value {
    let assets: Vec<_> = files
        .iter()
        .map(|name| serde_json::json!({"name": name, "size": 1}))
        .collect();
    serde_json::json!({
        "tag_name": format!("v{version}"),
        "draft": false,
        "prerelease": true,
        "assets": assets,
    })
}

/// The files of `version` for `target`.
fn files(version: &str, target: &str) -> Vec<String> {
    let version = Version::parse(version).unwrap();
    std::iter::once(floti_file(&version, target))
        .chain(desktop_file(&version, target))
        .collect()
}

fn serve_page(network: &FakeNetwork, page: usize, entries: &[serde_json::Value]) {
    let url = page_url(&Url::parse(RELEASE_LIST).unwrap(), page);
    let body = serde_json::to_vec(entries).unwrap();
    network.serve(url.as_str(), Served::Body(body));
}

/// The newest preview for `target` when the list's first page is `entries`.
fn picked(entries: &[serde_json::Value], target: &str) -> Option<String> {
    let network = FakeNetwork::default();
    serve_page(&network, 1, entries);
    newest(&network, &Url::parse(RELEASE_LIST).unwrap(), target)
        .unwrap()
        .map(|version| version.to_string())
}

/// What a published preview's floti and app hold.
fn contents(version: &str) -> (Vec<u8>, Vec<u8>) {
    (
        format!("floti {version}").into_bytes(),
        format!("the app {version}").into_bytes(),
    )
}

impl World {
    /// Serves the preview `version` for this computer, signed as a release
    /// is, with its two lists.
    fn publish_preview(&self, version: &str) {
        let parsed = Version::parse(version).unwrap();
        let (floti, app) = contents(version);
        let app_file = desktop_file(&parsed, TARGET).unwrap();
        for (file, list, bytes) in [
            (
                floti_file(&parsed, TARGET),
                floti_sums_name(&parsed),
                &floti,
            ),
            (app_file, desktop_sums_name(&parsed), &app),
        ] {
            let sums = format!("{}  {file}\n", hex_digest(bytes));
            self.serve_in_release(version, &list, sums.as_bytes());
            self.serve_in_release(version, &file, bytes);
        }
    }

    fn serve_in_release(&self, version: &str, file: &str, bytes: &[u8]) {
        self.serve_signed(
            &format!("{RELEASES}v{version}/{file}"),
            bytes,
            &format!("floti {version} {file}"),
        );
    }

    fn to_newest(&self) {
        self.preview.replace(Some(Preview::Newest));
    }

    fn to_named(&self, version: &str) {
        let version = Version::parse(version).unwrap();
        self.preview.replace(Some(Preview::Named(version)));
    }

    /// Goes to the newest preview, which is `version`, published whole.
    fn with_newest(version: &str) -> Self {
        let world = Self::new();
        world.publish_preview(version);
        serve_page(
            &world.network,
            1,
            &[listed(version, &files(version, TARGET))],
        );
        world.to_newest();
        world
    }
}

#[test]
fn the_highest_preview_with_this_computer_s_files_is_picked() {
    let windows_only = listed(
        "2.1.0-preview.11",
        &files("2.1.0-preview.11", "windows-x64"),
    );
    let entries = [
        listed("2.1.0-preview.9", &files("2.1.0-preview.9", "macos-arm64")),
        windows_only,
        listed(
            "2.1.0-preview.10",
            &files("2.1.0-preview.10", "macos-arm64"),
        ),
        // Its floti alone, where there is an app for this kind of computer.
        listed(
            "2.1.0-preview.12",
            &files("2.1.0-preview.12", "macos-arm64")[..1],
        ),
    ];
    assert_eq!(
        picked(&entries, "macos-arm64").as_deref(),
        Some("2.1.0-preview.10")
    );
    assert_eq!(
        picked(&entries, "windows-x64").as_deref(),
        Some("2.1.0-preview.11")
    );
    // No desktop app is made for this one, so its floti is enough.
    let server = [listed(NEWER, &files(NEWER, "linux-arm64"))];
    assert_eq!(picked(&server, "linux-arm64").as_deref(), Some(NEWER));
    assert_eq!(picked(&server, "linux-x64"), None);
}

#[test]
fn stable_releases_drafts_and_entries_that_cannot_be_read_are_skipped() {
    let with = |version: &str, field: &str, value: serde_json::Value| {
        let mut entry = listed(version, &files(version, TARGET));
        entry[field] = value;
        entry
    };
    let entries = [
        with("3.0.0", "prerelease", false.into()),
        listed("3.0.1", &files("3.0.1", TARGET)),
        with("3.0.0-preview.1", "draft", true.into()),
        with("3.0.0-preview.2", "assets", "none".into()),
        with("3.0.0-preview.3", "tag_name", "nightly".into()),
        serde_json::json!(null),
        listed(NEWER, &files(NEWER, TARGET)),
    ];
    assert_eq!(picked(&entries, TARGET).as_deref(), Some(NEWER));
}

#[test]
fn a_full_page_is_followed_by_the_next() {
    let network = FakeNetwork::default();
    let full: Vec<_> = (0..PER_PAGE)
        .map(|_| listed("1.0.0-preview.1", &[]))
        .collect();
    serve_page(&network, 1, &full);
    serve_page(&network, 2, &[listed(NEWER, &files(NEWER, TARGET))]);
    let found = newest(&network, &Url::parse(RELEASE_LIST).unwrap(), TARGET).unwrap();
    assert_eq!(found.unwrap().to_string(), NEWER);
    assert_eq!(network.asked().len(), 2);
}

#[test]
fn a_rate_limit_is_said_in_one_plain_line() {
    for status in [403, 429] {
        let world = World::new();
        world.to_newest();
        let url = page_url(&Url::parse(RELEASE_LIST).unwrap(), 1);
        world.network.serve(url.as_str(), Served::Status(status));
        let err = world.update(&world.installs(true), 0, None).error();
        assert_eq!(
            failure_line(&err),
            "GitHub takes no more requests from this network for now. Try again in an hour, or name the preview. Nothing was updated."
        );
    }
}

#[test]
fn an_open_app_quits_and_opens_again_on_the_preview_with_the_host_moved_between() {
    let world = World::with_newest(NEWER);
    let installs = world.installs(true).at_version(RUNNING);
    let run = world.update(&installs, 1, None);
    assert_eq!(
        run.result.unwrap(),
        Outcome::Updated {
            version: NEWER.into(),
            floti: true,
            desktop: Some(APP.into()),
        }
    );
    let (floti, app) = contents(NEWER);
    assert_eq!(world.binary(), floti);
    assert_eq!(*installs.desktop_installs.lock().unwrap(), vec![app]);
    let opened = world.dirs.folder("apps").join(APP).join("Floti.exe");
    assert_eq!(
        *world.done.borrow(),
        [
            "follow".to_owned(),
            "relaunch".to_owned(),
            format!("open {}", opened.display())
        ]
    );
    assert_eq!(world.leftovers(), Vec::<String>::new());
}

#[test]
fn an_app_the_host_cannot_ask_to_quit_is_left_for_the_user_to_quit() {
    let world = World::with_newest(NEWER);
    let _ = world.follow.replace(Err("no host is running".into()));
    let run = world.update(&world.installs(true), 1, None);
    assert!(run.result.is_ok(), "{}", run.out);
    assert!(
        run.out
            .contains("Floti could not be asked to quit (no host is running); quit it yourself."),
        "{}",
        run.out
    );
}

#[test]
fn the_remembered_channel_is_neither_read_nor_changed() {
    let world = World::with_newest(NEWER);
    channel::remember(&world.dirs.data, "beta").unwrap();
    let run = world.update(&world.installs(false), 0, None);
    assert!(run.result.is_ok(), "{}", run.out);
    assert_eq!(channel::remembered(&world.dirs.data), "beta");
    let asked = world.network.asked();
    assert!(
        !asked.iter().any(|url| url.starts_with(MANIFEST)),
        "{asked:?}"
    );
}

#[test]
fn a_named_preview_is_gone_to_without_reading_the_list() {
    let world = World::with_newest("2.1.0-preview.3");
    world.publish_preview(NEWER);
    world.to_named(NEWER);
    let run = world.update(&world.installs(true), 0, None);
    assert!(run.result.is_ok(), "{}", run.out);
    assert_eq!(world.binary(), contents(NEWER).0);
    let asked = world.network.asked();
    assert!(
        !asked.iter().any(|url| url.starts_with(RELEASE_LIST)),
        "{asked:?}"
    );
}

#[test]
fn an_equal_or_older_preview_changes_nothing_and_says_why() {
    let running = "2.1.0-preview.2";
    let older = "2.1.0-preview.1";
    for (named, version, said) in [
        (true, running, "floti 2.1.0-preview.2 is already installed."),
        (
            false,
            running,
            "floti 2.1.0-preview.2 is already the newest preview.",
        ),
        (
            true,
            older,
            "floti 2.1.0-preview.2 is newer than 2.1.0-preview.1, and floti never goes back to an older version.",
        ),
        (
            false,
            older,
            "floti 2.1.0-preview.2 is newer than the newest preview, 2.1.0-preview.1.",
        ),
    ] {
        let world = World::with_newest(version);
        world.running_version.set(running);
        if named {
            world.to_named(version);
        }
        // An app older than both is not brought to an older preview either.
        let app = if version == older { RUNNING } else { running };
        let installs = world.installs(true).at_version(app);
        let run = world.update(&installs, 0, None);
        assert!(run.out.contains(said), "{}", run.out);
        assert!(matches!(run.result, Ok(Outcome::UpToDate { .. })));
        assert_eq!(world.binary(), b"old floti");
        assert!(installs.desktop_installs.lock().unwrap().is_empty());
        assert!(world.done.borrow().is_empty());
    }
}

#[test]
fn with_floti_there_already_an_older_app_is_updated_alone() {
    let world = World::with_newest(NEWER);
    world.running_version.set(NEWER);
    let installs = world.installs(true).at_version(RUNNING);
    let run = world.update(&installs, 0, None);
    assert_eq!(
        run.result.unwrap(),
        Outcome::Updated {
            version: NEWER.into(),
            floti: false,
            desktop: Some(APP.into()),
        }
    );
    assert_eq!(world.binary(), b"old floti");
    assert_eq!(world.relaunches.get(), 0);
}

#[test]
fn a_version_with_no_release_or_that_is_no_preview_is_said() {
    let world = World::new();
    for (version, said) in [
        (NEWER, "there is no preview 2.1.0-preview.2."),
        ("2.1.0", "2.1.0 is not a preview."),
    ] {
        world.to_named(version);
        let err = world.update(&world.installs(true), 0, None).error();
        assert_eq!(err.to_string(), said);
    }
    assert_eq!(world.binary(), b"old floti");
}

#[test]
fn a_computer_with_no_preview_is_told_so_and_nothing_fails() {
    let world = World::new();
    serve_page(&world.network, 1, &[]);
    world.to_newest();
    let run = world.update(&world.installs(true), 0, None);
    assert_eq!(run.result.unwrap(), Outcome::NothingPublished);
    assert!(
        run.out.contains("There is no preview for linux-x64 yet."),
        "{}",
        run.out
    );
}

#[test]
fn a_file_or_list_that_fails_its_check_leaves_floti_and_the_app_as_they_were() {
    let version = Version::parse(NEWER).unwrap();
    for file in [
        floti_sums_name(&version),
        desktop_sums_name(&version),
        floti_file(&version, TARGET),
        desktop_file(&version, TARGET).unwrap(),
    ] {
        let world = World::with_newest(NEWER);
        world.network.serve(
            &format!("{RELEASES}v{NEWER}/{file}"),
            Served::Body(b"something else".to_vec()),
        );
        let installs = world.installs(true);
        let err = world.update(&installs, 0, None).error();
        assert!(
            matches!(&err, UpdateError::BadSignature { file: named } if *named == file),
            "{file}: {err}"
        );
        assert_eq!(world.binary(), b"old floti", "{file}");
        assert!(installs.desktop_installs.lock().unwrap().is_empty());
        assert!(world.done.borrow().is_empty());
        assert_eq!(world.leftovers(), Vec::<String>::new());
    }

    // Signed, but not the file its list names.
    let world = World::with_newest(NEWER);
    let app = desktop_file(&version, TARGET).unwrap();
    world.serve_in_release(NEWER, &app, b"another app");
    let err = world.update(&world.installs(true), 0, None).error();
    assert!(matches!(err, UpdateError::WrongSha256 { .. }), "{err}");
    assert_eq!(world.binary(), b"old floti");
}

#[test]
fn preview_is_taken_with_a_version_or_none_and_with_no_other_option() {
    let parse = |list: &[&str]| {
        super::super::parse(&list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
    };
    let options = |preview| {
        Some(Options {
            preview: Some(preview),
            ..Options::default()
        })
    };
    assert_eq!(parse(&["--preview"]), options(Preview::Newest));
    assert_eq!(
        parse(&["--preview", NEWER]),
        options(Preview::Named(Version::parse(NEWER).unwrap()))
    );
    for bad in [
        &["--preview", "latest"][..],
        &["--preview", NEWER, NEWER],
        &["--preview", "--channel", "beta"],
        &["--channel", "beta", "--preview"],
        &["--preview", "--floti-only"],
        &["--from-desktop", "--preview"],
        &["--desktop-to-floti", "--preview"],
    ] {
        assert_eq!(parse(bad), None, "{bad:?}");
    }
}
