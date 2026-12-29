//! Protocol 4.44 tells the plugin pages a session and those below it are about.

use floti_protocol::channels::agent_desktop::DesktopOpen;
use floti_protocol::channels::sessions::PluginLink;
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_43: ProtocolVersion = ProtocolVersion::new(4, 43);
const V4_44: ProtocolVersion = ProtocolVersion::new(4, 44);

#[test]
fn protocol_4_44_adds_the_plugin_links_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_44);
    assert_eq!(negotiate(V4_44, V4_43), Ok(V4_43));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_44)
        .expect("4.44 has a record");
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
            "PluginLink",
            "PluginLinks",
            "PluginLinksEvent",
            "TakeLinkRequest",
            "session:links",
            "session:takeLink",
        ]
    );
    assert_eq!(named(false), ["DesktopOpen"]);
}

#[test]
fn a_link_says_only_what_it_has_and_a_page_is_opened_by_its_parameters() {
    let link = json!({
        "id": "ledger/entry?{\"id\":7}",
        "plugin": "ledger",
        "tab": "entry",
        "params": { "id": 7.0 },
        "title": "Rent",
        "at": 9,
    });
    let read: PluginLink = serde_json::from_value(link.clone()).unwrap();
    assert_eq!((&read.note, &read.text, &read.child), (&None, &None, &None));
    assert_eq!(serde_json::to_value(read).unwrap(), link);
    let open = json!({
        "view": "plugin",
        "plugin": "ledger",
        "tab": "entry",
        "params": { "id": "7" },
        "title": "Rent",
    });
    let read: DesktopOpen = serde_json::from_value(open.clone()).unwrap();
    assert!(matches!(read, DesktopOpen::Plugin { .. }));
    assert_eq!(serde_json::to_value(read).unwrap(), open);
}
