//! The phones added by a code: `phones:code`, `phones:codeEnd`,
//! `phones:state` and `phones:remove`.
//!
//! The host shows a code ([`crate::phone_code`]) and a phone that comes with
//! it, by the host's own door ([`HostWire`](super::route::HostWire)), is put on
//! the host's list and let in. From then on its device key lets it in there,
//! until it is removed. The list is about that door alone: whoever comes over
//! the user's own login is not on it and needs no place on it.
//!
//! A code works once, for [`CODE_MINUTES`], and only while the connection that
//! asked for it is open.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::channel::Catalogue;

/// How long a code works.
pub const CODE_MINUTES: u64 = 10;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .request::<PhonesCode>()
        .request::<PhonesCodeEnd>()
        .event::<PhonesChanged>()
        .request::<PhonesRemove>();
}

request_channel! {
    /// Makes a code that adds one phone, in place of any this connection
    /// asked for before, and turns the `reachAnywhere` setting on when it is
    /// off. Refused with a sentence when the host cannot be reached from
    /// anywhere.
    PhonesCode = "phones:code", () => ShownCode
}

request_channel! {
    /// Ends the code this connection asked for, if it has one.
    PhonesCodeEnd = "phones:codeEnd", () => ()
}

event_channel! {
    /// Every phone added by a code, the whole list on every change, in the
    /// order they were added. A new phone is on it once it has said its name.
    /// One that comes with a code while it is on the list is added again:
    /// its `addedAt` changes.
    PhonesChanged = "phones:state", state Vec<AddedPhone>
}

request_channel! {
    /// Takes a phone off the list, ends its connections by the host's door at
    /// once and tells it of no session any more. It needs a new code to come
    /// back. Refused, changing nothing, when no phone on the list has this id.
    PhonesRemove = "phones:remove", RemovePhone => ()
}

/// A code as the host shows it. Never logged: its `Debug` says only when it
/// ends.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ShownCode {
    /// The code as text, for pasting.
    pub text: String,
    /// The same as a QR code: a row of modules each, from the top, `1` for a
    /// dark module and `0` for a light one. The light margin around it is not
    /// in them.
    pub rows: Vec<String>,
    /// When it stops working, by the host's clock, as RFC 3339 text.
    pub expires_at: String,
}

impl fmt::Debug for ShownCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ShownCode")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// A phone that was added by a code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddedPhone {
    /// Its device key's fingerprint, as `devices:attached` gives it.
    pub id: String,
    /// The name it gave when it last connected.
    pub name: String,
    /// When it was added, by the host's clock, as RFC 3339 text.
    pub added_at: String,
    /// When it was last connected by the host's door, in the same form.
    pub last_seen_at: String,
    /// Whether it is connected by that door now.
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemovePhone {
    /// The phone's id, as `phones:state` gives it.
    pub id: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shown_code_prints_neither_its_text_nor_its_picture() {
        let shown = ShownCode {
            text: "floti:1:abcdef".into(),
            rows: vec!["1011".into()],
            expires_at: "2027-01-01T00:00:00Z".into(),
        };
        let printed = format!("{shown:?}");
        assert!(printed.contains("2027"), "{printed}");
        assert!(
            !printed.contains("abcdef") && !printed.contains("1011"),
            "{printed}"
        );
    }
}
