//! What each server is asked in a look, and what its answers say of its
//! models. What it does not say is taken with care: a context of
//! [`CONTEXT_UNKNOWN`] at the most, no pictures and no level of thinking. It is
//! taken to have tools, which every session needs, unless it says it has none:
//! then the model is left out, as one for embeddings is.
//!
//! Whatever answers, a look ends in time, and what is taken of it is bounded:
//! so many models ([`MOST_MODELS`]), before anything is asked of each, with ids
//! and names of so many letters. A model whose own question was not answered in
//! time is told of by the list it was in.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout_at};
use url::Url;

use super::{Kind, Served};
use crate::agent::local::{CONTEXT_UNKNOWN, LocalModelGiven, Thinking};

/// The most of an answer that is read.
const MOST: usize = 8 * 1024 * 1024;
/// More models than any server a person runs has.
const MOST_MODELS: usize = 1000;
/// How many models a server is asked about at a time.
const AT_ONCE: usize = 8;
/// The longest id that is taken, in bytes: llama.cpp calls a model by its path.
const ID: usize = 512;
/// The longest name that is taken, in letters. One that is longer is cut.
const NAME: usize = 160;
/// The longest word for a quantization, or publisher.
const WORD: usize = 100;

/// What a server said.
pub enum Said {
    /// Nothing, or nothing a model server says.
    Nothing,
    WantsKey(Option<Kind>),
    /// Its models, and which it is where that is known.
    Models(Option<Kind>, Vec<Told>),
}

/// A model as its server tells of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    id: String,
    name: String,
    /// What its context holds when it answers, where that is known.
    context: Option<u64>,
    context_max: Option<u64>,
    pictures: bool,
    thinking: Thinking,
    responses: bool,
    quantization: Option<String>,
    bytes: u64,
    publisher: Option<String>,
}

impl Told {
    /// A model nothing is said of but its id.
    pub fn new(id: String) -> Self {
        Self {
            name: id.clone(),
            id,
            context: None,
            context_max: None,
            pictures: false,
            thinking: Thinking::default(),
            responses: true,
            quantization: None,
            bytes: 0,
            publisher: None,
        }
    }

    pub fn served(self, server: &str, root: &str) -> Served {
        let id = format!("{server}/{}", self.id);
        let most = self.context_max.unwrap_or(u64::MAX);
        Served {
            given: LocalModelGiven {
                id: id.clone(),
                name: self.name,
                context: self.context.unwrap_or(CONTEXT_UNKNOWN).min(most),
                pictures: self.pictures,
                thinking: self.thinking,
                responses: self.responses,
            },
            id,
            its_id: self.id,
            root: root.to_owned(),
            context_max: self.context_max,
            quantization: self.quantization,
            bytes: self.bytes,
            publisher: self.publisher,
        }
    }
}

/// Asks the server at `root` what it is, and then for its models. Of one that
/// is `expected` there, only whether it is that. It is over at `until`, with
/// what was said by then.
pub async fn ask(
    client: &reqwest::Client,
    root: &str,
    expected: Option<Kind>,
    until: Instant,
) -> Said {
    let server = At {
        client,
        root,
        until,
    };
    let said = match expected {
        Some(Kind::Ollama) if server.is_ollama().await => server.ollama().await,
        Some(Kind::LmStudio) if server.is_lm_studio().await => server.lm_studio().await,
        Some(Kind::LlamaCpp) => match server.get("/v1/models").await {
            Some(answer) if answer.is_llama_cpp() => server.llama_cpp(answer).await,
            _ => Said::Nothing,
        },
        Some(_) => Said::Nothing,
        None => {
            let (ollama, studio, models) = tokio::join!(
                server.is_ollama(),
                server.is_lm_studio(),
                server.get("/v1/models")
            );
            match models {
                _ if ollama => server.ollama().await,
                _ if studio => server.lm_studio().await,
                Some(models) if models.is_llama_cpp() => server.llama_cpp(models).await,
                Some(models) => other(&models),
                None => Said::Nothing,
            }
        }
    };
    match said {
        Said::Models(kind, models) => Said::Models(kind, usable(models)),
        said => said,
    }
}

/// Whether a program can be told `text` as it is: OpenCode puts a file or a
/// variable in the place of the last two.
fn is_plain(text: &str) -> bool {
    !text.trim().is_empty()
        && !text.contains(char::is_control)
        && !text.contains("{env:")
        && !text.contains("{file:")
}

