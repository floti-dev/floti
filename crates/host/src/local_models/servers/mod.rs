//! The model servers the user already runs, used as they are: Ollama, LM
//! Studio, llama.cpp's own server (the Llama app runs that one), and any other
//! at an address the user added that speaks OpenAI's chat completions.
//!
//! **They are only asked.** Nothing here starts or stops a server, or loads,
//! unloads or sets anything on one: what is asked is which models it has and
//! what it says of them ([`answers`]), and a session's own request goes to the
//! model it names.
//!
//! **Where is asked.** By itself, only this computer at the three usual ports
//! ([`usual`]), each for the one server that is usual there, and told by an
//! answer only that one gives: whatever else listens is asked nothing more.
//! Any other address is one the user added. All are asked at once, each for a
//! short time ([`WITHIN`]), with each look for models and never on a clock.
//! No key is sent, as none is kept.
//!
//! **A model's id** is `<server>/<its id there>`: the server's word where it
//! runs at its usual port of this computer, else its host and port. It is the
//! same after a restart, and never a file's, which has no `/`.

mod answers;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use floti_protocol::channels::local_models::{LocalModelServer, LocalModelServerStanding};
use tokio::task::JoinSet;
use url::{Host, Url};

use self::answers::{Said, ask};
use super::{Model, Source};
use crate::agent::local::LocalModelGiven;
use crate::platform::folders::UserEnv;
use crate::workspace::settings::plain_address;

/// How long a server may take to answer one question of a look.
const WITHIN: Duration = Duration::from_secs(3);

/// Names other ports to look at than the usual ones, `ollama=11500` and so on
/// with commas between, or `none`: for a run in development, and a test, that
/// must not meet the user's own servers.
pub const PORTS_VAR: &str = "FLOTI_MODEL_SERVER_PORTS";

/// The programs that are known by what they answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ollama,
    LmStudio,
    LlamaCpp,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Ollama, Self::LmStudio, Self::LlamaCpp];

    fn name(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
            Self::LlamaCpp => "llama.cpp",
        }
    }

    /// What its models' ids begin with.
    fn word(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::LmStudio => "lm-studio",
            Self::LlamaCpp => "llama.cpp",
        }
    }
}

/// A port of this computer one kind of server usually listens at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usual {
    pub kind: Kind,
    pub port: u16,
}

impl Usual {
    fn address(self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

/// The ports each maker's server takes unless it is told another.
pub fn usual() -> Vec<Usual> {
    let port = |kind| match kind {
        Kind::Ollama => 11434,
        Kind::LmStudio => 1234,
        Kind::LlamaCpp => 8080,
    };
    Kind::ALL
        .map(|kind| Usual {
            kind,
            port: port(kind),
        })
        .into()
}

/// The ports [`PORTS_VAR`] names, else the usual ones.
pub fn from_env(env: &UserEnv) -> Vec<Usual> {
    let Some(given) = env.var(PORTS_VAR) else {
        return usual();
    };
    let given = given.to_string_lossy();
    let named = given.split(',').filter_map(|one| {
        let (word, port) = one.trim().split_once('=')?;
        let kind = Kind::ALL.into_iter().find(|kind| kind.word() == word)?;
        let port = port.parse().ok()?;
        Some(Usual { kind, port })
    });
    named.collect()
}

/// A server as it answered the last look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelServer {
    pub name: String,
    /// As the user wrote it, for one they added.
    pub address: String,
    pub own: bool,
    pub standing: LocalModelServerStanding,
    pub models: Vec<Served>,
    kind: Option<Kind>,
    /// Its host and port, and its path where it has one.
    place: String,
    /// On this computer.
    here: bool,
}

/// A model a server runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    /// As a launch and a request to Floti name it: `given` has the same.
    pub id: String,
    /// As the server names it.
    pub its_id: String,
    /// Where requests go: the server's address without `/v1`.
    pub root: String,
    pub given: LocalModelGiven,
    pub context_max: Option<u64>,
    pub quantization: Option<String>,
    /// 0 where the server does not say.
    pub bytes: u64,
    /// Whose folder LM Studio has it in.
    publisher: Option<String>,
}

impl ModelServer {
    /// As clients are told of it.
    pub fn told(&self) -> LocalModelServer {
        LocalModelServer {
            name: self.name.clone(),
            address: self.address.clone(),
            own: self.own,
            models: self.models.len().try_into().unwrap_or(u32::MAX),
            standing: self.standing,
        }
    }
}

/// Whether `id` is of a server's model, and not of a file's.
pub fn is_served(id: &str) -> bool {
    id.contains('/')
}

/// Where a server is, read from its address.
#[derive(Debug, Clone)]
struct Place {
    root: String,
    place: String,
    here: bool,
    port: Option<u16>,
}

