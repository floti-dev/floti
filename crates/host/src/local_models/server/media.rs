//! Pictures and sound in a request. llama.cpp fetches one given as an address,
//! from anywhere, so only one that is there whole is passed on.

use serde::Deserialize;
use serde_json::Value;

const ADDRESS: &str =
    "A picture or sound has to be in the request itself: Floti opens no address for one.";

/// The parts of a request that have content in them, for either dialect.
#[derive(Deserialize)]
struct Content {
    #[serde(default)]
    messages: Value,
    #[serde(default)]
    input: Value,
}

/// The fields of a part that are a picture, sound, a film or a file, in
/// themselves or in what they hold.
const MEDIA: [&str; 13] = [
    "audio",
    "audio_url",
    "file",
    "file_data",
    "file_url",
    "image",
    "image_url",
    "input_audio",
    "input_file",
    "input_image",
    "input_video",
    "video",
    "video_url",
];

/// What of such a field says something about it.
const ABOUT: [&str; 6] = ["detail", "file_id", "filename", "format", "name", "type"];

/// Why `body` is not passed on, a sentence, where a picture or sound of it is
/// an address, or nobody can say.
pub fn problem(body: &[u8]) -> Option<&'static str> {
    let Ok(content) = serde_json::from_slice::<Content>(body) else {
        return Some("The request can't be read.");
    };
    let items = [&content.messages, &content.input];
    let mut items = items.into_iter().filter_map(Value::as_array).flatten();
    let has_address = items.any(|item| {
        let within = ["content", "output"].into_iter();
        is_address_in(item) || within.filter_map(|key| item.get(key)).any(part_has_address)
    });
    has_address.then_some(ADDRESS)
}

/// Whether a part of `content` is an address, or one within it.
fn part_has_address(content: &Value) -> bool {
    match content {
        Value::Array(parts) => parts.iter().any(part_has_address),
        Value::Object(part) => {
            is_address_in(content) || part.get("content").is_some_and(part_has_address)
        }
        _ => false,
    }
}

fn is_address_in(part: &Value) -> bool {
    let fields = part.as_object().into_iter().flatten();
    let mut media = fields.filter(|(key, _)| MEDIA.contains(&key.as_str()));
    media.any(|(_, value)| !is_data(value))
}

fn is_data(value: &Value) -> bool {
    match value {
        Value::String(text) => {
            let is_base64 = |byte: u8| {
                byte.is_ascii_alphanumeric()
                    || b"+/=-_".contains(&byte)
                    || byte.is_ascii_whitespace()
            };
            // llama.cpp takes all that begins with `http` for an address.
            text.starts_with("data:") || (!text.starts_with("http") && text.bytes().all(is_base64))
        }
        Value::Object(fields) => {
            let mut said = fields
                .iter()
                .filter(|(key, _)| !ABOUT.contains(&key.as_str()));
            said.all(|(_, value)| is_data(value))
        }
        Value::Array(all) => all.iter().all(is_data),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn is_refused(request: &Value) -> bool {
        problem(request.to_string().as_bytes()).is_some()
    }

    #[test]
    fn an_address_for_a_picture_or_sound_is_refused_wherever_it_is() {
        for address in [
            "https://example.com/a.png",
            "HTTP://example.com/a.png",
            "http-is-how-it-begins",
            "file:///etc/passwd",
            "file://a.png",
            "//example.com/a.png?x",
        ] {
            let part = json!({ "type": "image_url", "image_url": { "url": address } });
            let sound = json!({ "type": "input_audio", "input_audio": { "data": address } });
            let film = json!({ "type": "input_video", "input_video": { "url": address } });
            for part in [&part, &sound, &film] {
                let chat = json!({ "messages": [{ "role": "user", "content": [part] }] });
                assert!(is_refused(&chat), "{chat}");
            }
            let image = json!({ "type": "input_image", "image_url": address });
            for item in [
                json!({ "role": "user", "content": [image] }),
                json!({ "type": "function_call_output", "output": [image] }),
                json!({ "type": "input_file", "file_url": address }),
            ] {
                assert!(is_refused(&json!({ "input": [item] })), "{item}");
            }
        }
    }

    #[test]
    fn data_and_what_is_only_said_of_a_picture_is_taken() {
        let picture = "data:image/png;base64,iVBORw0KGgo=";
        let taken = json!({
            "messages": [
                { "role": "system", "content": "See https://example.com/a.png" },
                { "role": "user", "content": [
                    { "type": "text", "text": "file:///a.png" },
                    { "type": "image_url", "image_url": { "url": picture, "detail": "a: b" } },
                    { "type": "input_audio", "input_audio": { "data": "UklGRg==", "format": "wav" } },
                ] },
                { "role": "assistant", "tool_calls": [{ "function": {
                    "name": "show", "arguments": "{\"image_url\":\"https://example.com\"}",
                } }] },
            ],
            "tools": [{ "function": { "parameters": { "properties": {
                "image_url": { "description": "An https:// address" },
            } } } }],
        });
        assert!(!is_refused(&taken));
        let taken = json!({ "input": [
            { "role": "user", "content": [{ "type": "input_image", "image_url": picture }] },
            { "type": "function_call_output", "output": "https://example.com" },
        ] });
        assert!(!is_refused(&taken));
        assert!(!is_refused(&json!({ "input": "https://example.com" })));
    }

    #[test]
    fn a_request_with_two_conversations_is_refused() {
        let two = br#"{"messages":[],"messages":[{"content":[{"image_url":"file://a"}]}]}"#;
        assert!(problem(two).is_some());
    }
}