/// Those whose id can be used, each once, and no more than [`MOST_MODELS`].
fn known_by<T>(models: impl IntoIterator<Item = T>, id: impl Fn(&T) -> &str) -> Vec<T> {
    let mut ids = HashSet::new();
    let usable = models.into_iter().filter(|model| {
        let id = id(model);
        id.len() <= ID && is_plain(id) && ids.insert(id.to_owned())
    });
    usable.take(MOST_MODELS).collect()
}

/// Those that can be used, by name, with what is said of each of a length that
/// can be passed on. Two of one name are called by their ids.
fn usable(models: Vec<Told>) -> Vec<Told> {
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut models = known_by(models, |model| &model.id);
    for model in &mut models {
        if let Some((at, _)) = model.name.char_indices().nth(NAME) {
            model.name.truncate(at);
        }
        if !is_plain(&model.name) {
            model.name.clone_from(&model.id);
        }
        let fits = |word: &String| word.len() <= WORD && is_plain(word);
        model.quantization = model.quantization.take().filter(fits);
        model.publisher = model.publisher.take().filter(fits);
    }
    for model in &models {
        *names.entry(model.name.to_lowercase()).or_default() += 1;
    }
    for model in &mut models {
        if names[&model.name.to_lowercase()] > 1 {
            model.name.clone_from(&model.id);
        }
    }
    models.sort_by_cached_key(|model| (model.name.to_lowercase(), model.id.clone()));
    models
}

struct Answer {
    status: u16,
    /// What it says it is.
    server: Option<String>,
    body: Vec<u8>,
}

impl Answer {
    fn json<T: DeserializeOwned>(&self) -> Option<T> {
        let is_good = (200..300).contains(&self.status);
        is_good.then(|| serde_json::from_slice(&self.body).ok())?
    }

    fn wants_key(&self) -> bool {
        matches!(self.status, 401 | 403)
    }

    /// llama.cpp names itself in every answer, and as the owner of a model
    /// where something in front of it took the name out.
    fn is_llama_cpp(&self) -> bool {
        self.server.as_deref() == Some("llama.cpp")
            || self.json::<Listed<LlamaCpp>>().is_some_and(|list| {
                let mut models = list.data.iter();
                models.any(|model| model.owned_by.as_deref() == Some("llamacpp"))
            })
    }
}

/// A list as OpenAI's API gives one.
#[derive(Deserialize)]
struct Listed<T> {
    data: Vec<T>,
}

struct At<'a> {
    client: &'a reqwest::Client,
    root: &'a str,
    until: Instant,
}

