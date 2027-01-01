//! What a session's program asks of a local model, and what it is answered.
//!
//! The listener has checked who asks before anything here runs, and a session
//! reaches three addresses alone: the list of models, a chat completion and a
//! response. The list is Floti's own, and says more of each model than OpenAI's.
//! Asked for as `/v1/models/after/<version>` with the `version` of one a program
//! has, it is held back until there is another, or for [`LIST_HELD`]. The two others are passed on to the
//! server Floti runs, with nothing taken out: a field that asks for how far a
//! long message was read is added. For a model of a server of the user's they
//! go to that server, word for word but for the model's name, which is the
//! server's own.
//!
//! **A streamed answer begins at once**, however long the model takes to be
//! its turn, to load and to read, as programs give up on an address that says
//! nothing for five minutes. A model that does nothing for long is given up
//! instead ([`Patience`](super::Patience)), as those signs would hide it for
//! ever. Until the first event comes, and wherever the
//! model is silent for long, a sign of life goes out every [`SIGN_EVERY`], of
//! the kind the program counts as one ([`Dialect::sign`]). So a failure after
//! that comes as an event too, one the program shows once and does not try
//! again on ([`Dialect::failure`]).
//!
//! **What one program needs changed** is done by its [`Translator`], in one
//! place: [`translator`].

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http::header::{CACHE_CONTROL, CONTENT_TYPE};
use http::{HeaderValue, Method, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::json;
use serde_json::value::RawValue;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Interval;

use super::codex::Codex;
use super::events::{Events, data};
use super::router::Router;
use super::{Asked, Does, ENDED, STOPPING, Server, hundredths, lock, media, servers};
use crate::agent::local::gone_from_session;
use crate::agent_tools::{Answer, GrantId, Holds, StreamBody};
use floti_protocol::channels::local_models::LocalModelFit;

/// How often a stream that has nothing to say shows that it goes on.
pub const SIGN_EVERY: Duration = Duration::from_secs(5);

/// How long a program that has the list waits at most to be told it again.
pub const LIST_HELD: Duration = Duration::from_secs(50);

/// Of a model's id that is here no more, how much is said.
const ID_SHOWN: usize = 200;

/// Pieces of an answer that wait for a program that reads slowly.
const QUEUE: usize = 32;

/// The most of an error that is read.
const ERROR_MAX: usize = 64 * 1024;
/// The largest answer that is no stream.
const WHOLE_MAX: usize = 64 * 1024 * 1024;

/// How a program speaks to a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// OpenAI's chat completions, as Pi and OpenCode speak.
    Chat,
    /// OpenAI's responses, as Codex speaks.
    Responses,
}

/// Changes what one program asks into what llama.cpp takes, and the answer
/// back.
pub trait Translator: Send + Sync {
    /// The request as llama.cpp is to get it, with what changes its answer
    /// back. The error is a sentence for the program.
    fn request(&self, body: &[u8]) -> Result<(Bytes, Box<dyn AnswerTranslator>), String>;
}

/// One answer's way back.
pub trait AnswerTranslator: Send {
    /// One whole event of a stream, its empty line included, as the program is
    /// to get it.
    fn event(&mut self, event: Bytes) -> Bytes;

    /// An answer that is not a stream.
    fn whole(&mut self, body: Bytes) -> Bytes;
}

/// What is changed for the programs that speak `dialect`.
fn translator(dialect: Dialect) -> Option<&'static dyn Translator> {
    match dialect {
        Dialect::Chat => None,
        Dialect::Responses => Some(&Codex),
    }
}

impl Dialect {
    /// The dialect of a path, and the path at llama.cpp's.
    fn at(path: &str) -> Option<(Self, &'static str)> {
        match path {
            "/v1/chat/completions" => Some((Self::Chat, "/v1/chat/completions")),
            "/v1/responses" => Some((Self::Responses, "/v1/responses")),
            _ => None,
        }
    }

