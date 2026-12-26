//! A client on 4.22 and a host on 4.23 talk as before: protocol 4.23 adds
//! following a terminal, which a client asks for as it opens the stream, and
//! the list, watching and sizes of plain terminals, and changes nothing else.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::sessions::{
    PlainTerminal, PtermStreamOpen, SessionStreamOpen, TerminalFollow, TerminalOpener,
};
use floti_protocol::message::{
    TerminalFill, TerminalFillKind, TerminalHistory, TerminalPosition, TerminalState,
};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{
    Bytes, FrameDecoder, Message, PROTOCOL_VERSION, ProtocolVersion, encode_frame,
};
use serde_json::{Value, json};

const V4_22: ProtocolVersion = ProtocolVersion::new(4, 22);
const V4_23: ProtocolVersion = ProtocolVersion::new(4, 23);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_23_adds_following_a_terminal_and_the_plain_terminals_list_and_sizes() {
    assert!(PROTOCOL_VERSION >= V4_23);
    assert_eq!(negotiate(V4_23, V4_22), Ok(V4_22));
    let differences = differences(&record_text(V4_22), &record_text(V4_23)).unwrap();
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
        ["pterm:giveSize", "pterm:list", "pterm:takeSize"]
    );
    assert_eq!(
        named(Part::Type, Change::Added),
        [
            "PlainTerminal",
            "PtermGiveSizeRequest",
            "PtermTakeSizeRequest",
            "TerminalFill",
            "TerminalFillKind",
            "TerminalFollow",
            "TerminalHistory",
            "TerminalOpener",
            "TerminalPosition",
            "TerminalState",
        ]
    );
    assert_eq!(
        named(Part::Type, Change::Changed),
        ["Message", "PtermStreamOpen", "SessionStreamOpen"]
    );
    assert_eq!(differences.len(), 3 + 10 + 3);
}

#[test]
fn a_stream_opened_without_following_reads_as_it_did_and_one_that_follows_says_from_where() {
    let wire = |payload| from_payload::<Value>(&payload).unwrap();
    let before: PtermStreamOpen = from_payload(&to_payload(&json!({ "id": 3 })).unwrap()).unwrap();
    assert_eq!((before.watch, &before.follow), (false, &None));
    assert_eq!(wire(to_payload(&before).unwrap()), json!({ "id": 3 }));

    let open = SessionStreamOpen {
        id: 12,
        watch: false,
        follow: Some(TerminalFollow {
            from: Some(TerminalPosition {
                run: "a run".into(),
                offset: 9,
            }),
            screen_first: true,
        }),
    };
    assert_eq!(
        wire(to_payload(&open).unwrap()),
        json!({
            "id": 12,
            "follow": { "from": { "run": "a run", "offset": 9 }, "screenFirst": true },
        })
    );
    let plain = SessionStreamOpen {
        follow: Some(TerminalFollow::default()),
        ..open
    };
    assert_eq!(
        wire(to_payload(&plain).unwrap()),
        json!({ "id": 12, "follow": {} })
    );
}

#[test]
fn what_a_follower_is_told_has_the_shape_clients_build_against() {
    let state = TerminalState {
        stream: 4,
        position: TerminalPosition {
            run: "a run".into(),
            offset: 70_000,
        },
        cols: 120,
        rows: 40,
        answers: true,
        fill: Some(TerminalFill {
            kind: TerminalFillKind::Missed,
            bytes: 12,
        }),
    };
    assert_eq!(
        serde_json::to_value(Message::TerminalState(state.clone())).unwrap(),
        json!({
            "type": "terminalState",
            "stream": 4,
            "position": { "run": "a run", "offset": 70_000 },
            "cols": 120,
            "rows": 40,
            "answers": true,
            "fill": { "kind": "missed", "bytes": 12 },
        })
    );
    let resized = TerminalState {
        fill: None,
        ..state.clone()
    };
    assert!(
        serde_json::to_value(&resized)
            .unwrap()
            .get("fill")
            .is_none()
    );
    let history = TerminalHistory {
        stream: 4,
        data: Bytes(vec![0x1b, 0xff]),
        last: true,
    };
    let mut decoder = FrameDecoder::new();
    for message in [
        Message::TerminalState(state),
        Message::TerminalState(resized),
        Message::TerminalHistory(history),
    ] {
        decoder.push(&encode_frame(&message).unwrap());
        assert_eq!(decoder.next_message().unwrap(), Some(message));
    }
}

#[test]
fn a_plain_terminal_in_the_list_has_the_shape_clients_build_against() {
    let terminal = PlainTerminal {
        id: 3,
        folder: "a project".into(),
        shell: "a shell".into(),
        title: Some("building".into()),
        running: Some(vec!["node.exe".into()]),
        started_at_ms: Some(1_700_000_000_000),
        opened_by: Some(TerminalOpener {
            fingerprint: "SHA256:a phone".into(),
            name: "Pixel".into(),
            phone: true,
        }),
        report: None,
    };
    assert_eq!(
        serde_json::to_value(&terminal).unwrap(),
        json!({
            "id": 3,
            "folder": "a project",
            "shell": "a shell",
            "title": "building",
            "running": ["node.exe"],
            "startedAtMs": 1_700_000_000_000_u64,
            "openedBy": { "fingerprint": "SHA256:a phone", "name": "Pixel", "phone": true },
        })
    );
    // At its prompt and not looked at are told apart.
    for running in [None, Some(Vec::new())] {
        let terminal = PlainTerminal {
            running,
            ..terminal.clone()
        };
        let read: PlainTerminal = from_payload(&to_payload(&terminal).unwrap()).unwrap();
        assert_eq!(read, terminal);
    }
}