impl Place {
    /// `None` for what is no address, which the settings do not take.
    fn of(address: &str) -> Option<Self> {
        let url = Url::parse(address).ok()?;
        let host = url.host()?;
        let here = match &host {
            Host::Domain(name) => name.eq_ignore_ascii_case("localhost"),
            Host::Ipv4(ip) => ip.is_loopback(),
            Host::Ipv6(ip) => ip.is_loopback(),
        };
        let port = url
            .port()
            .map_or_else(String::new, |port| format!(":{port}"));
        let path = url.path().trim_end_matches('/');
        let path = path.strip_suffix("/v1").unwrap_or(path);
        let place = format!("{host}{port}{path}");
        Some(Self {
            root: format!("{}://{place}", url.scheme()),
            place,
            here,
            port: url.port_or_known_default(),
        })
    }
}

/// Asks the servers at the `usual` ports and those at the addresses the user
/// added, `own`, all at once. `ours` is the port Floti's own llama.cpp listens
/// at: that is none of the user's. `before` is what the last look found, for
/// the name of one that does not answer now.
pub async fn look(
    client: &reqwest::Client,
    usual: &[Usual],
    own: &[String],
    ours: Option<u16>,
    before: &[ModelServer],
) -> Vec<ModelServer> {
    let added: Vec<(String, Place)> = own
        .iter()
        .filter_map(|address| Some((address.clone(), Place::of(address)?)))
        .collect();
    let is_added =
        |port: u16| (added.iter()).any(|(_, place)| place.here && place.port == Some(port));
    let found = usual
        .iter()
        .filter(|usual| Some(usual.port) != ours && !is_added(usual.port))
        .filter_map(|usual| {
            let address = usual.address();
            let place = Place::of(&address)?;
            Some((address, place, Some(usual.kind)))
        });
    let theirs = (added.iter())
        .map(|(address, place)| (address.clone(), place.clone(), None))
        .filter(|(_, place, _)| !(place.here && place.port == ours && ours.is_some()));
    let mut asked = JoinSet::new();
    for (at, (address, place, expected)) in found.chain(theirs).enumerate() {
        let client = client.clone();
        asked.spawn(async move {
            let said = ask(&client, &place.root, expected).await;
            (at, address, place, expected, said)
        });
    }
    let mut answered = Vec::new();
    while let Some(done) = asked.join_next().await {
        answered.extend(done.ok());
    }
    answered.sort_unstable_by_key(|(at, ..)| *at);
    let mut servers: Vec<ModelServer> = answered
        .into_iter()
        .filter_map(|(_, address, place, expected, said)| {
            let own = expected.is_none();
            if !own && matches!(said, Said::Nothing) {
                return None;
            }
            Some(server(address, place, own, said, usual, before))
        })
        .collect();
    tell_apart(&mut servers);
    servers
}

fn server(
    address: String,
    place: Place,
    own: bool,
    said: Said,
    usual: &[Usual],
    before: &[ModelServer],
) -> ModelServer {
    let (kind, standing, models) = match said {
        Said::Nothing => {
            let had = before.iter().find(|had| had.place == place.place);
            let kind = had.and_then(|had| had.kind);
            (kind, LocalModelServerStanding::Silent, Vec::new())
        }
        Said::WantsKey(kind) => (kind, LocalModelServerStanding::WantsKey, Vec::new()),
        Said::Models(kind, models) => (kind, LocalModelServerStanding::Answers, models),
    };
    let is_usual = |kind: Kind| {
        let mut all = usual.iter();
        place.here && all.any(|usual| usual.kind == kind && Some(usual.port) == place.port)
    };
    let before_id = match kind {
        Some(kind) if is_usual(kind) => kind.word(),
        _ => &place.place,
    };
    let models = models
        .into_iter()
        .map(|model| model.served(before_id, &place.root))
        .collect();
    ModelServer {
        name: kind.map_or_else(|| place.place.clone(), |kind| kind.name().to_owned()),
        address,
        own,
        standing,
        models,
        kind,
        place: place.place,
        here: place.here,
    }
}

/// Has servers of one name say where they are, but for the one found by
/// itself.
fn tell_apart(servers: &mut [ModelServer]) {
    let mut count: HashMap<String, usize> = HashMap::new();
    for server in servers.iter() {
        *count.entry(server.name.clone()).or_default() += 1;
    }
    for server in servers.iter_mut() {
        if server.own && server.kind.is_some() && count[&server.name] > 1 {
            server.name = format!("{} {}", server.name, server.place);
        }
    }
}

/// The servers that stay as `own` becomes what the user added: what was taken
/// away is gone at once, and not only once the next look is done.
pub fn keep_added(servers: &mut Vec<ModelServer>, own: &[String]) {
    let own: HashSet<String> = own.iter().map(|address| plain_address(address)).collect();
    servers.retain(|server| !server.own || own.contains(&plain_address(&server.address)));
}

