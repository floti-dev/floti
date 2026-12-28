//! What a phone is told less of than a computer is. Its connection may be slow,
//! and a chat, or the command lines of the sessions, is most of what comes by
//! it.
//!
//! - A conversation starts, and starts over, with its last
//!   [`PHONE_CONVERSATION_BLOCKS`]; `conversation:before` has the rest.
//! - A session's record has no `argv`, which a phone shows nowhere.

use floti_protocol::channel::{EventChannel, RequestChannel, Routed, from_payload, to_payload};
use floti_protocol::channels::plugins::PluginsSession;
use floti_protocol::channels::sessions::{
    ConversationEvent, ConversationSnapshot, HistoryResume, PHONE_CONVERSATION_BLOCKS,
    ProfileLaunch, SessionConversation, SessionCrashed, SessionExit, SessionLaunch, SessionList,
    SessionNotify, SessionOpenBackground, SessionRename, SessionRestore, SessionSetNotify,
    SessionStart,
};
use floti_protocol::{Message, Payload};

use crate::conversation;

/// The channels that tell of sessions by their records.
const WITH_RECORDS: [&str; 13] = [
    HistoryResume::NAME,
    PluginsSession::NAME,
    ProfileLaunch::NAME,
    SessionCrashed::NAME,
    SessionExit::NAME,
    SessionLaunch::NAME,
    SessionList::NAME,
    SessionNotify::NAME,
    SessionOpenBackground::NAME,
    SessionRename::NAME,
    SessionRestore::NAME,
    SessionSetNotify::NAME,
    SessionStart::NAME,
];

/// The answer to a request on `channel`, as a phone is given it.
pub(super) fn answer(channel: &str, answer: Routed) -> Routed {
    if !WITH_RECORDS.contains(&channel) {
        return answer;
    }
    let told = |mut answer: Message| {
        if let Message::Response(response) = &mut answer {
            empty_argv(&mut response.payload);
        }
        answer
    };
    match answer {
        Routed::Now(answer) => Routed::Now(told(answer)),
        Routed::Later(answer) => Routed::Later(Box::pin(async move { told(answer.await) })),
    }
}

/// What a phone's subscription to `channel` starts with, where that is `state`.
pub(super) fn state(channel: &str, state: Payload) -> Payload {
    if channel != SessionConversation::NAME {
        return state;
    }
    from_payload::<ConversationSnapshot>(&state)
        .ok()
        .and_then(|snapshot| to_payload(&short(snapshot)).ok())
        .unwrap_or(state)
}

/// An event on `channel`, as a phone is told it.
pub(super) fn event(channel: &str, payload: &Payload) -> Payload {
    if channel == SessionConversation::NAME && starts_over(payload) {
        let event = from_payload::<ConversationEvent>(payload).map(|event| match event {
            ConversationEvent::Reset { snapshot } => ConversationEvent::Reset {
                snapshot: short(snapshot),
            },
            other => other,
        });
        if let Some(told) = event.ok().and_then(|event| to_payload(&event).ok()) {
            return told;
        }
    }
    let mut payload = payload.clone();
    if WITH_RECORDS.contains(&channel) {
        empty_argv(&mut payload);
    }
    payload
}

fn short(snapshot: ConversationSnapshot) -> ConversationSnapshot {
    conversation::last_of(snapshot, PHONE_CONVERSATION_BLOCKS)
}

/// Whether a conversation's event is a reset, without reading the blocks of one
/// that is not.
fn starts_over(event: &Payload) -> bool {
    event.as_map().is_some_and(|fields| {
        fields.iter().any(|(name, value)| {
            name.as_text() == Some("event") && value.as_text() == Some("reset")
        })
    })
}

/// Empties the `argv` of every record in `payload`.
fn empty_argv(payload: &mut Payload) {
    match payload {
        Payload::Array(items) => items.iter_mut().for_each(empty_argv),
        Payload::Map(fields) => {
            for (name, value) in fields {
                if name.as_text() == Some("argv") {
                    *value = Payload::Array(Vec::new());
                } else {
                    empty_argv(value);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests;
