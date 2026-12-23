//! A client on 4.20 and a host on 4.21 talk as before: protocol 4.21 adds a
//! phone's registration for messages, the relay they go through, what a phone is
//! told of each session, the device last used, a mark that makes a queued text safe
//! to send again and the commands a session takes, and changes nothing else.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::common::{NotifyLevel, SessionNotifyLevel};
use floti_protocol::channels::push::{PushAddress, PushRegistration};
use floti_protocol::channels::sessions::{
    ENQUEUE_ONCE_LEN, EnqueueMessageRequest, SetNotifyRequest,
};
use floti_protocol::channels::workspace::{HostSettings, HostSettingsPatch};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{Bytes, PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_20: ProtocolVersion = ProtocolVersion::new(4, 20);
const V4_21: ProtocolVersion = ProtocolVersion::new(4, 21);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_21_adds_registrations_levels_the_last_used_once_and_commands_and_changes_nothing_else()
 {
    assert!(PROTOCOL_VERSION >= V4_21);
    let differences = differences(&record_text(V4_20), &record_text(V4_21)).unwrap();
    let named = |part: Part, change: Change| {
        let mut names: Vec<&str> = differences
            .iter()
            .filter(|difference| difference.part == part && difference.change == change)
            .map(|difference| difference.name.as_str())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(
        named(Part::Channel, Change::Added),
        [
            "client:used",
            "push:register",
            "push:unregister",
            "session:commands",
            "session:setNotify"
        ]
    );
    assert_eq!(
        named(Part::Type, Change::Added),
        [
            "NotifyLevel",
            "PushAddress",
            "PushRegistration",
            "SessionCommand",
            "SessionNotifyLevel",
            "SetNotifyRequest"
        ]
    );
    // The ones that gained an optional field.
    assert_eq!(
        named(Part::Type, Change::Changed),
        [
            "EnqueueMessageRequest",
            "HostSettings",
            "HostSettingsPatch",
            "SessionRecord"
        ]
    );
    assert_eq!(differences.len(), 15);
}

#[test]
fn a_4_20_hosts_settings_read_as_the_relay_there_is() {
    assert_eq!(negotiate(V4_21, V4_20), Ok(V4_20));
    let older: HostSettings = from_payload(
        &to_payload(&json!({
            "scanRoots": [],
            "pinnedProjects": [],
            "firstRunCompletedAt": null,
            "backendPaths": {},
            "terminalShell": null,
            "transcriptArchiveMaxBytes": 1024,
            "browserMcp": true,
            "browserMcpLocalOnly": false,
            "sessionMcp": true,
            "restoreWithoutAsking": false,
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(older.push_relay, "https://push.floti.dev");
    assert_eq!(older.notify_default, NotifyLevel::Every);
    assert!(!older.notify_from_computer);

    let patch = HostSettingsPatch {
        push_relay: Some("https://push.example".into()),
        notify_default: Some(NotifyLevel::NeedsMe),
        notify_from_computer: Some(true),
        ..HostSettingsPatch::default()
    };
    let wire: Value = from_payload(&to_payload(&patch).unwrap()).unwrap();
    assert_eq!(
        wire,
        json!({ "pushRelay": "https://push.example", "notifyDefault": "needsMe", "notifyFromComputer": true })
    );
}

#[test]
fn a_text_without_once_is_what_4_20_sent_and_with_it_reads_back() {
    let plain = EnqueueMessageRequest {
        host_session_id: 4,
        text: "look".into(),
        pictures: Vec::new(),
        once: None,
    };
    let wire: Value = from_payload(&to_payload(&plain).unwrap()).unwrap();
    assert_eq!(wire, json!({ "hostSessionId": 4, "text": "look" }));

    let marked = EnqueueMessageRequest {
        once: Some(Bytes(vec![3; ENQUEUE_ONCE_LEN])),
        ..plain
    };
    let payload = to_payload(&marked).unwrap();
    assert_eq!(
        from_payload::<EnqueueMessageRequest>(&payload).unwrap(),
        marked
    );
}

#[test]
fn a_registration_travels_whole_and_prints_no_address() {
    let registration = PushRegistration {
        address: PushAddress {
            kind: "fcm".into(),
            value: "where-the-phone-is".into(),
        },
        key: Bytes(vec![9; 32]),
    };
    let payload = to_payload(&registration).unwrap();
    assert_eq!(
        from_payload::<PushRegistration>(&payload).unwrap(),
        registration
    );
    let printed = format!("{registration:?}");
    assert!(
        printed.contains("fcm") && !printed.contains("where"),
        "{printed}"
    );
}

#[test]
fn a_session_has_the_default_until_it_is_given_a_level() {
    use NotifyLevel::{Every, NeedsMe, Off};
    // One another session started is not told of when it finishes, unless
    // that was chosen for it.
    for (chosen, default, own, level, default_level) in [
        (None, Every, true, Every, Every),
        (None, Every, false, NeedsMe, NeedsMe),
        (None, Off, false, Off, Off),
        (Some(Every), Every, false, Every, NeedsMe),
        (Some(NeedsMe), Off, true, NeedsMe, Off),
    ] {
        assert_eq!(
            SessionNotifyLevel::of(chosen, default, own),
            SessionNotifyLevel {
                level,
                is_default: chosen.is_none(),
                default_level,
            }
        );
    }
    let level = SessionNotifyLevel::of(None, Every, false);
    let wire: Value = from_payload(&to_payload(&level).unwrap()).unwrap();
    assert_eq!(
        wire,
        json!({ "level": "needsMe", "isDefault": true, "defaultLevel": "needsMe" })
    );
    let follow = SetNotifyRequest {
        session: 4,
        level: None,
    };
    let wire: Value = from_payload(&to_payload(&follow).unwrap()).unwrap();
    assert_eq!(wire, json!({ "session": 4, "level": null }));
}