    /// What says that the answer is still to come. A comment does for a chat;
    /// Codex counts only events, and takes this one at any time.
    fn sign(self) -> Bytes {
        match self {
            Self::Chat => Bytes::from_static(b": waiting\n\n"),
            Self::Responses => event(&json!({
                "type": "response.in_progress",
                "response": {
                    "id": "resp_wait",
                    "object": "response",
                    "status": "in_progress",
                    "output": [],
                },
            })),
        }
    }

    /// The end of an answer that failed: `code` and `why`.
    fn failure(self, code: &str, why: &str) -> Bytes {
        match self {
            Self::Chat => event(&error(code, why)),
            // Codex tries again on any other code but the one it knows for a
            // conversation that has grown too long.
            Self::Responses => event(&json!({
                "type": "response.failed",
                "response": {
                    "id": "resp_wait",
                    "object": "response",
                    "status": "failed",
                    "output": [],
                    "error": {
                        "code": if code == TOO_LONG { "context_length_exceeded" } else { "invalid_prompt" },
                        "message": why,
                    },
                },
            })),
        }
    }

    /// Whether `event` is the last of an answer.
    fn is_last(self, event: &[u8]) -> bool {
        let Some(data) = data(event) else {
            return false;
        };
        match self {
            Self::Chat => data == b"[DONE]" || data.starts_with(b"{\"error\""),
            Self::Responses => {
                #[derive(Deserialize)]
                struct Kind<'a> {
                    #[serde(rename = "type", borrow)]
                    kind: std::borrow::Cow<'a, str>,
                }
                serde_json::from_slice::<Kind>(data).is_ok_and(|event| {
                    matches!(
                        &*event.kind,
                        "response.completed" | "response.incomplete" | "response.failed" | "error"
                    )
                })
            }
        }
    }
}

/// llama.cpp's word for a message longer than the model's context.
const TOO_LONG: &str = "exceed_context_size_error";
const REFUSED: &str = "invalid_request_error";
const FAILED: &str = "server_error";

/// `json` as one event, named as its type is.
fn event(json: &serde_json::Value) -> Bytes {
    let name = json.get("type").and_then(serde_json::Value::as_str);
    let name = name.map_or_else(String::new, |name| format!("event: {name}\n"));
    Bytes::from(format!("{name}data: {json}\n\n"))
}

/// An error as OpenAI's API says one, which every program reads.
fn error(kind: &str, why: &str) -> serde_json::Value {
    json!({ "error": { "message": why, "type": kind, "code": null, "param": null } })
}

fn answer(status: StatusCode, body: Bytes) -> Answer {
    let mut answer = http::Response::new(Full::new(body).boxed());
    *answer.status_mut() = status;
    let headers = answer.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    answer
}

fn refused(status: StatusCode, kind: &str, why: &str) -> Answer {
    answer(status, Bytes::from(error(kind, why).to_string()))
}

pub fn not_found() -> Answer {
    refused(StatusCode::NOT_FOUND, REFUSED, "Not found.")
}

/// What Floti reads of a request; the rest is the model's.
#[derive(Deserialize)]
struct Request {
    model: String,
    #[serde(default)]
    stream: Option<bool>,
    #[serde(default)]
    return_progress: Option<IgnoredAny>,
}

/// `body` with the field that has llama.cpp say how far it read. Put in front,
/// so what is there stays as it is, in its order.
fn with_progress(body: &Bytes) -> Bytes {
    let Some(at) = body.iter().position(|byte| *byte == b'{') else {
        return body.clone();
    };
    let field = b"\"return_progress\":true,";
    let mut with = Vec::with_capacity(body.len() + field.len());
    with.extend_from_slice(&body[..=at]);
    with.extend_from_slice(field);
    with.extend_from_slice(&body[at + 1..]);
    Bytes::from(with)
}