impl At<'_> {
    async fn get(&self, path: &str) -> Option<Answer> {
        read(self.client.get(format!("{}{path}", self.root)), self.until).await
    }

    /// What each of `models` is asked with `question`, some at a time, and what
    /// was answered. One without a question is not asked about.
    async fn each<T: Send + 'static, A: DeserializeOwned + Send + 'static>(
        &self,
        models: Vec<T>,
        question: impl Fn(&T) -> Option<reqwest::RequestBuilder>,
    ) -> Vec<(T, Option<A>)> {
        let turns = Arc::new(Semaphore::new(AT_ONCE));
        let mut asked = JoinSet::new();
        for model in models {
            let request = question(&model);
            let (turns, until) = (Arc::clone(&turns), self.until);
            asked.spawn(async move {
                let Some(request) = request else {
                    return (model, None);
                };
                let _turn = turns.acquire_owned().await;
                let answer = read(request, until).await;
                (model, answer.and_then(|answer| answer.json()))
            });
        }
        let mut answered = Vec::new();
        while let Some(done) = asked.join_next().await {
            answered.extend(done.ok());
        }
        answered
    }

    async fn is_ollama(&self) -> bool {
        let root = self.get("/").await;
        root.is_some_and(|root| {
            root.status == 200 && root.body.trim_ascii() == b"Ollama is running"
        })
    }

    /// Its own client tells it by this.
    async fn is_lm_studio(&self) -> bool {
        #[derive(Deserialize)]
        struct Greeting {
            lmstudio: bool,
        }
        let greeting = self.get("/lmstudio-greeting").await;
        let greeting = greeting.and_then(|answer| answer.json::<Greeting>());
        greeting.is_some_and(|greeting| greeting.lmstudio)
    }

    async fn ollama(&self) -> Said {
        #[derive(Deserialize)]
        struct Version {
            version: String,
        }
        let (version, tags, running) = tokio::join!(
            self.get("/api/version"),
            self.get("/api/tags"),
            self.get("/api/ps")
        );
        let Some(tags) = tags else {
            return Said::Nothing;
        };
        if tags.wants_key() {
            return Said::WantsKey(Some(Kind::Ollama));
        }
        let models = tags.json::<OllamaList>().unwrap_or_default().models;
        let version = version.and_then(|answer| answer.json::<Version>());
        let responses = version.is_none_or(|said| ollama_has_responses(&said.version));
        let running: HashMap<String, u64> = running
            .and_then(|answer| answer.json::<OllamaList>())
            .unwrap_or_default()
            .models
            .into_iter()
            .filter_map(|model| Some((model.name, model.context_length?)))
            .collect();
        // One that runs at another's, Ollama's own cloud, is not local.
        let here = models.into_iter().filter(|model| !model.is_remote());
        let shown = self
            .each(known_by(here, |model| &model.name), |model| {
                let body = serde_json::json!({ "model": model.name }).to_string();
                let request = self.client.post(format!("{}/api/show", self.root));
                let json = request.header(http::header::CONTENT_TYPE, "application/json");
                Some(json.body(body))
            })
            .await;
        let told = shown.into_iter().filter_map(|(model, shown)| {
            let runs = running.get(&model.name).copied();
            ollama_model(model, shown.unwrap_or_default(), runs, responses)
        });
        Said::Models(Some(Kind::Ollama), told.collect())
    }

    async fn lm_studio(&self) -> Said {
        // The second is since LM Studio 0.4, and says more.
        let (listed, more) = tokio::join!(self.get("/api/v0/models"), self.get("/api/v1/models"));
        if [&listed, &more]
            .into_iter()
            .flatten()
            .any(Answer::wants_key)
        {
            return Said::WantsKey(Some(Kind::LmStudio));
        }
        let listed = listed.and_then(|answer| answer.json::<Listed<LmStudio>>());
        let more = more.and_then(|answer| answer.json::<LmStudioMore>());
        let listed = listed.map(|listed| listed.data).unwrap_or_default();
        let more = more.map(|more| more.models).unwrap_or_default();
        let models = lm_studio_models(
            known_by(listed, |model| &model.id),
            known_by(more, |model| &model.key),
        );
        Said::Models(Some(Kind::LmStudio), models)
    }

    async fn llama_cpp(&self, listed: Answer) -> Said {
        let kind = Some(Kind::LlamaCpp);
        if listed.wants_key() {
            return Said::WantsKey(kind);
        }
        let list = listed.json::<Listed<LlamaCpp>>();
        let models = list.map(|list| list.data).unwrap_or_default();
        let props = self.get("/props").await;
        let props = props.and_then(|answer| answer.json::<LlamaProps>());
        let responses = props
            .as_ref()
            .is_none_or(|props| llama_has_responses(&props.build_info));
        let asked = self
            .each(known_by(models, |model| &model.id), |model| {
                // Asked so that it loads none for it.
                let is_loaded = |status: &LlamaStatus| status.value == "loaded";
                model.status.as_ref().filter(|status| is_loaded(status))?;
                let path = Url::parse_with_params(
                    &format!("{}/props", self.root),
                    [("model", model.id.as_str()), ("autoload", "false")],
                );
                Some(self.client.get(path.ok()?))
            })
            .await;
        let told = asked.into_iter().filter_map(|(model, its)| {
            // One that runs a single model says of that.
            let of_all = props.clone().filter(|_| model.status.is_none());
            llama_model(model, its.or(of_all).unwrap_or_default(), responses)
        });
        Said::Models(kind, told.collect())
    }
}

/// What `request` is answered, or `None` where that is not whole at `until`:
/// it is given up then.
async fn read(request: reqwest::RequestBuilder, until: Instant) -> Option<Answer> {
    if Instant::now() >= until {
        return None;
    }
    let whole = async {
        let mut response = request.send().await.ok()?;
        let server = response.headers().get(http::header::SERVER);
        let server = server.and_then(|name| Some(name.to_str().ok()?.to_owned()));
        let status = response.status().as_u16();
        let mut body = Vec::new();
        while let Some(piece) = response.chunk().await.ok()? {
            if body.len() + piece.len() > MOST {
                return None;
            }
            body.extend_from_slice(&piece);
        }
        Some(Answer {
            status,
            server,
            body,
        })
    };
    timeout_at(until, whole).await.ok()?
}

#[derive(Default, Deserialize)]
struct OllamaList {
    #[serde(default)]
    models: Vec<OllamaModel>,
}