/// The name of the server model `id` is of, as far as it is known.
fn server_of<'a>(servers: &'a [ModelServer], id: &str) -> Result<&'a ModelServer, String> {
    let is_of = |word: &str| {
        id.strip_prefix(word)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    if let Some(server) = servers.iter().find(|server| is_of(&server.place)) {
        return Ok(server);
    }
    if let Some(kind) = Kind::ALL.into_iter().find(|kind| is_of(kind.word())) {
        let mut all = servers.iter();
        // Another of its kind can be anywhere: this is the one of this computer.
        let here = all.find(|server| {
            let of_it = |model: &Served| model.id.starts_with(&format!("{}/", kind.word()));
            server.kind == Some(kind)
                && server.here
                && (server.models.is_empty() || server.models.iter().any(of_it))
        });
        return here.ok_or_else(|| format!("{} does not answer.", kind.name()));
    }
    let place = id.split('/').next().unwrap_or(id);
    let shown: String = place.chars().take(100).collect();
    Err(format!("There is no server {shown} in Floti's settings."))
}

/// What the server of model `id` is called.
pub fn name_of_server(servers: &[ModelServer], id: &str) -> String {
    server_of(servers, id).map_or_else(|_| "A server".to_owned(), |server| server.name.clone())
}

/// Why model `id`, which is a server's and in none of `servers`, cannot be
/// used: a sentence that names the server.
pub fn why_gone(servers: &[ModelServer], id: &str) -> String {
    let server = match server_of(servers, id) {
        Ok(server) => server,
        Err(why) => return why,
    };
    let name = &server.name;
    match server.standing {
        LocalModelServerStanding::Silent => silent(name),
        LocalModelServerStanding::WantsKey => wants_key(name),
        LocalModelServerStanding::Answers => {
            let its = [server.place.as_str()]
                .into_iter()
                .chain(Kind::ALL.map(Kind::word))
                .find_map(|word| id.strip_prefix(word)?.strip_prefix('/'));
            let its: String = its.unwrap_or(id).chars().take(200).collect();
            format!("{name} has no model {its} that Floti can use.")
        }
    }
}

pub fn silent(name: &str) -> String {
    format!("{name} does not answer.")
}

pub fn wants_key(name: &str) -> String {
    format!("{name} wants a key, so Floti can't use it.")
}

/// Why a program that speaks only OpenAI's responses can use no model of server
/// `name`.
pub fn no_responses(name: &str) -> String {
    format!(
        "{name} does not have the Responses API, which this program needs. Update {name}, or choose another model."
    )
}

/// The files, by their ids, that are models LM Studio's server on this
/// computer has too, and lists: the server's is the one shown. A file and a
/// model are the same for certain where the file is in LM Studio's folder, of
/// the same publisher, name and quantization, and no other of either is.
pub fn twins(files: &[Model], servers: &[ModelServer]) -> HashSet<String> {
    type Same = (String, String, String);
    let of_file = |model: &Model| -> Option<Same> {
        if model.source != Source::LmStudio {
            return None;
        }
        // `<publisher>/<repository>/<file>`.
        let repository = model.path.parent()?;
        let publisher = repository.parent()?.file_name()?.to_string_lossy();
        let name = repository.file_name()?.to_string_lossy().to_lowercase();
        let name = name.strip_suffix("-gguf").unwrap_or(&name).to_owned();
        let quantization = model.quantization?.to_lowercase();
        Some((publisher.to_lowercase(), name, quantization))
    };
    let of_served = |model: &Served| -> Option<Same> {
        let its_id = model.its_id.to_lowercase();
        let name = its_id.rsplit('/').next()?.split('@').next()?.to_owned();
        let publisher = model.publisher.as_ref()?.to_lowercase();
        Some((publisher, name, model.quantization.as_ref()?.to_lowercase()))
    };
    let mut served: HashMap<Same, usize> = HashMap::new();
    let studios = servers
        .iter()
        .filter(|server| server.here && server.kind == Some(Kind::LmStudio));
    for same in studios.flat_map(|server| server.models.iter().filter_map(of_served)) {
        *served.entry(same).or_default() += 1;
    }
    let mut had: HashMap<Same, Vec<&str>> = HashMap::new();
    for model in files {
        if let Some(same) = of_file(model) {
            had.entry(same).or_default().push(&model.id);
        }
    }
    had.into_iter()
        .filter(|(same, files)| files.len() == 1 && served.get(same) == Some(&1))
        .map(|(_, files)| files[0].to_owned())
        .collect()
}

#[cfg(test)]
mod tests;