/// `body` with `name` for its model, and every other byte as it is.
fn with_model(body: &Bytes, name: &str) -> Option<Bytes> {
    #[derive(Deserialize)]
    struct Named<'a> {
        #[serde(borrow)]
        model: &'a RawValue,
    }
    let text = std::str::from_utf8(body).ok()?;
    let named: Named = serde_json::from_str(text).ok()?;
    let given = named.model.get();
    // It is a part of `text` itself.
    let at = given.as_ptr() as usize - text.as_ptr() as usize;
    let name = serde_json::to_string(name).ok()?;
    let with = [&text[..at], &name, &text[at + given.len()..]].concat();
    Some(Bytes::from(with))
}

/// Has the models looked for if they never were. It can take long.
pub type LookOnce = Arc<dyn Fn() + Send + Sync>;

/// How it is asked: by whom, and what.
pub struct Ask {
    pub who: GrantId,
    pub holds: Holds,
    pub method: Method,
    /// Below the route's own.
    pub path: String,
    pub body: Bytes,
}

impl Server {
    /// Answers one request of a session. `look` is `None` once the models were
    /// looked for. `ask_servers` has the user's servers asked for theirs again.
    pub async fn answer(&self, ask: Ask, look: Option<LookOnce>, ask_servers: LookOnce) -> Answer {
        let Ask {
            who,
            holds,
            method,
            path,
            body,
        } = ask;
        if method == Method::GET && path == "/v1/models" {
            looked(look).await;
            return self.list();
        }
        if method == Method::GET
            && let Some(version) = path.strip_prefix("/v1/models/after/")
        {
            looked(look).await;
            return self.list_after(version).await;
        }
        let Some((dialect, path)) = Dialect::at(&path).filter(|_| method == Method::POST) else {
            return not_found();
        };
        let (body, back) = match translator(dialect).map(|one| one.request(&body)) {
            None => (body, None),
            Some(Ok((body, back))) => (body, Some(back)),
            Some(Err(why)) => return refused(StatusCode::BAD_REQUEST, REFUSED, &why),
        };
        let Ok(request) = serde_json::from_slice::<Request>(&body) else {
            let why = "The request names no model.";
            return refused(StatusCode::BAD_REQUEST, REFUSED, why);
        };
        if let Some(why) = media::problem(&body) {
            return refused(StatusCode::BAD_REQUEST, REFUSED, why);
        }
        // What is known now is refused as itself, before anything is begun.
        let is_served = servers::is_served(&request.model);
        if look.is_none()
            && !is_served
            && let Err(why) = self.takes(&request.model)
        {
            return refused(StatusCode::BAD_REQUEST, REFUSED, &why);
        }
        let streams = request.stream == Some(true);
        let one = One {
            server: Arc::clone(&self.0),
            who,
            holds,
            model: request.model,
            dialect,
            path,
            body: if streams && !is_served && request.return_progress.is_none() {
                with_progress(&body)
            } else {
                body
            },
            streams,
            back,
            look: if is_served { Some(ask_servers) } else { look },
        };
        if streams {
            one.stream()
        } else {
            one.whole().await
        }
    }

    /// The models, as OpenAI's API lists them, whether one is loaded or not.
    fn list(&self) -> Answer {
        let (version, models) = self.listed();
        let list = json!({ "object": "list", "data": models, "version": version });
        answer(StatusCode::OK, Bytes::from(list.to_string()))
    }

    /// The list once it is no more the one of `version`, or after a while.
    async fn list_after(&self, version: &str) -> Answer {
        let mut plans = self.0.planned.subscribe();
        let other = async {
            while !lock(&self.0.state).closed && self.listed().0 == version {
                // Its sender is this server's.
                let _ = plans.changed().await;
            }
        };
        let _ = tokio::time::timeout(LIST_HELD, other).await;
        if lock(&self.0.state).closed {
            return refused(StatusCode::SERVICE_UNAVAILABLE, FAILED, STOPPING);
        }
        self.list()
    }

