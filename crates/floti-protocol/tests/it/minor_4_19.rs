//! A client on 4.18 and a host on 4.19 talk as before: protocol 4.19 adds
//! which plugin pages are for a phone, a hash and a list of a plugin's page
//! files, and pictures in a conversation and on a client's message, and
//! changes nothing else.

use floti_protocol::Bytes;
use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::plugins::{PluginPanelInfo, PluginTabInfo};
use floti_protocol::channels::sessions::{
    BlockBody, BlockPicture, ClientMessage, ClientMessageState, ConversationBlock,
    ConversationPictureRequest, EnqueueMessageRequest, PICTURE_PIECE_LEN, PicturePiece,
    ReceivedPicture, SessionPictureRequest,
};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{MAX_FRAME_LEN, PROTOCOL_VERSION, ProtocolVersion};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const V4_18: ProtocolVersion = ProtocolVersion::new(4, 18);
const V4_19: ProtocolVersion = ProtocolVersion::new(4, 19);

/// A block as 4.18 declared it.
#[derive(Debug, PartialEq, Deserialize)]
struct BlockV418 {
    id: String,
    at: u64,
    #[serde(flatten)]
    body: BlockBody,
}

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

/// `value` as it is sent, which reads back as itself.
fn sent<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T) -> Value {
    let payload = to_payload(value).unwrap();
    assert_eq!(&from_payload::<T>(&payload).unwrap(), value);
    from_payload(&payload).unwrap()
}

fn block(pictures: Vec<BlockPicture>) -> ConversationBlock {
    ConversationBlock {
        id: "u:1".into(),
        at: 7,
        body: BlockBody::User {
            text: "look".into(),
        },
        pictures,
    }
}

#[test]
fn protocol_4_19_adds_plugin_page_files_and_pictures_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_19);
    let differences = differences(&record_text(V4_18), &record_text(V4_19)).unwrap();
    // The ones that gained an optional field.
    let mut changed: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.change != Change::Added)
        .map(|difference| difference.name.as_str())
        .collect();
    changed.sort_unstable();
    assert_eq!(
        changed,
        [
            "ClientMessage",
            "ConversationBlock",
            "EnqueueMessageRequest",
            "PluginInfo",
            "PluginPanelInfo",
            "PluginTabInfo",
        ]
    );
    let mut channels: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.part == Part::Channel)
        .map(|difference| difference.name.as_str())
        .collect();
    channels.sort_unstable();
    assert_eq!(
        channels,
        ["conversation:picture", "plugins:files", "session:picture"]
    );
}

#[test]
fn a_4_18_client_is_welcomed_and_reads_a_block_with_a_picture() {
    assert_eq!(negotiate(V4_19, V4_18), Ok(V4_18));
    let block = block(vec![
        BlockPicture {
            media_type: "image/png".into(),
            bytes: Some(2048),
            width: Some(64),
            height: Some(32),
        },
        BlockPicture {
            media_type: "image/jpeg".into(),
            bytes: None,
            width: None,
            height: None,
        },
    ]);
    assert_eq!(
        sent(&block)["pictures"],
        json!([
            { "type": "image/png", "bytes": 2048, "width": 64, "height": 32 },
            { "type": "image/jpeg" },
        ])
    );
    let read: BlockV418 = from_payload(&to_payload(&block).unwrap()).unwrap();
    assert_eq!(
        read,
        BlockV418 {
            id: "u:1".into(),
            at: 7,
            body: block.body,
        }
    );
}

#[test]
fn without_a_picture_or_the_phone_mark_what_is_sent_is_what_4_18_sent() {
    assert_eq!(
        sent(&block(Vec::new())),
        json!({ "id": "u:1", "at": 7, "kind": "user", "text": "look" })
    );
    // The request a 4.18 client sends, too.
    assert_eq!(
        sent(&EnqueueMessageRequest {
            host_session_id: 4,
            text: "look".into(),
            pictures: Vec::new(),
            once: None,
        }),
        json!({ "hostSessionId": 4, "text": "look" })
    );
    assert_eq!(
        sent(&ClientMessage {
            id: 1,
            text: "look".into(),
            at: 7,
            state: ClientMessageState::Sent,
            waits_for: None,
            pictures: Vec::new(),
            unsure: false,
            can_send_now: false,
        }),
        json!({ "id": 1, "text": "look", "at": 7, "state": "sent", "waitsFor": null })
    );
    assert_eq!(
        sent(&PluginPanelInfo {
            title: "Runs".into(),
            url: "floti-plugin://x/a.html".into(),
            actions: Vec::new(),
            mobile: false,
        }),
        json!({ "title": "Runs", "url": "floti-plugin://x/a.html", "actions": [] })
    );
    let tab = |mobile| PluginTabInfo {
        title: "Run".into(),
        url: "floti-plugin://x/b.html".into(),
        mobile,
    };
    assert_eq!(
        sent(&tab(false)),
        json!({ "title": "Run", "url": "floti-plugin://x/b.html" })
    );
    assert_eq!(sent(&tab(true))["mobile"], json!(true));
}

#[test]
fn a_picture_travels_both_ways_in_pieces_that_fit_a_frame() {
    sent(&ConversationPictureRequest {
        host_session_id: 4,
        block_id: "u:1".into(),
        index: 1,
        offset: PICTURE_PIECE_LEN,
    });
    let body = Bytes(vec![0x89, b'P', b'N', b'G', 0, 0xFF]);
    for payload in [
        to_payload(&PicturePiece {
            media_type: "image/png".into(),
            total_bytes: 6,
            body: body.clone(),
        }),
        to_payload(&SessionPictureRequest {
            host_session_id: 4,
            upload_id: "one".into(),
            offset: 0,
            total_bytes: 6,
            body: body.clone(),
        }),
    ] {
        let payload = payload.unwrap();
        let sent = payload
            .as_map()
            .unwrap()
            .iter()
            .find(|(key, _)| key.as_text() == Some("body"))
            .map(|(_, value)| value.as_bytes().cloned());
        assert_eq!(sent, Some(Some(body.0.clone())), "a CBOR byte string");
    }
    assert_eq!(
        sent(&ReceivedPicture { received_bytes: 6 }),
        json!({ "receivedBytes": 6 })
    );
    assert!(PICTURE_PIECE_LEN * 2 < u64::from(MAX_FRAME_LEN));
}
