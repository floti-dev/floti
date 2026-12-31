//! `floti-fake-llama`: llama.cpp's server as a router, which has no model. It
//! is given the same words and the same preset file, and answers what the
//! local models tests' host asks as the real one does.
//!
//! What a model of it does is said by its `chat-template-kwargs`, a JSON object
//! a test sets as a user would:
//!
//! - `fake-loads-at`, `fake-reads-at`, `fake-answers-at`: it is half done with
//!   that, and does the rest once the file named is there.
//! - `fake-load`, `room` or `words`: it does not fit, or it says a great deal
//!   of why not.
//! - `fake-dies`, `loading` or `answering`: the whole program ends there.
//! - `fake-cuts`: its answer ends in the middle.
//!
//! A test's host gives it one variable, `FAKE_LLAMA_LISTENS_AT`: it listens once
//! the file named there is.
//!
//! It answers with its model's id, how many loads this run made, the run's
//! own name and whether it was asked how far it read. Two things in a request have it
//! answer another way, when it was given tools: asked to `call <tool>
//! <arguments>`, it calls that tool, and given what a call of its came to, it
//! answers `It said: ` and that. A tool it was not given it says it does not
//! have.
//!
//! A model loaded has a context of [`CONTEXT`] tokens. A file called
//! `fake-version` beside the program is what it says its version is.

mod run_id;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

const CONTEXT: u64 = 24576;

type Section = BTreeMap<String, String>;

#[derive(Default)]
struct State {
    sections: BTreeMap<String, Section>,
    loaded: Option<String>,
    loads: usize,
    /// Answers being given.
    answering: usize,
    followers: Vec<Sender<String>>,
}

struct Fake {
    /// This run's alone, where a later run can have its pid.
    run: String,
    preset: PathBuf,
    key: String,
    state: Mutex<State>,
    changed: Condvar,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1).cloned()
    };
    if args.iter().any(|arg| arg == "--version") {
        let beside = std::env::current_exe().expect("its own path");
        let said = std::fs::read_to_string(beside.with_file_name("fake-version"));
        let said = said.unwrap_or_else(|_| "1.2.0 (build 13368, commit fake)".into());
        eprintln!("version: {}", said.trim());
        return;
    }
    if args.iter().any(|arg| arg == "--list-devices") {
        // A build for CUDA that lacks something of the driver.
        let place = std::env::current_exe().expect("its own path");
        if place.to_string_lossy().contains("-cuda-") {
            println!("Available devices:\n  (none)");
            return;
        }
        println!("Available devices:\n  CUDA0: A Card (12287 MiB, 11000 MiB free)");
        return;
    }
    // Floti takes the user's own variables for it away.
    let named = |name: &std::ffi::OsStr| name.to_string_lossy().to_uppercase();
    let theirs = |name: &str| name.starts_with("LLAMA_") && name != "LLAMA_API_KEY";
    assert!(!std::env::vars_os().any(|(name, _)| theirs(&named(&name))));
    let key = std::env::var("LLAMA_API_KEY").expect("a key");
    assert!(!args.iter().any(|arg| arg.contains(&key)));
    for off in ["--no-ui", "--no-agent"] {
        assert!(args.iter().any(|arg| arg == off), "{off}");
    }
    assert_eq!(after("--host").as_deref(), Some("127.0.0.1"));
    assert_eq!(after("--models-max").as_deref(), Some("1"));
    let port: u16 = after("--port").expect("a port").parse().expect("a number");
    let fake = Arc::new(Fake {
        run: run_id::run_id(),
        preset: after("--models-preset").expect("a preset").into(),
        key,
        state: Mutex::default(),
        changed: Condvar::new(),
    });
    fake.read_preset();
    if let Ok(file) = std::env::var("FAKE_LLAMA_LISTENS_AT") {
        wait_for(&file);
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("its port");
    for stream in listener.incoming().flatten() {
        let fake = Arc::clone(&fake);
        std::thread::spawn(move || fake.serve(stream));
    }
}