    /// The models, and what tells this list from another.
    fn listed(&self) -> (String, Vec<serde_json::Value>) {
        let plan = Arc::clone(&lock(&self.0.state).plan);
        let models = plan.models.iter();
        let models = models.filter(|model| model.problem.is_none() && !model.listed_by_server);
        let served = plan.servers.iter().flat_map(|server| &server.models);
        let models: Vec<_> = models
            .map(|model| &model.given)
            .chain(served.map(|model| &model.given))
            .map(|given| {
                let mut told = given.told();
                told["object"] = "model".into();
                told["owned_by"] = "local".into();
                told
            })
            .collect();
        let mut hasher = DefaultHasher::new();
        for model in &models {
            model.to_string().hash(&mut hasher);
        }
        (format!("{:016x}", hasher.finish()), models)
    }

    fn takes(&self, model: &str) -> Result<(), String> {
        takes(&lock(&self.0.state).plan, model)
    }
}

/// Whether `model` can be run at all, or why not, a sentence.
pub(super) fn takes(plan: &super::Plan, model: &str) -> Result<(), String> {
    let planned = plan.model(model).ok_or_else(|| {
        let id: String = model.chars().take(ID_SHOWN).collect();
        gone_from_session(&id)
    })?;
    if let Some(why) = planned.problem {
        return Err(format!("{} can't be used. {why}", planned.name));
    }
    if let Err(why) = &plan.program {
        return Err(why.clone());
    }
    if planned.fit == LocalModelFit::TooBig {
        return Err(format!(
            "{} needs more memory than this computer has for it.",
            planned.name
        ));
    }
    Ok(())
}

async fn looked(look: Option<LookOnce>) {
    if let Some(look) = look {
        let _ = tokio::task::spawn_blocking(move || look()).await;
    }
}

/// One request that goes to the model.
struct One {
    server: Arc<super::Inner>,
    who: GrantId,
    holds: Holds,
    model: String,
    dialect: Dialect,
    path: &'static str,
    body: Bytes,
    streams: bool,
    back: Option<Box<dyn AnswerTranslator>>,
    /// How its model is looked for, where it was not found yet.
    look: Option<LookOnce>,
}

/// What answers a request.
enum Source {
    LlamaCpp(Arc<Router>),
    /// A server of the user's, by its name.
    Theirs(String),
}

impl Source {
    /// Something of an answer came from it.
    fn moves(&self) {
        if let Self::LlamaCpp(router) = self {
            router.moves();
        }
    }
}

/// Why a request failed: its kind and a sentence.
struct Failure(String, String);

impl Failure {
    fn new(why: String) -> Self {
        Self(FAILED.to_owned(), why)
    }
}

/// How the reading of an answer ended before its end.
enum Broken {
    Off,
    /// Nothing came of it any more.
    Still,
    TooLong,
}

/// `response` whole, of `most` bytes at most.
async fn read(
    mut response: reqwest::Response,
    most: usize,
    source: &Source,
    patience: Duration,
) -> Result<Bytes, Broken> {
    let mut whole = Vec::new();
    while let Some(piece) = next(&mut response, source, patience).await? {
        source.moves();
        if whole.len() + piece.len() > most {
            return Err(Broken::TooLong);
        }
        whole.extend_from_slice(&piece);
    }
    Ok(Bytes::from(whole))
}

async fn next(
    response: &mut reqwest::Response,
    source: &Source,
    patience: Duration,
) -> Result<Option<Bytes>, Broken> {
    let Source::LlamaCpp(router) = source else {
        return response.chunk().await.map_err(|_| Broken::Off);
    };
    tokio::select! {
        piece = response.chunk() => piece.map_err(|_| Broken::Off),
        () = router.stands_still(patience) => Err(Broken::Still),
    }
}

/// Where a stream's pieces go, and the signs in between.
struct Out {
    pieces: mpsc::Sender<Bytes>,
    signs: Interval,
    sign: Bytes,
}