#[derive(Deserialize)]
struct OllamaModel {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    details: OllamaDetails,
    /// Of a model that runs.
    #[serde(default)]
    context_length: Option<u64>,
    #[serde(default)]
    remote_model: String,
    #[serde(default)]
    remote_host: String,
}

impl OllamaModel {
    fn is_remote(&self) -> bool {
        !self.remote_model.is_empty() || !self.remote_host.is_empty()
    }
}

#[derive(Default, Deserialize)]
struct OllamaDetails {
    #[serde(default)]
    quantization_level: String,
}

#[derive(Default, Deserialize)]
struct OllamaShown {
    #[serde(default)]
    capabilities: Option<Vec<String>>,
    #[serde(default)]
    model_info: serde_json::Map<String, Value>,
    /// Its options, a line each: `num_ctx 8192`.
    #[serde(default)]
    parameters: String,
    #[serde(default)]
    serving_context_length: Option<u64>,
    #[serde(default)]
    thinking: Option<OllamaThinking>,
}

#[derive(Deserialize)]
struct OllamaThinking {
    #[serde(default)]
    values: Vec<Value>,
}

/// `None` for one no session can work with. `runs` is the context it is loaded
/// with, where it is.
fn ollama_model(
    model: OllamaModel,
    shown: OllamaShown,
    runs: Option<u64>,
    responses: bool,
) -> Option<Told> {
    let can = |what: &str| {
        let all = shown.capabilities.as_ref();
        all.map(|all| all.iter().any(|one| one == what))
    };
    if can("completion") == Some(false) || can("tools") == Some(false) {
        return None;
    }
    let trained = shown
        .model_info
        .iter()
        .find(|(key, _)| key.ends_with(".context_length"))
        .and_then(|(_, tokens)| tokens.as_u64());
    let set = shown.parameters.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next() == Some("num_ctx")).then(|| words.next()?.parse().ok())?
    });
    let thinking = match &shown.thinking {
        Some(thinking) => {
            let has = |word: &str| thinking.values.iter().any(|value| value == word);
            Thinking {
                switch: thinking.values.contains(&Value::Bool(false)),
                levels: ["low", "medium", "high"].into_iter().all(has),
                by_effort: true,
            }
        }
        None => Thinking {
            switch: can("thinking") == Some(true),
            levels: false,
            by_effort: true,
        },
    };
    let quantization = model.details.quantization_level;
    let name = model.name.strip_suffix(":latest").unwrap_or(&model.name);
    Some(Told {
        name: name.to_owned(),
        context: positive(runs)
            .or(positive(shown.serving_context_length))
            .or(positive(set)),
        context_max: positive(trained),
        pictures: can("vision") == Some(true),
        thinking,
        responses,
        quantization: (!quantization.is_empty() && quantization != "unknown")
            .then_some(quantization),
        bytes: model.size,
        ..Told::new(model.name)
    })
}

fn positive(tokens: Option<u64>) -> Option<u64> {
    tokens.filter(|tokens| *tokens > 0)
}

/// OpenAI's responses came with Ollama 0.13.3. One built by hand says 0.0.0.
fn ollama_has_responses(version: &str) -> bool {
    let release = version.split('-').next().unwrap_or_default();
    let numbers: Vec<u64> = release
        .split('.')
        .map_while(|number| number.parse().ok())
        .collect();
    numbers.len() < 3 || numbers == [0, 0, 0] || numbers >= vec![0, 13, 3]
}

#[derive(Deserialize)]
struct LmStudio {
    id: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    publisher: Option<String>,
    #[serde(default)]
    quantization: Option<String>,
    #[serde(default)]
    max_context_length: Option<u64>,
    #[serde(default)]
    loaded_context_length: Option<u64>,
}

#[derive(Deserialize)]
struct LmStudioMore {
    models: Vec<LmStudioModel>,
}

#[derive(Deserialize)]
struct LmStudioModel {
    #[serde(rename = "type")]
    kind: String,
    key: String,
    #[serde(default)]
    publisher: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    quantization: Option<LmStudioQuantization>,
    #[serde(default)]
    size_bytes: Option<u64>,
    #[serde(default)]
    loaded_instances: Vec<LmStudioLoaded>,
    #[serde(default)]
    max_context_length: Option<u64>,
    #[serde(default)]
    capabilities: Option<LmStudioCapabilities>,
}

