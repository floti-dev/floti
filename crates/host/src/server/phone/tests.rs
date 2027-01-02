//! What a phone is told less of.

use std::collections::HashSet;

use floti_protocol::PROTOCOL_VERSION;
use floti_protocol::channels::sessions::{
    BlockBody, ConversationBlock, ConversationState, EditChange,
};
use floti_protocol::message::Response;
use floti_protocol::record::record;
use serde_json::{Value, json};

use super::*;
use crate::agent::edits;
use crate::agent::live::{tool_call, tool_result, with_edits};
use crate::server::CATALOGUE;

fn said(id: usize) -> ConversationBlock {
    ConversationBlock {
        id: id.to_string(),
        at: 0,
        body: BlockBody::Assistant {
            text: "done".into(),
        },
        pictures: Vec::new(),
    }
}

fn snapshot(blocks: Vec<ConversationBlock>) -> ConversationSnapshot {
    ConversationSnapshot {
        state: ConversationState::Ready,
        conversation_id: Some("c".into()),
        blocks,
        has_earlier: false,
        before: None,
        using: None,
        took_ms: Some(12),
    }
}

#[test]
fn a_conversation_starts_and_starts_over_with_its_last_blocks_and_counts_the_rest() {
    let edited = with_edits(
        tool_result(tool_call("0".into(), 0, "Edit", ""), false, ""),
        vec![edits::of_content("a.rs", EditChange::Changed, "one\n")],
    );
    let whole = snapshot([edited].into_iter().chain((1..=40).map(said)).collect());
    let channel = SessionConversation::NAME;

    let told: ConversationSnapshot =
        from_payload(&state(channel, to_payload(&whole).unwrap())).unwrap();
    let ids: Vec<&str> = told.blocks.iter().map(|block| block.id.as_str()).collect();
    assert_eq!(ids.len(), PHONE_CONVERSATION_BLOCKS);
    assert_eq!((ids[0], ids[29]), ("11", "40"));
    assert!(told.has_earlier);
    assert_eq!(told.took_ms, Some(12));
    let before = told.before.clone().expect("what was before is counted");
    assert_eq!(before.edits.len(), 1);
    assert_eq!(before.edits[0].path, "a.rs");

    let reset = ConversationEvent::Reset { snapshot: whole };
    let reset = event(channel, &to_payload(&reset).unwrap());
    assert_eq!(
        from_payload::<ConversationEvent>(&reset).unwrap(),
        ConversationEvent::Reset { snapshot: told }
    );
}

#[test]
fn a_short_conversation_and_what_comes_after_are_told_as_they_are() {
    let short = to_payload(&snapshot((0..30).map(said).collect())).unwrap();
    assert_eq!(state(SessionConversation::NAME, short.clone()), short);
    let more = to_payload(&ConversationEvent::Append {
        blocks: (0..40).map(said).collect(),
        using: None,
    })
    .unwrap();
    assert_eq!(event(SessionConversation::NAME, &more), more);
}

#[test]
fn a_record_has_no_argv_wherever_it_is_and_other_answers_keep_theirs() {
    let payload = to_payload(&json!({ "session": { "id": 1, "argv": ["--model", "x"] } })).unwrap();
    let response = |channel: &str| {
        let answer = Message::Response(Response {
            id: 1,
            payload: payload.clone(),
        });
        match super::answer(channel, Routed::Now(answer)) {
            Routed::Now(Message::Response(response)) => response.payload,
            _ => panic!("it was answered at once"),
        }
    };
    let without = to_payload(&json!({ "session": { "id": 1, "argv": [] } })).unwrap();
    assert_eq!(response(SessionLaunch::NAME), without);
    assert_eq!(event(SessionExit::NAME, &payload), without);
    assert_eq!(response("plugins:call"), payload);
}

/// The types `schema` names.
fn named(schema: &Value, found: &mut Vec<String>) {
    match schema {
        Value::Object(fields) => {
            for (name, value) in fields {
                match value.as_str().filter(|_| name == "$ref") {
                    Some(to) => found.extend(to.rsplit('/').next().map(str::to_owned)),
                    None => named(value, found),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| named(item, found)),
        _ => {}
    }
}

#[test]
fn every_channel_that_tells_of_a_session_by_its_record_is_known() {
    let protocol: Value = serde_json::from_str(&record(PROTOCOL_VERSION, &CATALOGUE)).unwrap();
    let holds = |part: &Value| {
        let (mut to_see, mut seen) = (Vec::new(), HashSet::new());
        named(part, &mut to_see);
        while let Some(name) = to_see.pop() {
            if seen.insert(name.clone()) {
                named(&protocol["types"][&name], &mut to_see);
            }
        }
        seen.contains("SessionRecord")
    };
    let mut channels: Vec<&str> = protocol["channels"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, channel)| {
            ["response", "event", "snapshot"]
                .iter()
                .any(|part| holds(&channel[part]))
        })
        .map(|(name, _)| name.as_str())
        .collect();
    channels.sort_unstable();
    let mut known = WITH_RECORDS;
    known.sort_unstable();
    assert_eq!(channels, known);
}
