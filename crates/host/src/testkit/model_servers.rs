//! The model servers a user runs, but for their models: each listens on
//! loopback at a port of its own, never its usual one, answers what a look asks
//! as the real one does, and keeps what it was asked. A session's request is
//! answered as `floti-fake-llama` answers one.
//!
//! What they answer is copied from their makers' source and documentation:
//!
//! - Ollama: <https://github.com/ollama/ollama/blob/main/server/routes.go>,
//!   <https://github.com/ollama/ollama/blob/main/docs/api.md> and
//!   <https://github.com/ollama/ollama/blob/main/docs/openai.md>.
//! - LM Studio: <https://lmstudio.ai/docs/developer/rest/endpoints>, which has
//!   its `/api/v0` and `/api/v1`, and
//!   <https://github.com/lmstudio-ai/lmstudio.js>, whose client tells it by
//!   `/lmstudio-greeting`.
//! - llama.cpp, which is the Llama app's server too:
//!   <https://github.com/ggml-org/llama.cpp/tree/master/tools/server>.
//! - Another: vLLM's list of models,
//!   <https://docs.vllm.ai/en/latest/serving/openai_compatible_server.html>.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use serde_json::{Value, json};

use super::local_turn::{Turn, begin, event, piece, whole};

const CHAT: &str = "POST /v1/chat/completions";
const RESPONSES: &str = "POST /v1/responses";

/// Something it was asked.
#[derive(Debug, Clone)]
pub struct ModelServerAsked {
    /// `GET /api/tags`.
    pub what: String,
    pub body: Vec<u8>,
    pub key: Option<String>,
}

/// What it answers a question: a status, and JSON or a text.
type Answered = (u16, Value);

struct Shared {
    /// What it says it is, in every answer.
    name: Option<&'static str>,
    /// By the question, of `/api/show` with the model's name after it.
    answers: Mutex<HashMap<String, Answered>>,
    /// For what has no answer.
    unknown: fn(&str) -> Answered,
    asked: Mutex<Vec<ModelServerAsked>>,
    /// What it takes and says nothing to: how such questions begin.
    stalls: Mutex<Option<String>>,
    /// Those it holds, and how many of them whoever asked has given up.
    held: Mutex<Vec<TcpStream>>,
    given_up: AtomicUsize,
    /// Its next answers end in the middle.
    cuts: AtomicBool,
    ends: AtomicBool,
}