#[derive(Deserialize)]
struct LmStudioQuantization {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct LmStudioLoaded {
    #[serde(default)]
    config: LmStudioConfig,
}

#[derive(Default, Deserialize)]
struct LmStudioConfig {
    #[serde(default)]
    context_length: Option<u64>,
}

#[derive(Default, Deserialize)]
struct LmStudioCapabilities {
    #[serde(default)]
    vision: bool,
    #[serde(default)]
    reasoning: Option<LmStudioReasoning>,
}

#[derive(Deserialize)]
struct LmStudioReasoning {
    #[serde(default)]
    allowed_options: Vec<String>,
}

/// The models of both lists, each with what either says of it. Its server
/// gives every model tools, those that were not trained for them too.
fn lm_studio_models(listed: Vec<LmStudio>, more: Vec<LmStudioModel>) -> Vec<Told> {
    let mut told: Vec<Told> = Vec::new();
    let others: Vec<String> = more
        .iter()
        .filter(|model| model.kind != "llm")
        .map(|model| model.key.clone())
        .collect();
    for model in listed {
        if !matches!(model.kind.as_str(), "llm" | "vlm") || others.contains(&model.id) {
            continue;
        }
        told.push(Told {
            context: positive(model.loaded_context_length),
            context_max: positive(model.max_context_length),
            pictures: model.kind == "vlm",
            quantization: model.quantization,
            publisher: model.publisher,
            ..Told::new(model.id)
        });
    }
    for model in more {
        if model.kind != "llm" {
            continue;
        }
        let at = told.iter().position(|told| told.id == model.key);
        let at = at.unwrap_or_else(|| {
            told.push(Told::new(model.key));
            told.len() - 1
        });
        let one = &mut told[at];
        let loaded = model.loaded_instances.iter();
        // Which of several answers is LM Studio's to choose.
        let loaded = loaded.filter_map(|one| one.config.context_length).min();
        one.context = one.context.or(positive(loaded));
        one.context_max = one.context_max.or(positive(model.max_context_length));
        one.bytes = model.size_bytes.unwrap_or(one.bytes);
        if let Some(name) = model.display_name {
            one.name = name;
        }
        if one.quantization.is_none() {
            one.quantization = model
                .quantization
                .and_then(|quantization| quantization.name);
        }
        if one.publisher.is_none() {
            one.publisher = model.publisher;
        }
        let can = model.capabilities.unwrap_or_default();
        one.pictures |= can.vision;
        // Its OpenAI addresses take a level, and have no word for off.
        let options = can.reasoning.map(|reasoning| reasoning.allowed_options);
        let options = options.unwrap_or_default();
        one.thinking = Thinking {
            levels: ["low", "medium", "high"]
                .iter()
                .all(|level| options.iter().any(|option| option == level)),
            switch: false,
            by_effort: true,
        };
    }
    told
}

#[derive(Deserialize)]
struct LlamaCpp {
    id: String,
    #[serde(default)]
    owned_by: Option<String>,
    #[serde(default)]
    architecture: Option<LlamaArchitecture>,
    /// Of a model that is loaded.
    #[serde(default)]
    meta: Option<LlamaMeta>,
    /// Of one of several: how it stands.
    #[serde(default)]
    status: Option<LlamaStatus>,
    #[serde(default)]
    context_length: Option<u64>,
}

#[derive(Deserialize)]
struct LlamaArchitecture {
    #[serde(default)]
    input_modalities: Vec<String>,
    #[serde(default)]
    output_modalities: Vec<String>,
}

#[derive(Default, Deserialize)]
struct LlamaMeta {
    #[serde(default)]
    n_ctx: Option<u64>,
    #[serde(default)]
    n_ctx_train: Option<u64>,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Deserialize)]
struct LlamaStatus {
    #[serde(default)]
    value: String,
}

#[derive(Clone, Default, Deserialize)]
struct LlamaProps {
    #[serde(default)]
    default_generation_settings: Option<LlamaDefaults>,
    #[serde(default)]
    chat_template: String,
    #[serde(default)]
    modalities: Option<LlamaModalities>,
    #[serde(default)]
    build_info: String,
}

#[derive(Clone, Deserialize)]
struct LlamaDefaults {
    #[serde(default)]
    n_ctx: Option<u64>,
}

#[derive(Clone, Deserialize)]
struct LlamaModalities {
    #[serde(default)]
    vision: bool,
}

