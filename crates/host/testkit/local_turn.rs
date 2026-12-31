//! What a model that is none answers, for the fake llama.cpp and the fake
//! servers of a user's own: it says something, or calls a tool it was given,
//! as OpenAI's chat completions or its responses.

use std::io::Write;
use std::net::TcpStream;

use serde_json::{Value, json};

/// One piece of a chunked body. Whether somebody still reads.
pub fn piece(stream: &mut TcpStream, text: &str) -> bool {
    write!(stream, "{:x}\r\n{text}\r\n", text.len()).is_ok()
}

pub fn begin(stream: &mut TcpStream) {
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
    );
}

pub fn whole(stream: &mut TcpStream, status: u16, body: &Value) {
    let body = body.to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 {status} Said\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// `json` as an event of a stream.
pub fn event(json: &Value) -> String {
    match json["type"].as_str() {
        Some(name) => format!("event: {name}\ndata: {json}\n\n"),
        None => format!("data: {json}\n\n"),
    }
}

/// What it answers with.
pub enum Turn {
    Says(String),
    Calls { tool: String, arguments: String },
}

impl Turn {
    /// What `body` asks for, or `None` for the answer it gives any other.
    pub fn of(body: &Value, responses: bool) -> Option<Self> {
        let tools = body["tools"].as_array()?;
        let turns = body[if responses { "input" } else { "messages" }].as_array()?;
        let last = turns.last()?;
        // Read no more loosely than llama.cpp reads it.
        if responses {
            for turn in turns {
                let kind = turn["type"].as_str().unwrap_or("message");
                let known = [
                    "message",
                    "function_call",
                    "function_call_output",
                    "reasoning",
                ];
                assert!(known.contains(&kind), "Cannot determine type of 'item'");
                assert!(turn.get("namespace").is_none() && turn.get("encrypted_content").is_none());
            }
        }
        let result = if responses {
            (last["type"] == "function_call_output").then(|| &last["output"])
        } else {
            (last["role"] == "tool").then(|| &last["content"])
        };
        if let Some(result) = result {
            let said = result.as_str().expect("a result is text");
            return Some(Self::Says(format!("It said: {said}")));
        }
        let content = &last["content"];
        let parts = content.as_array().into_iter().flatten();
        let text: String = match content.as_str() {
            Some(text) => text.to_owned(),
            None => parts.filter_map(|part| part["text"].as_str()).collect(),
        };
        let (tool, arguments) = text.trim().strip_prefix("call ")?.split_once(' ')?;
        let name = |given: &Value| {
            assert_eq!(given["type"], "function");
            let holds = if responses { given } else { &given["function"] };
            holds["name"] == tool
        };
        Some(if tools.iter().any(name) {
            Self::Calls {
                tool: tool.to_owned(),
                arguments: arguments.to_owned(),
            }
        } else {
            Self::Says(format!("There is no {tool}"))
        })
    }

    fn item(&self) -> Value {
        match self {
            Self::Says(text) => json!({
                "type": "message", "id": "msg_1", "role": "assistant", "status": "completed",
                "content": [{ "type": "output_text", "text": text }],
            }),
            Self::Calls { tool, arguments } => json!({
                "type": "function_call", "id": "fc_1", "call_id": "call_1", "status": "completed",
                "name": tool, "arguments": arguments,
            }),
        }
    }

    fn output(&self) -> Value {
        json!([self.item()])
    }

    /// The events of it that come before the end.
    pub fn events(&self, responses: bool) -> Vec<Value> {
        match self {
            Self::Says(text) if responses => vec![
                json!({ "type": "response.output_text.delta", "delta": text }),
                json!({ "type": "response.output_item.done", "output_index": 0, "item": self.item() }),
            ],
            Self::Says(text) => vec![json!({ "choices": [{ "delta": { "content": text } }] })],
            Self::Calls { arguments, .. } if responses => vec![
                json!({ "type": "response.function_call_arguments.delta", "delta": arguments }),
                json!({ "type": "response.output_item.done", "output_index": 0, "item": self.item() }),
            ],
            Self::Calls { tool, arguments } => {
                let (first, rest) = arguments.split_at(1);
                let call =
                    |call: Value| json!({ "choices": [{ "delta": { "tool_calls": [call] } }] });
                vec![
                    call(json!({ "index": 0, "id": "call_1", "type": "function",
                        "function": { "name": tool, "arguments": first } })),
                    call(json!({ "index": 0, "function": { "arguments": rest } })),
                ]
            }
        }
    }

    /// Sends what comes after them, the end of the body with it.
    pub fn end(&self, stream: &mut TcpStream, responses: bool) {
        if responses {
            let whole = json!({
                "type": "response.completed",
                "response": { "id": "resp_1", "output": self.output() },
            });
            piece(stream, &event(&whole));
        } else {
            piece(stream, "data: [DONE]\n\n");
        }
        let _ = write!(stream, "0\r\n\r\n");
    }
}
