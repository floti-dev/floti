//! What Codex asks, as llama.cpp takes it, and the answer as Codex does.
//!
//! Codex gives a tool of an MCP server inside a `namespace`, which llama.cpp
//! passes over: each becomes a function of its own, `<server>__<tool>`, in the
//! tools and in the calls already made, and a call of it is named back in the
//! answer. What llama.cpp has no word for is left out: the tools a provider
//! runs itself, and of a conversation that was on an account the reasoning
//! only that account can read and Codex's own notes. Everything else goes on
//! as it came.
//!
//! No tool, call or text is logged.

use std::collections::{BTreeMap, HashSet};

use bytes::Bytes;
use serde_json::{Map, Value, json};

use super::events::data;
use super::route::{AnswerTranslator, Translator};

/// Stands where a tool answered with a picture, which a result cannot hold.
const PICTURE: &str = "[picture]";

pub struct Codex;

impl Translator for Codex {
    fn request(&self, body: &[u8]) -> Result<(Bytes, Box<dyn AnswerTranslator>), String> {
        let unread = || "Floti could not read this request.".to_owned();
        let mut body: Map<String, Value> = serde_json::from_slice(body).map_err(|_| unread())?;
        let mut names = Names::default();
        if let Some(Value::Array(tools)) = body.get_mut("tools") {
            *tools = names.flatten(std::mem::take(tools));
        }
        if let Some(Value::Array(input)) = body.get_mut("input") {
            *input = conversation(std::mem::take(input), &names);
        }
        let body = serde_json::to_vec(&body).map_err(|_| unread())?;
        Ok((body.into(), Box::new(names)))
    }
}

/// The tools of namespaces, by the name the model is given for each.
#[derive(Default)]
struct Names(BTreeMap<String, Tool>);

#[derive(PartialEq, Eq)]
struct Tool {
    namespace: String,
    name: String,
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

/// The name for `name` of `namespace`, which may end in the mark itself.
fn joined(namespace: &str, name: &str) -> String {
    format!("{}__{name}", namespace.trim_end_matches('_'))
}

impl Names {
    /// The functions among `tools`, those of a namespace beside the others.
    fn flatten(&mut self, tools: Vec<Value>) -> Vec<Value> {
        let is = |tool: &Value, kind: &str| text(tool, "type") == Some(kind);
        let mut taken: HashSet<String> = tools
            .iter()
            .filter(|tool| is(tool, "function"))
            .filter_map(|tool| text(tool, "name").map(str::to_owned))
            .collect();
        let mut functions = Vec::new();
        for mut tool in tools {
            if is(&tool, "function") {
                functions.push(tool);
                continue;
            }
            if !is(&tool, "namespace") {
                continue;
            }
            let Some(namespace) = text(&tool, "name").map(str::to_owned) else {
                continue;
            };
            let Some(Value::Array(inner)) = tool.get_mut("tools").map(Value::take) else {
                continue;
            };
            for mut function in inner {
                let Some(name) = text(&function, "name").map(str::to_owned) else {
                    continue;
                };
                if !is(&function, "function") {
                    continue;
                }
                let first = joined(&namespace, &name);
                let mut given = first.clone();
                let mut n = 2;
                while !taken.insert(given.clone()) {
                    given = format!("{first}_{n}");
                    n += 1;
                }
                function["name"] = given.clone().into();
                functions.push(function);
                let namespace = namespace.clone();
                self.0.insert(given, Tool { namespace, name });
            }
        }
        functions
    }

    /// What the model is given for `name` of `namespace`, one it was given
    /// before but is not now too.
    fn given(&self, namespace: &str, name: &str) -> String {
        self.0
            .iter()
            .find(|(_, tool)| tool.namespace == namespace && tool.name == name)
            .map_or_else(|| joined(namespace, name), |(given, _)| given.clone())
    }