impl Out {
    fn new(pieces: mpsc::Sender<Bytes>, dialect: Dialect) -> Self {
        let first = tokio::time::Instant::now() + SIGN_EVERY;
        Self {
            pieces,
            signs: tokio::time::interval_at(first, SIGN_EVERY),
            sign: dialect.sign(),
        }
    }

    async fn say(&mut self, piece: Bytes) {
        // Whoever stopped reading ends the whole of it.
        let _ = self.pieces.send(piece).await;
        self.signs.reset();
    }

    /// What `work` comes to, a sign going out as often as is due until then.
    async fn during<T>(&mut self, work: impl Future<Output = T>) -> T {
        tokio::pin!(work);
        loop {
            tokio::select! {
                done = &mut work => return done,
                _ = self.signs.tick() => {
                    let _ = self.pieces.send(self.sign.clone()).await;
                }
            }
        }
    }
}

impl super::Inner {
    /// Why nothing more of an answer of `model` comes.
    async fn broken(&self, model: &str, how: Broken, source: &Source) -> Failure {
        Failure::new(match (how, source) {
            (Broken::TooLong, _) => "The answer was too long.".to_owned(),
            (Broken::Off, Source::LlamaCpp(router)) => self.broke_off(model, router).await,
            (Broken::Still, Source::LlamaCpp(router)) => {
                self.stands_still(model, router, "answering")
            }
            (_, Source::Theirs(name)) => {
                format!("{name} stopped before its answer was whole. Try again.")
            }
        })
    }
}

impl One {
    /// Its turn, and what llama.cpp answers.
    async fn ask(&mut self, asked: &mut Asked) -> Result<(Source, reqwest::Response), Failure> {
        asked.holds().map_err(Failure::new)?;
        if servers::is_served(&self.model) {
            return self.ask_theirs(asked).await;
        }
        looked(self.look.take()).await;
        let plan = Arc::clone(&lock(&self.server.state).plan);
        takes(&plan, &self.model).map_err(|why| Failure(REFUSED.to_owned(), why))?;
        let router = asked.go().await.map_err(Failure::new)?;
        router.forget_trouble();
        asked.holds().map_err(Failure::new)?;
        let patience = self.server.means.patience;
        let sent = tokio::select! {
            sent = router.post(self.path, self.body.clone()).send() => sent,
            () = router.stands_still(patience.load) => {
                let why = self.server.stands_still(&self.model, &router, "loading");
                return Err(Failure::new(why));
            }
        };
        let Ok(response) = sent else {
            let why = self.server.not_loaded(&self.model, &router).await;
            return Err(Failure::new(why));
        };
        if response.status().is_success() {
            router.has_loaded(&self.model);
            asked.is_taken();
            self.server.has_problem(&self.model, None);
            return Ok((Source::LlamaCpp(router), response));
        }
        let status = response.status();
        let source = Source::LlamaCpp(Arc::clone(&router));
        let said = read(response, ERROR_MAX, &source, patience.answer).await;
        let (kind, message) = said_error(&said.unwrap_or_default());
        let message = message.unwrap_or_else(|| "llama.cpp refused the request.".to_owned());
        if status.is_server_error() && message.contains("failed to load") {
            let why = self.server.not_loaded(&self.model, &router).await;
            return Err(Failure::new(why));
        }
        let kind = kind.unwrap_or_else(|| REFUSED.to_owned());
        Err(Failure(kind, message))
    }

