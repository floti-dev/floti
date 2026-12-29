//! Protocol 4.43 tells the files a session and those below it changed.

use floti_protocol::channels::agent_desktop::DesktopOpen;
use floti_protocol::channels::sessions::{ChangedFile, FileEditsPage};
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_42: ProtocolVersion = ProtocolVersion::new(4, 42);
const V4_43: ProtocolVersion = ProtocolVersion::new(4, 43);

#[test]
fn protocol_4_43_adds_the_changed_files_and_an_optional_field_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_43);
    assert_eq!(negotiate(V4_43, V4_42), Ok(V4_42));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_43)
        .expect("4.43 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named = |added| {
        let mut names: Vec<_> = differences
            .iter()
            .filter(|difference| (difference.change == Change::Added) == added)
            .map(|difference| difference.name.as_str())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(
        named(true),
        [
            "ChangedFile",
            "ChangedFiles",
            "ChangedFilesEvent",
            "FileEditsPage",
            "FileEditsRequest",
            "RecordedEdit",
            "session:changes",
            "session:fileEdits",
        ]
    );
    assert_eq!(named(false), ["DesktopOpen"]);
}

#[test]
fn what_does_not_hold_of_a_file_is_left_out() {
    let file = json!({
        "path": "/work/a.ts",
        "name": "a.ts",
        "added": 2,
        "removed": 1,
        "deleted": false,
        "at": 7,
    });
    let read: ChangedFile = serde_json::from_value(file.clone()).unwrap();
    assert_eq!((&read.file, &read.child), (&None, &None));
    assert_eq!(serde_json::to_value(read).unwrap(), file);
    let page = json!({ "edits": [], "lost": 0 });
    let read: FileEditsPage = serde_json::from_value(page.clone()).unwrap();
    assert_eq!(serde_json::to_value(read).unwrap(), page);
}

#[test]
fn a_file_an_older_host_opens_is_opened_as_a_file() {
    let older = json!({ "view": "file", "root": "/work", "path": "/work/a.ts" });
    let open: DesktopOpen = serde_json::from_value(older.clone()).unwrap();
    assert!(matches!(open, DesktopOpen::File { changes: false, .. }));
    assert_eq!(serde_json::to_value(open).unwrap(), older);
}