pub struct FakeModelServer {
    port: u16,
    shared: Arc<Shared>,
    serving: Option<JoinHandle<()>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeModelServer {
    /// Ollama with `writer:latest`, which thinks, sees and is loaded,
    /// `plain:8b`, and three no session can use: one for embeddings, one with
    /// no tools and one that runs in Ollama's cloud.
    pub fn ollama() -> Self {
        let tag = |name: &str, size: u64| {
            json!({
                "name": name, "model": name, "modified_at": "2026-10-02T10:00:00Z", "size": size,
                "digest": "0a8c", "details": {
                    "parent_model": "", "format": "gguf", "family": "llama",
                    "families": ["llama"], "parameter_size": "8.0B", "quantization_level": "Q4_K_M",
                },
            })
        };
        let mut remote = tag("large:cloud", 300);
        remote["remote_model"] = json!("large");
        remote["remote_host"] = json!("https://ollama.com:443");
        let running = json!({ "models": [{
            "name": "writer:latest", "model": "writer:latest", "size": 6_000_000_000_u64,
            "size_vram": 6_000_000_000_u64, "expires_at": "2026-10-02T10:05:00Z",
            "context_length": 65536,
        }] });
        let show = |capabilities: Value, parameters: &str| {
            json!({
                "template": "{{ .Prompt }}", "parameters": parameters, "capabilities": capabilities,
                "model_info": { "general.architecture": "llama", "llama.context_length": 131_072 },
                "details": { "format": "gguf" },
            })
        };
        let mut writer = show(json!(["completion", "vision", "tools", "thinking"]), "");
        writer["thinking"] = json!({ "values": [true, false] });
        Self::start(
            None,
            [
                ("GET /", (200, json!("Ollama is running"))),
                ("GET /api/version", (200, json!({ "version": "0.13.5" }))),
                (
                    "GET /api/tags",
                    (
                        200,
                        json!({ "models": [
                            tag("writer:latest", 5_000_000_000), tag("plain:8b", 4_000_000_000),
                            tag("embed:latest", 200), tag("old:latest", 200), remote,
                        ] }),
                    ),
                ),
                ("GET /api/ps", (200, running)),
                ("POST /api/show writer:latest", (200, writer)),
                (
                    "POST /api/show plain:8b",
                    (
                        200,
                        show(
                            json!(["completion", "tools"]),
                            "stop    \"<|end|>\"\nnum_ctx                        8192",
                        ),
                    ),
                ),
                (
                    "POST /api/show embed:latest",
                    (200, show(json!(["embedding"]), "")),
                ),
                (
                    "POST /api/show old:latest",
                    (200, show(json!(["completion"]), "")),
                ),
            ],
            |_| (404, json!("404 page not found")),
        )
    }

    /// LM Studio with a model that is loaded and sees, one that is not, and
    /// one for embeddings.
    pub fn lm_studio() -> Self {
        let listed = json!({ "object": "list", "data": [
            {
                "id": "maker/seer-7b", "object": "model", "type": "vlm", "publisher": "maker",
                "arch": "qwen2_vl", "compatibility_type": "gguf", "quantization": "Q4_K_M",
                "state": "loaded", "max_context_length": 32768, "loaded_context_length": 16384,
            },
            {
                "id": "one", "object": "model", "type": "llm", "publisher": "somebody",
                "arch": "llama", "compatibility_type": "gguf", "quantization": "Q4_K_M",
                "state": "not-loaded", "max_context_length": 131_072,
            },
            {
                "id": "text-embedding-small", "object": "model", "type": "embeddings",
                "publisher": "maker", "arch": "bert", "compatibility_type": "gguf",
                "quantization": "Q4_0", "state": "not-loaded", "max_context_length": 2048,
            },
        ] });
        let more = json!({ "models": [
            {
                "type": "llm", "publisher": "maker", "key": "maker/seer-7b",
                "display_name": "Seer 7B", "architecture": "qwen2_vl",
                "quantization": { "name": "Q4_K_M", "bits_per_weight": 4 },
                "size_bytes": 4_700_000_000_u64, "params_string": "7B",
                "loaded_instances": [{ "id": "maker/seer-7b", "config": { "context_length": 16384 } }],
                "max_context_length": 32768, "format": "gguf",
                "capabilities": {
                    "vision": true, "trained_for_tool_use": true,
                    "reasoning": { "allowed_options": ["low", "medium", "high"], "default": "low" },
                },
            },
            {
                "type": "llm", "publisher": "somebody", "key": "one", "display_name": "One",
                "quantization": { "name": "Q4_K_M", "bits_per_weight": 4 },
                "size_bytes": 2_000_000_000_u64, "loaded_instances": [],
                "max_context_length": 131_072, "format": "gguf",
                "capabilities": { "vision": false, "trained_for_tool_use": false },
            },
            {
                "type": "embedding", "publisher": "maker", "key": "text-embedding-small",
                "display_name": "Small", "size_bytes": 100, "loaded_instances": [],
                "max_context_length": 2048, "format": "gguf",
            },
        ] });
        Self::start(
            None,
            [
                ("GET /lmstudio-greeting", (200, json!({ "lmstudio": true }))),
                ("GET /api/v0/models", (200, listed)),
                ("GET /api/v1/models", (200, more)),
            ],
            // It says so as if all were well.
            |what| {
                let said = format!("Unexpected endpoint or method. ({what})");
                (200, json!({ "error": said }))
            },
        )
    }

    /// llama.cpp's server with one model, called by its file.
    pub fn llama_cpp() -> Self {
        let listed = json!({
            "object": "list",
            "models": [{ "name": "models/writer-q4.gguf", "type": "model" }],
            "data": [{
                "id": "models/writer-q4.gguf", "aliases": [], "object": "model",
                "created": 1_790_000_000, "owned_by": "llamacpp",
                "architecture": { "input_modalities": ["text"], "output_modalities": ["text"] },
                "meta": {
                    "vocab_type": 2, "n_vocab": 128_256, "n_ctx": 20480, "n_ctx_train": 131_072,
                    "n_embd": 4096, "n_params": 8_000_000_000_u64, "size": 4_900_000_000_u64,
                },
            }],
        });
        let props = json!({
            "default_generation_settings": { "n_ctx": 20480, "params": {} },
            "total_slots": 1, "model_path": "models/writer-q4.gguf",
            "chat_template": "{% if enable_thinking %}<think>{% endif %}",
            "modalities": { "vision": false, "audio": false },
            "build_info": "b7900-0a1b2c3d", "is_sleeping": false,
        });
        Self::start(
            Some("llama.cpp"),
            [
                ("GET /v1/models", (200, listed)),
                ("GET /props", (200, props)),
            ],
            |_| {
                let error =
                    json!({ "code": 404, "message": "File Not Found", "type": "not_found_error" });
                (404, json!({ "error": error }))
            },
        )
    }

    /// Any other that speaks OpenAI's chat completions, with one model.
    pub fn other() -> Self {
        let listed = json!({ "object": "list", "data": [{
            "id": "org/model", "object": "model", "created": 1_790_000_000, "owned_by": "vllm",
            "root": "org/model", "parent": null, "max_model_len": 40960,
        }] });
        Self::start(Some("uvicorn"), [("GET /v1/models", (200, listed))], |_| {
            (404, json!({ "detail": "Not Found" }))
        })
    }

    fn start<const N: usize>(
        name: Option<&'static str>,
        answers: [(&str, Answered); N],
        unknown: fn(&str) -> Answered,
    ) -> Self {
        let answers = answers.map(|(what, answer)| (what.to_owned(), answer));
        let mut server = Self {
            port: 0,
            shared: Arc::new(Shared {
                name,
                answers: Mutex::new(HashMap::from(answers)),
                unknown,
                asked: Mutex::default(),
                stalls: Mutex::default(),
                held: Mutex::default(),
                given_up: AtomicUsize::new(0),
                cuts: AtomicBool::new(false),
                ends: AtomicBool::new(false),
            }),
            serving: None,
        };
        server.listen();
        server
    }

    /// Listens again, at the port it had.
    pub fn listen(&mut self) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, self.port)).expect("its port");
        self.port = listener.local_addr().expect("its address").port();
        self.shared.ends.store(false, Ordering::SeqCst);
        let shared = Arc::clone(&self.shared);
        self.serving = Some(std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if shared.ends.load(Ordering::SeqCst) {
                    return;
                }
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || shared.serve(stream));
            }
        }));
    }

    /// Is quit, as by its user: nothing answers at its port.
    pub fn quit(&mut self) {
        let Some(serving) = self.serving.take() else {
            return;
        };
        self.shared.ends.store(true, Ordering::SeqCst);
        // It wakes to one more.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        let _ = serving.join();
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Answers `what`, such as `GET /api/tags`, with this from now on.
    pub fn answer(&self, what: &str, status: u16, body: Value) {
        lock(&self.shared.answers).insert(what.to_owned(), (status, body));
    }

    /// Takes each question that begins with `what` from now on, and says
    /// nothing to it.
    pub fn stall(&self, what: &str) {
        *lock(&self.shared.stalls) = Some(what.to_owned());
    }

    /// Hangs up on every question it holds, and holds no more.
    pub fn hang_up(&self) {
        lock(&self.shared.stalls).take();
        for held in lock(&self.shared.held).drain(..) {
            let _ = held.shutdown(Shutdown::Both);
        }
    }

    /// How many of the questions it held are over.
    pub fn given_up(&self) -> usize {
        self.shared.given_up.load(Ordering::SeqCst)
    }

    /// Ends its answers to sessions in the middle from now on.
    pub fn cut(&self) {
        self.shared.cuts.store(true, Ordering::SeqCst);
    }

    /// Everything it was asked, in order.
    pub fn asked(&self) -> Vec<ModelServerAsked> {
        lock(&self.shared.asked).clone()
    }

    /// The questions of [`Self::asked`], each once and in the alphabet's order.
    pub fn questions(&self) -> Vec<String> {
        let mut all: Vec<_> = self.asked().into_iter().map(|asked| asked.what).collect();
        all.sort();
        all.dedup();
        all
    }
}