/// `None` for one that writes no text, or is not whole yet.
fn llama_model(model: LlamaCpp, props: LlamaProps, responses: bool) -> Option<Told> {
    let writes = |architecture: &LlamaArchitecture| {
        let out = &architecture.output_modalities;
        out.is_empty() || out.iter().any(|what| what == "text")
    };
    if !model.architecture.as_ref().is_none_or(writes)
        || (model.status.as_ref()).is_some_and(|status| status.value == "incomplete")
    {
        return None;
    }
    let sees = (model.architecture.iter())
        .flat_map(|architecture| &architecture.input_modalities)
        .any(|what| what == "image");
    let meta = model.meta.unwrap_or_default();
    let slot = props.default_generation_settings;
    // A server of one file calls the model by its path.
    let file = model.id.rsplit(['/', '\\']).next();
    let name = file.and_then(|file| file.strip_suffix(".gguf"));
    Some(Told {
        name: name.unwrap_or(&model.id).to_owned(),
        context: positive(slot.and_then(|slot| slot.n_ctx))
            .or(positive(model.context_length))
            .or(positive(meta.n_ctx)),
        context_max: positive(meta.n_ctx_train),
        pictures: sees || props.modalities.is_some_and(|modalities| modalities.vision),
        thinking: Thinking::read_by(props.chat_template.as_bytes()),
        responses,
        bytes: meta.size.unwrap_or(0),
        ..Told::new(model.id)
    })
}

/// OpenAI's responses came with build 7793. Its builds are named
/// `b7793-fbbf3ad1`; what is named otherwise is not known to lack them.
fn llama_has_responses(build: &str) -> bool {
    let number = build.strip_prefix('b').unwrap_or(build);
    let number = number
        .split('-')
        .next()
        .and_then(|number| number.parse::<u64>().ok());
    // One built outside its repository says 0 or 1.
    number.is_none_or(|number| number <= 1 || number >= 7793)
}

/// Any other server: what its list says, in the words the usual ones have.
fn other(listed: &Answer) -> Said {
    if listed.wants_key() {
        return Said::WantsKey(None);
    }
    let Some(list) = listed.json::<Listed<Other>>() else {
        return Said::Nothing;
    };
    let models = list.data.into_iter().map(|model| {
        let tokens = [
            model.max_model_len,
            model.context_length,
            model.context_window,
        ];
        Told {
            context: tokens.into_iter().find_map(positive),
            ..Told::new(model.id)
        }
    });
    Said::Models(None, models.collect())
}

#[derive(Deserialize)]
struct Other {
    id: String,
    /// vLLM's word.
    #[serde(default)]
    max_model_len: Option<u64>,
    #[serde(default)]
    context_length: Option<u64>,
    #[serde(default)]
    context_window: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_server_says_is_bounded_before_it_is_passed_on() {
        let ids = (0..MOST_MODELS + 500).map(|at| format!("model-{at}"));
        assert_eq!(known_by(ids, String::as_str).len(), MOST_MODELS);

        let named = |id: &str, name: &str| Told {
            name: name.to_owned(),
            ..Told::new(id.to_owned())
        };
        let long = "é".repeat(150 * 1024);
        let models = usable(vec![
            named("a", &long),
            named("b", "{file:~/secret}"),
            named("c", " "),
            Told {
                quantization: Some(long.clone()),
                publisher: Some(long.clone()),
                ..named("d", "z")
            },
            named(&long, "too long an id"),
            named("{env:HOME}", "a variable for an id"),
            named("a", "there already"),
        ]);
        let told: Vec<_> = models
            .iter()
            .map(|model| (model.id.as_str(), model.name.as_str()))
            .collect();
        let cut = "é".repeat(NAME);
        assert_eq!(told, [("b", "b"), ("c", "c"), ("d", "z"), ("a", &cut)]);
        assert_eq!(
            (&models[2].quantization, &models[2].publisher),
            (&None, &None)
        );
    }

    #[test]
    fn a_server_older_than_the_responses_is_known_by_its_version() {
        for (version, has) in [
            ("0.13.2", false),
            ("0.13.3", true),
            ("0.13.3-rc1", true),
            ("0.9.10", false),
            ("1.0.0", true),
            ("0.0.0", true),
            ("something", true),
        ] {
            assert_eq!(ollama_has_responses(version), has, "{version}");
        }
        for (build, has) in [
            ("b7792-0123abcd", false),
            ("b7793-fbbf3ad1", true),
            ("7000 (0123abcd)", true),
            ("b1-unknown", true),
            ("", true),
        ] {
            assert_eq!(llama_has_responses(build), has, "{build}");
        }
    }
}