    /// Names the call `item` back, and says whether it did.
    fn restore(&self, item: &mut Value) -> bool {
        if text(item, "type") != Some("function_call") {
            return false;
        }
        let Some(tool) = text(item, "name").and_then(|name| self.0.get(name)) else {
            return false;
        };
        item["name"] = tool.name.clone().into();
        item["namespace"] = tool.namespace.clone().into();
        true
    }

    /// Names every call in `said` back, an answer or an event of one.
    fn restore_all(&self, said: &mut Value) -> bool {
        let mut restored = said.get_mut("item").is_some_and(|item| self.restore(item));
        for at in ["/output", "/response/output"] {
            let items = said.pointer_mut(at).and_then(Value::as_array_mut);
            for item in items.into_iter().flatten() {
                restored |= self.restore(item);
            }
        }
        restored
    }
}

/// The items of `input` llama.cpp takes, as it takes them. What a call came to
/// goes only with its call.
fn conversation(input: Vec<Value>, names: &Names) -> Vec<Value> {
    let mut called: HashSet<String> = HashSet::new();
    let mut items = Vec::with_capacity(input.len());
    for mut item in input {
        let call = text(&item, "call_id").unwrap_or_default().to_owned();
        // A message may leave out what it is.
        let kind = text(&item, "type").unwrap_or("message").to_owned();
        match kind.as_str() {
            "message" => {
                if let Some(Value::Array(parts)) = item.get_mut("content") {
                    let known = ["input_text", "output_text", "input_image", "refusal"];
                    parts.retain(|part| {
                        text(part, "type").is_some_and(|kind| known.contains(&kind))
                    });
                    if parts.is_empty() {
                        continue;
                    }
                }
                items.push(item);
            }
            "function_call" => {
                let Some(fields) = item.as_object_mut() else {
                    continue;
                };
                let namespace = fields.remove("namespace");
                if let (Some(namespace), Some(name)) = (
                    namespace.as_ref().and_then(Value::as_str),
                    fields.get("name").and_then(Value::as_str),
                ) {
                    let given = names.given(namespace, name);
                    fields.insert("name".into(), given.into());
                }
                called.insert(call);
                items.push(item);
            }
            "custom_tool_call" => {
                let arguments = json!({ "input": item.get("input") }).to_string();
                items.push(json!({
                    "type": "function_call",
                    "call_id": call,
                    "name": item.get("name"),
                    "arguments": arguments,
                }));
                called.insert(call);
            }
            "function_call_output" | "custom_tool_call_output" if called.contains(&call) => {
                items.push(json!({
                    "type": "function_call_output",
                    "call_id": call,
                    "output": result_text(item.get("output")),
                }));
            }
            "reasoning" => {
                let said = item.get("content").and_then(Value::as_array);
                let is_said = said
                    .into_iter()
                    .flatten()
                    .any(|part| text(part, "text").is_some_and(|text| !text.trim().is_empty()));
                if let Some(fields) = item.as_object_mut().filter(|_| is_said) {
                    fields.remove("encrypted_content");
                    items.push(item);
                }
            }
            _ => {}
        }
    }
    items
}

/// What a call came to, as text.
fn result_text(output: Option<&Value>) -> String {
    match output {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => {
            let parts = parts.iter().filter_map(|part| match text(part, "type") {
                Some("input_image") => Some(PICTURE),
                _ => text(part, "text"),
            });
            parts.collect::<Vec<_>>().join("\n")
        }
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Whether `bytes` can hold a call, so that no other is read for one.
fn may_call(bytes: &[u8]) -> bool {
    let word = b"\"function_call\"";
    bytes.windows(word.len()).any(|at| at == word)
}

impl AnswerTranslator for Names {
    fn event(&mut self, event: Bytes) -> Bytes {
        if self.0.is_empty() || !may_call(&event) {
            return event;
        }
        let said = data(&event).and_then(|data| serde_json::from_slice::<Value>(data).ok());
        let Some(mut said) = said else {
            return event;
        };
        if !self.restore_all(&mut said) {
            return event;
        }
        let kind = text(&said, "type").unwrap_or("message");
        format!("event: {kind}\ndata: {said}\n\n").into()
    }

    fn whole(&mut self, body: Bytes) -> Bytes {
        let Ok(mut said) = serde_json::from_slice::<Value>(&body) else {
            return body;
        };
        if self.restore_all(&mut said) {
            said.to_string().into()
        } else {
            body
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::events::Events;
    use super::*;

    fn asked(body: Value) -> (Value, Box<dyn AnswerTranslator>) {
        let (sent, back) = Codex.request(body.to_string().as_bytes()).unwrap();
        (serde_json::from_slice(&sent).unwrap(), back)
    }

    fn function(name: &str) -> Value {
        json!({ "type": "function", "name": name, "description": "Does it.", "strict": false,
                "parameters": { "type": "object", "properties": {} } })
    }

    fn namespace(name: &str, tools: &[&str]) -> Value {
        let tools: Vec<Value> = tools.iter().map(|tool| function(tool)).collect();
        json!({ "type": "namespace", "name": name, "description": "A server.", "tools": tools })
    }

    #[test]
    fn a_servers_tools_become_functions_and_a_providers_own_are_left_out() {
        let (sent, _) = asked(json!({
            "model": "one", "stream": true, "instructions": "Be brief.",
            "tools": [
                function("shell_command"),
                { "type": "web_search" },
                { "type": "tool_search" },
                { "type": "custom", "name": "apply_patch" },
                namespace("mcp__weather__", &["lookup", "map"]),
                namespace("notes", &["lookup"]),
                // The name a server's tool would get.
                function("notes__lookup"),
            ],
            "input": "hello",
        }));
        let names: Vec<&str> = sent["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| {
                assert_eq!(tool["type"], "function");
                assert_eq!(tool["description"], "Does it.");
                tool["name"].as_str().unwrap()
            })
            .collect();
        assert_eq!(
            names,
            [
                "shell_command",
                "mcp__weather__lookup",
                "mcp__weather__map",
                "notes__lookup_2",
                "notes__lookup"
            ]
        );
        assert_eq!(sent["instructions"], "Be brief.");
        assert_eq!(sent["input"], "hello");
        assert_eq!(sent["stream"], true);
    }

    #[test]
    fn a_conversation_keeps_what_was_said_and_done_and_leaves_out_what_cannot_be_read() {
        let message = |role: &str, kind: &str, said: &str| json!({ "type": "message", "role": role, "content": [{ "type": kind, "text": said }] });
        let (sent, _) = asked(json!({
            "tools": [namespace("weather", &["lookup"])],
            "input": [
                message("user", "input_text", "hi"),
                { "type": "additional_tools", "tools": [] },
                { "type": "reasoning", "summary": [], "encrypted_content": "gAAAA" },
                { "type": "reasoning", "summary": [], "encrypted_content": "gAAAA",
                  "content": [{ "type": "reasoning_text", "text": "Hm." }] },
                { "type": "function_call", "call_id": "c1", "namespace": "weather",
                  "name": "lookup", "arguments": "{}" },
                { "type": "function_call_output", "call_id": "c1", "output": [
                    { "type": "input_text", "text": "Sunny." },
                    { "type": "input_image", "image_url": "data:image/png;base64,AAAA" }] },
                { "type": "custom_tool_call", "call_id": "c2", "name": "apply_patch", "input": "*** Begin" },
                { "type": "custom_tool_call_output", "call_id": "c2", "output": "Done." },
                { "type": "tool_search_call", "call_id": "c3", "arguments": {} },
                { "type": "function_call_output", "call_id": "c3", "output": "found" },
                { "type": "web_search_call", "status": "completed" },
                { "type": "function_call", "call_id": "c4", "namespace": "gone",
                  "name": "tool", "arguments": "{}" },
                message("assistant", "output_text", "It is sunny."),
            ],
        }));
        assert_eq!(
            sent["input"],
            json!([
                message("user", "input_text", "hi"),
                { "type": "reasoning", "summary": [],
                  "content": [{ "type": "reasoning_text", "text": "Hm." }] },
                { "type": "function_call", "call_id": "c1", "name": "weather__lookup", "arguments": "{}" },
                { "type": "function_call_output", "call_id": "c1", "output": "Sunny.\n[picture]" },
                { "type": "function_call", "call_id": "c2", "name": "apply_patch",
                  "arguments": "{\"input\":\"*** Begin\"}" },
                { "type": "function_call_output", "call_id": "c2", "output": "Done." },
                { "type": "function_call", "call_id": "c4", "name": "gone__tool", "arguments": "{}" },
                message("assistant", "output_text", "It is sunny."),
            ])
        );
    }

    #[test]
    fn a_request_that_is_no_json_object_is_refused_with_a_sentence() {
        for body in [&b"{"[..], b"[]", b""] {
            assert!(Codex.request(body).is_err());
        }
    }

    #[test]
    fn a_call_is_named_back_wherever_the_stream_is_cut() {
        let call = |name: &str| json!({ "type": "function_call", "id": "fc", "call_id": "c1", "name": name, "arguments": "{\"city\":\"Köln\"}" });
        let event = |json: Value| {
            format!(
                "event: {}\ndata: {json}\n\n",
                json["type"].as_str().unwrap()
            )
        };
        let added = event(
            json!({ "type": "response.output_item.added", "output_index": 0,
                                  "item": call("weather__lookup") }),
        );
        let delta =
            event(json!({ "type": "response.function_call_arguments.delta", "delta": "{" }));
        let words = event(json!({ "type": "response.output_text.delta",
                                  "delta": "a \"function_call\" of weather__lookup" }));
        let own = event(
            json!({ "type": "response.output_item.done", "output_index": 1,
                                "item": call("shell_command") }),
        );
        let last = event(json!({ "type": "response.completed", "response": {
            "id": "r", "output": [call("weather__lookup"), call("shell_command")] } }));
        let stream = [": life\n\n", &added, &delta, &words, &own, &last].concat();
        let body =
            json!({ "tools": [function("shell_command"), namespace("weather", &["lookup"])] });
        let mut named = call("lookup");
        named["namespace"] = "weather".into();
        for cut in 0..=stream.len() {
            let (_, mut back) = asked(body.clone());
            let mut events = Events::default();
            let mut came = events.take(&stream.as_bytes()[..cut]);
            came.extend(events.take(&stream.as_bytes()[cut..]));
            let came: Vec<Bytes> = came.into_iter().map(|event| back.event(event)).collect();
            assert_eq!(came.len(), 6, "cut at {cut}");
            let json =
                |at: usize| -> Value { serde_json::from_slice(data(&came[at]).unwrap()).unwrap() };
            assert_eq!(json(1)["item"], named, "cut at {cut}");
            assert!(came[1].starts_with(b"event: response.output_item.added\n"));
            for (at, same) in [(0, ": life\n\n"), (2, &delta), (3, &words), (4, &own)] {
                assert_eq!(came[at], same.as_bytes(), "cut at {cut}");
            }
            let output = &json(5)["response"]["output"];
            assert_eq!(
                *output,
                json!([named, call("shell_command")]),
                "cut at {cut}"
            );
        }
    }

    #[test]
    fn an_answer_that_is_no_stream_is_named_back_too() {
        let (_, mut back) = asked(json!({ "tools": [namespace("weather", &["lookup"])] }));
        let answer = json!({ "output": [{ "type": "function_call", "name": "weather__lookup" }] });
        let said: Value = serde_json::from_slice(&back.whole(answer.to_string().into())).unwrap();
        assert_eq!(said["output"][0]["name"], "lookup");
        assert_eq!(said["output"][0]["namespace"], "weather");
        let error = Bytes::from_static(b"not json");
        assert_eq!(back.whole(error.clone()), error);
    }
}