impl Drop for FakeModelServer {
    fn drop(&mut self) {
        self.quit();
    }
}

impl Shared {
    fn serve(&self, mut stream: TcpStream) -> Option<()> {
        let mut reader = BufReader::new(stream.try_clone().ok()?);
        let mut head = Vec::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).ok()? == 0 {
                return None;
            }
            if line.trim().is_empty() {
                break;
            }
            head.push(line.trim().to_owned());
        }
        let header = |name: &str| {
            head.iter().skip(1).find_map(|line| {
                let (key, value) = line.split_once(':')?;
                (key.eq_ignore_ascii_case(name)).then(|| value.trim().to_owned())
            })
        };
        let length = header("content-length").and_then(|length| length.parse().ok());
        let mut body = vec![0; length.unwrap_or(0)];
        reader.read_exact(&mut body).ok()?;
        let (what, _) = head.first()?.rsplit_once(' ')?;
        lock(&self.asked).push(ModelServerAsked {
            what: what.to_owned(),
            body: body.clone(),
            key: header("authorization"),
        });
        if self.holds(what) {
            lock(&self.held).push(stream.try_clone().ok()?);
            // Nothing more comes until whoever asked is gone.
            let _ = reader.read(&mut [0]);
            self.given_up.fetch_add(1, Ordering::SeqCst);
            return None;
        }
        let json: Value = serde_json::from_slice(&body).unwrap_or_default();
        let named = match what {
            "POST /api/show" => format!("{what} {}", json["model"].as_str()?),
            _ => what.to_owned(),
        };
        let given = lock(&self.answers).get(&named).cloned();
        match given {
            None if matches!(what, CHAT | RESPONSES) => {
                self.turn(&mut stream, &json, what == RESPONSES);
            }
            given => {
                let (status, said) = given.unwrap_or_else(|| (self.unknown)(what));
                self.say(&mut stream, status, &said);
            }
        }
        Some(())
    }

    fn holds(&self, what: &str) -> bool {
        let stalls = lock(&self.stalls);
        stalls.as_ref().is_some_and(|start| what.starts_with(start))
    }

    fn say(&self, stream: &mut TcpStream, status: u16, said: &Value) {
        let (kind, text) = match said {
            Value::String(text) => ("text/plain", text.clone()),
            json => ("application/json", json.to_string()),
        };
        let name = self
            .name
            .map_or_else(String::new, |name| format!("Server: {name}\r\n"));
        let _ = write!(
            stream,
            "HTTP/1.1 {status} Said\r\n{name}Content-Type: {kind}\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{text}",
            text.len()
        );
    }

    /// Answers a session's request, with its model's name where it is asked
    /// for nothing a model does.
    fn turn(&self, stream: &mut TcpStream, body: &Value, responses: bool) {
        let model = body["model"].as_str().unwrap_or("no model");
        let turn = Turn::of(body, responses).unwrap_or(Turn::Says(format!("{model} answers")));
        if body["stream"] != true {
            let said =
                json!({ "choices": [{ "message": { "content": format!("{model} answers") } }] });
            return whole(stream, 200, &said);
        }
        begin(stream);
        for said in turn.events(responses) {
            piece(stream, &event(&said));
        }
        if !self.cuts.load(Ordering::SeqCst) {
            turn.end(stream, responses);
        }
    }
}