    /// What the server of the user's that has the model answers.
    async fn ask_theirs(&mut self, asked: &Asked) -> Result<(Source, reqwest::Response), Failure> {
        let refused = |why: String| Failure(REFUSED.to_owned(), why);
        let mut plan = Arc::clone(&lock(&self.server.state).plan);
        if plan.served(&self.model).is_none() {
            // It may be back since the last look, as this may be the first.
            looked(self.look.take()).await;
            plan = Arc::clone(&lock(&self.server.state).plan);
        }
        let Some((server, model)) = plan.served(&self.model) else {
            let why = servers::why_gone(&plan.servers, &self.model);
            return Err(refused(format!("{why} Choose another model with /model.")));
        };
        let name = &server.name;
        let no_responses = || refused(servers::no_responses(name));
        if self.dialect == Dialect::Responses && !model.given.responses {
            return Err(no_responses());
        }
        let body = with_model(&self.body, &model.its_id)
            .ok_or_else(|| refused("The request can't be read.".to_owned()))?;
        asked.holds().map_err(Failure::new)?;
        let sent = self
            .server
            .client()
            .map_err(Failure::new)?
            .post(format!("{}{}", model.root, self.path))
            .header(CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await;
        let Ok(response) = sent else {
            let why = servers::silent(name);
            return Err(Failure::new(format!(
                "{why} Start it again, or choose another model with /model."
            )));
        };
        let status = response.status();
        let source = Source::Theirs(name.clone());
        // LM Studio answers what it does not know as if all were well.
        let is_no_stream = || {
            let kind = response.headers().get(CONTENT_TYPE);
            kind.is_some_and(|kind| kind.as_bytes().starts_with(b"application/json"))
        };
        if status.is_success() && !(self.streams && is_no_stream()) {
            asked.is_taken();
            return Ok((source, response));
        }
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            return Err(refused(servers::wants_key(name)));
        }
        let said = read(response, ERROR_MAX, &source, Duration::ZERO).await;
        let (kind, message) = said_error(&said.unwrap_or_default());
        let is_unknown = match &message {
            Some(message) if message.to_lowercase().contains("model") => false,
            Some(message) if message.starts_with("Unexpected endpoint") => true,
            _ => matches!(
                status,
                StatusCode::NOT_FOUND
                    | StatusCode::METHOD_NOT_ALLOWED
                    | StatusCode::NOT_IMPLEMENTED
            ),
        };
        if self.dialect == Dialect::Responses && is_unknown {
            return Err(no_responses());
        }
        Err(Failure(
            kind.unwrap_or_else(|| REFUSED.to_owned()),
            message.unwrap_or_else(|| format!("{name} refused the request.")),
        ))
    }

    /// The answer as one body, sent once it is whole.
    async fn whole(mut self) -> Answer {
        let holds = Arc::clone(&self.holds);
        let (mut asked, cut) = Asked::new(&self.server, self.who, holds, &self.model);
        let patience = self.server.means.patience.answer;
        let work = async {
            let (source, response) = self.ask(&mut asked).await?;
            match read(response, WHOLE_MAX, &source, patience).await {
                Ok(body) => Ok(body),
                Err(how) => Err(self.server.broken(&self.model, how, &source).await),
            }
        };
        let done = tokio::select! {
            done = work => done,
            _ = cut => Err(Failure::new(ENDED.to_owned())),
        };
        match done {
            Ok(body) => {
                let body = match &mut self.back {
                    Some(back) => back.whole(body),
                    None => body,
                };
                answer(StatusCode::OK, body)
            }
            Err(Failure(kind, why)) => {
                let status = if kind == FAILED {
                    StatusCode::INTERNAL_SERVER_ERROR
                } else {
                    StatusCode::BAD_REQUEST
                };
                refused(status, &kind, &why)
            }
        }
    }

    /// The answer as a stream, which begins now. It ends, and what llama.cpp
    /// does for it with it, as soon as nobody reads it.
    fn stream(self) -> Answer {
        let (pieces, reader) = mpsc::channel(QUEUE);
        let runtime = self.server.means.runtime.clone();
        let holds = Arc::clone(&self.holds);
        let (asked, cut) = Asked::new(&self.server, self.who, holds, &self.model);
        runtime.spawn(self.run(asked, cut, pieces));
        let mut answer = http::Response::new(StreamBody::new(reader).boxed());
        let headers = answer.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        answer
    }