fn wait_for(file: &str) {
    while !Path::new(file).exists() {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One piece of a chunked body. Whether somebody still reads.
fn piece(stream: &mut TcpStream, text: &str) -> bool {
    write!(stream, "{:x}\r\n{text}\r\n", text.len()).is_ok()
}

fn begin(stream: &mut TcpStream) {
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
    );
}

fn whole(stream: &mut TcpStream, status: u16, body: &Value) {
    let body = body.to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 {status} Said\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn error(message: &str) -> Value {
    json!({ "error": { "code": 500, "message": message, "type": "server_error" } })
}

impl Fake {
    fn read_preset(&self) {
        let text = std::fs::read_to_string(&self.preset).expect("read the preset");
        let mut sections: BTreeMap<String, Section> = BTreeMap::new();
        let mut name = String::new();
        for line in text.lines() {
            if let Some(section) = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
            {
                name = section.to_owned();
                sections.entry(name.clone()).or_default();
            } else if let Some((key, value)) = line.split_once(" = ") {
                let section = sections.entry(name.clone()).or_default();
                section.insert(key.to_owned(), value.to_owned());
                if key == "chat-template-kwargs" {
                    let told: Section = serde_json::from_str(value).expect("it is JSON");
                    section.extend(told);
                }
            }
        }
        let mut state = self.state.lock().unwrap();
        if let Some(loaded) = state.loaded.clone()
            && state.sections.get(&loaded) != sections.get(&loaded)
        {
            state.loaded = None;
            tell(&mut state, &loaded, &json!({ "status": "unloaded" }));
        }
        state.sections = sections;
    }

    fn serve(&self, mut stream: TcpStream) {
        let mut reader = BufReader::new(stream.try_clone().expect("its other half"));
        let mut head = Vec::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            if line.trim().is_empty() {
                break;
            }
            head.push(line.trim().to_owned());
        }
        let header = |name: &str| {
            head.iter().skip(1).find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.eq_ignore_ascii_case(name)
                    .then(|| value.trim().to_owned())
            })
        };
        let length = header("content-length").and_then(|length| length.parse().ok());
        let mut body = vec![0; length.unwrap_or(0)];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let asked: Vec<&str> = head[0].split(' ').collect();
        if asked[1] == "/health" {
            return whole(&mut stream, 200, &json!({ "status": "ok" }));
        }
        if header("authorization") != Some(format!("Bearer {}", self.key)) {
            return whole(&mut stream, 401, &error("Invalid API Key"));
        }
        match (asked[0], asked[1]) {
            ("GET", "/models/sse") => {
                let (send, events) = channel();
                self.state.lock().unwrap().followers.push(send);
                begin(&mut stream);
                for event in events {
                    if !piece(&mut stream, &event) {
                        return;
                    }
                }
            }
            ("GET", "/models?reload=1") => {
                self.read_preset();
                whole(&mut stream, 200, &json!({ "data": [] }));
            }
            ("GET", "/models") => {
                let state = self.state.lock().unwrap();
                let listed = state.sections.keys().map(|id| {
                    let is_loaded = state.loaded.as_ref() == Some(id);
                    let meta = is_loaded.then(|| json!({ "n_ctx": CONTEXT }));
                    json!({ "id": id, "object": "model", "meta": meta })
                });
                let data: Vec<Value> = listed.collect();
                drop(state);
                whole(&mut stream, 200, &json!({ "data": data }));
            }
            ("POST", path @ ("/v1/chat/completions" | "/v1/responses")) => {
                let body = serde_json::from_slice(&body).expect("a request is JSON");
                self.answer(&mut stream, &body, path == "/v1/responses");
            }
            _ => whole(&mut stream, 404, &error("File Not Found")),
        }
    }

    /// Loads `model`, as the request that asks for it waits.
    fn load(&self, model: &str) -> Result<(Section, usize), String> {
        let mut state = self.state.lock().unwrap();
        let section = state.sections.get(model).cloned();
        let section = section.ok_or_else(|| format!("model '{model}' not found"))?;
        if state.loaded.as_deref() != Some(model) {
            if state.answering > 0 {
                return Err("a model was taken from an answer".to_owned());
            }
            if let Some(before) = state.loaded.take() {
                tell(&mut state, &before, &json!({ "status": "unloaded" }));
            }
            let far = |value: f64| {
                json!({ "status": "loading", "progress": {
                    "stages": ["text_model"], "current": "text_model", "value": value,
                } })
            };
            tell(&mut state, model, &far(0.0));
            if section
                .get("fake-dies")
                .is_some_and(|when| when == "loading")
            {
                std::process::exit(3);
            }
            if let Some(why) = section.get("fake-load") {
                if why == "words" {
                    return Err(format!("not found {}", "x".repeat(1 << 20)));
                }
                assert_eq!(why, "room");
                eprintln!("alloc_buffer: failed to allocate CUDA0 buffer of size 1");
                tell(&mut state, model, &json!({ "status": "failed" }));
                return Err(format!("model name={model} failed to load"));
            }
            tell(&mut state, model, &far(0.5));
            if let Some(file) = section.get("fake-loads-at") {
                // Only the state is let go: another request waits for the same.
                state.answering += 1;
                drop(state);
                wait_for(file);
                state = self.state.lock().unwrap();
                state.answering -= 1;
            }
            state.loads += 1;
            state.loaded = Some(model.to_owned());
            tell(
                &mut state,
                model,
                &json!({ "status": "loaded", "info": {} }),
            );
            self.changed.notify_all();
        }
        state.answering += 1;
        Ok((section, state.loads))
    }

    fn answer(&self, stream: &mut TcpStream, body: &Value, responses: bool) {
        let model = body["model"].as_str().expect("a model");
        let (section, loads) = match self.load(model) {
            Ok(loaded) => loaded,
            Err(why) => {
                let status = if why.contains("not found") { 400 } else { 500 };
                return whole(stream, status, &error(&why));
            }
        };
        let progress = body["return_progress"] == true;
        let said = format!("{model} load {loads} run {} progress {progress}", self.run);
        let turn = Turn::of(body, responses).unwrap_or(Turn::Says(said.clone()));
        if body["stream"] == true {
            self.stream(stream, &section, &turn, responses);
        } else {
            let message = json!({ "choices": [{ "message": { "content": said } }] });
            whole(stream, 200, &message);
        }
        self.state.lock().unwrap().answering -= 1;
    }

    fn stream(&self, stream: &mut TcpStream, section: &Section, turn: &Turn, responses: bool) {
        begin(stream);
        let event = |json: &Value| match json["type"].as_str() {
            Some(name) => format!("event: {name}\ndata: {json}\n\n"),
            None => format!("data: {json}\n\n"),
        };
        let read = |processed: u64| {
            let far = json!({ "total": 4000, "cache": 0, "processed": processed, "time_ms": 1 });
            if responses {
                json!({ "type": "response.in_progress", "response": {}, "prompt_progress": far })
            } else {
                json!({ "choices": [], "prompt_progress": far })
            }
        };
        piece(stream, &event(&read(1000)));
        if let Some(file) = section.get("fake-reads-at") {
            wait_for(file);
        }
        piece(stream, &event(&read(4000)));
        // Cut where no event ends, as a network cuts.
        let first: String = turn.events(responses).iter().map(event).collect();
        let (before, after) = first.split_at(first.len() / 2);
        piece(stream, before);
        piece(stream, after);
        if let Some(file) = section.get("fake-answers-at") {
            wait_for(file);
        }
        if section
            .get("fake-dies")
            .is_some_and(|when| when == "answering")
        {
            std::process::exit(3);
        }
        if section.contains_key("fake-cuts") {
            return;
        }
        if responses {
            piece(
                stream,
                &event(&json!({
                    "type": "response.completed",
                    "response": { "id": "resp_1", "output": turn.output() },
                })),
            );
        } else {
            piece(stream, "data: [DONE]\n\n");
        }
        let _ = write!(stream, "0\r\n\r\n");
    }
}

/// What it answers with.
enum Turn {
    Says(String),
    Calls { tool: String, arguments: String },
}

impl Turn {
    /// What `body` asks for, or `None` for the answer it gives any other.
    fn of(body: &Value, responses: bool) -> Option<Self> {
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
    fn events(&self, responses: bool) -> Vec<Value> {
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
}

/// Tells those that follow what `model` does.
fn tell(state: &mut State, model: &str, data: &Value) {
    let event = json!({ "model": model, "event": "status_change", "data": data });
    let event = format!("data: {event}\n\n");
    state
        .followers
        .retain(|follower| follower.send(event.clone()).is_ok());
}
