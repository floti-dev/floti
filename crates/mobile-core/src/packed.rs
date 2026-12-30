//! A payload as it crosses between the app and this crate: JSON, with its
//! byte strings beside it. JSON has no bytes, and written as an array of
//! numbers a file would cost the app many times its size.
//!
//! Each byte string is named by where it stands in the JSON, which holds
//! `null` there. So nothing in a payload can be taken for one, whoever wrote
//! it.

use std::fmt;

use floti_protocol::Payload;
use floti_protocol::channel::to_payload;

/// A payload the app sends or is given. It may hold what the user said or
/// wrote, so its `Debug` tells only how much there is.
#[derive(Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct Packed {
    pub json: String,
    /// Its byte strings. Most payloads have none.
    pub bytes: Vec<BytesAt>,
}

/// One byte string of a payload, whose `Debug` does not show it.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct BytesAt {
    /// The way to it from the top: an object's key or an array's index at
    /// each step.
    pub path: Vec<String>,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for Packed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { json, bytes } = self;
        write!(f, "Packed({} of JSON, {bytes:?})", json.len())
    }
}

impl fmt::Debug for BytesAt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BytesAt({})", self.bytes.len())
    }
}

impl Packed {
    /// Packs `payload`, or says why it has no JSON form.
    pub(crate) fn of(mut payload: Payload) -> Result<Self, String> {
        let mut bytes = Vec::new();
        take_bytes(&mut payload, &mut Vec::new(), &mut bytes);
        let json = serde_json::to_string(&payload).map_err(|error| error.to_string())?;
        Ok(Self { json, bytes })
    }

    /// The payload, or why it is none.
    pub(crate) fn into_payload(self) -> Result<Payload, String> {
        let mut payload = from_json(&self.json)?;
        for BytesAt { path, bytes } in self.bytes {
            match at(&mut payload, &path) {
                Some(place @ Payload::Null) => *place = Payload::Bytes(bytes),
                _ => return Err(format!("the payload has no place for bytes at {path:?}")),
            }
        }
        Ok(payload)
    }
}

/// The payload `json` writes, or why it is none.
pub(crate) fn from_json(json: &str) -> Result<Payload, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
    to_payload(&value).map_err(|error| error.to_string())
}

/// Moves every byte string in `payload`, which is at `path`, to `taken`.
fn take_bytes(payload: &mut Payload, path: &mut Vec<String>, taken: &mut Vec<BytesAt>) {
    match payload {
        Payload::Bytes(bytes) => {
            taken.push(BytesAt {
                path: path.clone(),
                bytes: std::mem::take(bytes),
            });
            *payload = Payload::Null;
        }
        Payload::Array(items) => {
            for (index, item) in items.iter_mut().enumerate() {
                path.push(index.to_string());
                take_bytes(item, path, taken);
                path.pop();
            }
        }
        Payload::Map(entries) => {
            for (key, value) in entries {
                let Payload::Text(key) = key else { continue };
                path.push(key.clone());
                take_bytes(value, path, taken);
                path.pop();
            }
        }
        _ => {}
    }
}

/// What `payload` holds at `path`.
fn at<'a>(payload: &'a mut Payload, path: &[String]) -> Option<&'a mut Payload> {
    path.iter().try_fold(payload, |within, step| match within {
        Payload::Array(items) => items.get_mut(step.parse::<usize>().ok()?),
        Payload::Map(entries) => entries
            .iter_mut()
            .find(|(key, _)| key.as_text() == Some(step.as_str()))
            .map(|(_, value)| value),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Payload {
        Payload::from(text)
    }

    fn bytes_at(path: &[&str], bytes: &[u8]) -> BytesAt {
        BytesAt {
            path: path.iter().map(|&step| step.to_owned()).collect(),
            bytes: bytes.to_vec(),
        }
    }

    #[test]
    fn a_payloads_bytes_go_beside_its_json_and_back_to_their_places() {
        let payload = Payload::Map(vec![
            (text("status"), Payload::from(200)),
            (
                text("args"),
                Payload::Array(vec![
                    Payload::Null,
                    Payload::Map(vec![(text("a/b"), Payload::Bytes(vec![0, 159, 255]))]),
                    Payload::Bytes(Vec::new()),
                ]),
            ),
        ]);
        let packed = Packed::of(payload.clone()).unwrap();
        assert_eq!(
            packed,
            Packed {
                json: r#"{"status":200,"args":[null,{"a/b":null},null]}"#.to_owned(),
                bytes: vec![
                    bytes_at(&["args", "1", "a/b"], &[0, 159, 255]),
                    bytes_at(&["args", "2"], &[]),
                ],
            }
        );
        assert_eq!(packed.into_payload(), Ok(payload));
    }

    #[test]
    fn what_a_payload_holds_is_not_in_its_debug() {
        let packed = Packed {
            json: r#"{"text":"load them"}"#.to_owned(),
            bytes: vec![bytes_at(&["my sound"], &[211, 212])],
        };
        assert_eq!(format!("{packed:?}"), "Packed(20 of JSON, [BytesAt(2)])");
    }

    #[test]
    fn a_payload_that_is_bytes_alone_is_packed_too() {
        let packed = Packed::of(Payload::Bytes(vec![7])).unwrap();
        assert_eq!(packed.json, "null");
        assert_eq!(packed.into_payload(), Ok(Payload::Bytes(vec![7])));
    }

    #[test]
    fn bytes_with_no_place_or_one_that_is_taken_are_refused() {
        for path in [
            &["none"][..],
            &["list", "1"],
            &["list", "x"],
            &["name"],
            &["name", "0"],
        ] {
            let packed = Packed {
                json: r#"{"name":"it","list":[null]}"#.to_owned(),
                bytes: vec![bytes_at(path, &[1])],
            };
            assert!(packed.into_payload().is_err(), "{path:?}");
        }
    }
}