    async fn run(
        mut self,
        mut asked: Asked,
        cut: oneshot::Receiver<()>,
        pieces: mpsc::Sender<Bytes>,
    ) {
        let mut out = Out::new(pieces.clone(), self.dialect);
        let work = async {
            if let Err(Failure(kind, why)) = self.pass_on(&mut asked, &mut out).await {
                out.say(self.dialect.failure(&kind, &why)).await;
            }
        };
        tokio::select! {
            () = work => {}
            () = pieces.closed() => {}
            _ = cut => {}
        }
    }

    async fn pass_on(&mut self, asked: &mut Asked, out: &mut Out) -> Result<(), Failure> {
        let (source, mut response) = out.during(self.ask(asked)).await?;
        let mut events = Events::default();
        let mut is_over = false;
        let patience = self.server.means.patience.answer;
        let how = loop {
            let piece = match out.during(next(&mut response, &source, patience)).await {
                Ok(Some(piece)) => piece,
                Ok(None) => break Broken::Off,
                Err(how) => break how,
            };
            let events = events.take(&piece);
            // llama.cpp's own signs of life are comments, and say nothing of
            // the model.
            if events.is_empty() || events.iter().any(|event| data(event).is_some()) {
                source.moves();
            }
            for event in events {
                if matches!(source, Source::LlamaCpp(_))
                    && let Some(does) = does(&event)
                {
                    asked.does(does);
                }
                is_over |= self.dialect.is_last(&event);
                let event = match &mut self.back {
                    Some(back) => back.event(event),
                    None => event,
                };
                if !event.is_empty() {
                    out.say(event).await;
                }
            }
        };
        if is_over {
            return Ok(());
        }
        Err(self.server.broken(&self.model, how, &source).await)
    }
}

/// What a model does as it sends `event`, or `None` for a comment, which says
/// nothing.
fn does(event: &[u8]) -> Option<Does> {
    #[derive(Deserialize)]
    struct Read {
        prompt_progress: Progress,
    }
    #[derive(Deserialize)]
    struct Progress {
        total: u64,
        processed: u64,
    }
    /// The first event of a response, which comes before it is read.
    const BEGINS: [&[u8]; 2] = [b"\"response.created\"", b"\"response.in_progress\""];
    let data = data(event)?;
    let has = |words: &[u8]| data.windows(words.len()).any(|at| at == words);
    // An answer's own words come in events that are not looked into: only one
    // this short is one of these.
    if data.len() > 64 * 1024 {
        return Some(Does::Nothing);
    }
    if has(b"\"prompt_progress\"")
        && let Ok(Read { prompt_progress }) = serde_json::from_slice(data)
    {
        #[allow(clippy::cast_precision_loss)]
        let far = prompt_progress.processed as f64 / prompt_progress.total.max(1) as f64;
        return Some(Does::Reads(hundredths(far)));
    }
    if BEGINS.iter().any(|begins| has(begins)) {
        return None;
    }
    Some(Does::Nothing)
}

/// What an error says: its kind and its message, as OpenAI's API has them, or a
/// message alone.
fn said_error(body: &[u8]) -> (Option<String>, Option<String>) {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Said {
        Error { error: Told },
        Text { error: String },
        Bare(Told),
    }
    #[derive(Deserialize)]
    struct Told {
        #[serde(default)]
        message: String,
        #[serde(default, rename = "type")]
        kind: Option<String>,
    }
    match serde_json::from_slice(body) {
        Ok(Said::Error { error: told } | Said::Bare(told)) if !told.message.is_empty() => {
            (told.kind, Some(told.message))
        }
        Ok(Said::Text { error }) if !error.is_empty() => (None, Some(error)),
        _ => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_how_far_it_read_changes_nothing_else_of_a_request() {
        let body = Bytes::from_static(br#" {"model":"a","b":{"z":1,"a":2},"stream":true}"#);
        assert_eq!(
            with_progress(&body),
            &br#" {"return_progress":true,"model":"a","b":{"z":1,"a":2},"stream":true}"#[..]
        );
    }

    #[test]
    fn a_model_is_named_as_its_server_does_and_nothing_else_changes() {
        let body = Bytes::from_static(
            br#" {"b":{"model":"a","z":1.0,"a":2},  "model" : "ollama\/a","said":"\u00e9"}"#,
        );
        assert_eq!(
            with_model(&body, "org/a\"b").unwrap(),
            &br#" {"b":{"model":"a","z":1.0,"a":2},  "model" : "org/a\"b","said":"\u00e9"}"#[..]
        );
        assert_eq!(with_model(&Bytes::from_static(b"{}"), "a"), None);
    }

    #[test]
    fn an_error_is_read_however_a_server_says_it() {
        let read = |body: &str| said_error(body.as_bytes());
        let says = |kind: Option<&str>, why: &str| (kind.map(str::to_owned), Some(why.to_owned()));
        assert_eq!(
            read(r#"{"error":{"message":"No.","type":"a_kind","code":400}}"#),
            says(Some("a_kind"), "No.")
        );
        assert_eq!(read(r#"{"error":"No."}"#), says(None, "No."));
        assert_eq!(
            read(r#"{"object":"error","message":"No."}"#),
            says(None, "No.")
        );
        assert_eq!(read("404 page not found"), (None, None));
    }

    #[test]
    fn what_a_model_does_is_read_from_its_events() {
        let far = br#"data: {"choices":[],"prompt_progress":{"total":4000,"cache":0,"processed":2048,"time_ms":1}}"#;
        assert_eq!(does(far), Some(Does::Reads(51)));
        assert_eq!(does(b": life\n\n"), None);
        assert_eq!(does(b"data: {\"type\":\"response.created\"}\n\n"), None);
        let word = br#"data: {"choices":[{"delta":{"content":"\"prompt_progress\""}}]}"#;
        assert_eq!(does(word), Some(Does::Nothing));
    }

    #[tokio::test(start_paused = true)]
    async fn a_program_hears_that_it_goes_on_through_a_load_of_minutes() {
        let (pieces, mut reader) = mpsc::channel(QUEUE);
        let mut out = Out::new(pieces, Dialect::Responses);
        let load = tokio::spawn(async move {
            out.during(tokio::time::sleep(Duration::from_secs(6 * 60)))
                .await;
        });
        let mut last = tokio::time::Instant::now();
        let mut signs = 0;
        while let Some(sign) = reader.recv().await {
            assert_eq!(sign, Dialect::Responses.sign());
            assert!(last.elapsed() <= SIGN_EVERY);
            last = tokio::time::Instant::now();
            signs += 1;
        }
        load.await.expect("it is over");
        assert!(signs >= 71, "{signs}");
    }

    #[test]
    fn the_last_event_of_an_answer_is_known() {
        let (chat, responses) = (Dialect::Chat, Dialect::Responses);
        assert!(chat.is_last(b"data: [DONE]\n\n"));
        assert!(!chat.is_last(b"data: {\"choices\":[]}\n\n"));
        assert!(chat.is_last(&chat.failure(FAILED, "It stopped.")));
        assert!(responses.is_last(b"data: {\"type\":\"response.completed\"}\n\n"));
        assert!(!responses.is_last(&responses.sign()));
        assert!(responses.is_last(&responses.failure(FAILED, "It stopped.")));
    }

    #[test]
    fn codex_is_told_of_a_failure_so_that_it_does_not_try_again() {
        let said = |kind: &str| {
            let event = Dialect::Responses.failure(kind, "Why.");
            let data: serde_json::Value = serde_json::from_slice(data(&event).unwrap()).unwrap();
            data["response"]["error"].clone()
        };
        assert_eq!(
            said(FAILED),
            json!({ "code": "invalid_prompt", "message": "Why." })
        );
        assert_eq!(said(TOO_LONG)["code"], "context_length_exceeded");
    }
}
