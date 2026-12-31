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
//! Any other address is one the user added. All are asked at once with each look
//! for models, and never on a clock. Each has one time for its whole look
//! ([`WITHIN`]) and is told of as it answers ([`look`]), so one that stalls
//! holds up none of the others. No key is sent, as none is kept.
//!
//! **A model's id** is `<server>/<its id there>`: the server's word where it
//! runs at its usual port of this computer, else its place ([`Place::word`]),
//! which no server at another address has. It is the same after a restart, and
//! never a file's, which has no `/`.

mod answers;

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::time::Duration;

use floti_protocol::channels::local_models::{LocalModelServer, LocalModelServerStanding};
use tokio::task::JoinSet;
use tokio::time::Instant;
use url::{Host, Url};

pub use self::answers::Said;
use self::answers::ask;
use super::{Model, Source};
use crate::agent::local::LocalModelGiven;
use crate::platform::folders::UserEnv;
use crate::workspace::settings::plain_address;

/// How long a look at one server may take, with every question of it.
pub const WITHIN: Duration = Duration::from_secs(5);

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
    place: Place,
    /// What its models' ids begin with.
    word: String,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Where its requests go, which no two servers share.
    root: String,
    /// Its scheme where that is `https`, its host, its port and its path, and
    /// no `/`: no two roots have the same.
    word: String,
    /// Its host, with a port that is not the scheme's own and its path.
    shown: String,
    /// On this computer.
    here: bool,
    /// The port of this computer it is at, where its address says no more.
    port_here: Option<u16>,
    port: u16,
}

impl Place {
    /// `None` for what is no address, which the settings do not take.
    fn of(address: &str) -> Option<Self> {
        let root = plain_address(address);
        let url = Url::parse(&root).ok()?;
        let host = url.host()?;
        let is_localhost = matches!(host, Host::Domain("localhost"));
        let here = match &host {
            Host::Domain(_) => is_localhost,
            Host::Ipv4(ip) => ip.is_loopback(),
            Host::Ipv6(ip) => ip.is_loopback(),
        };
        let port = url.port_or_known_default()?;
        let path = url.path().trim_end_matches('/');
        let is_plain = url.scheme() == "http" && path.is_empty();
        let is_usual = is_localhost || matches!(host, Host::Ipv4(Ipv4Addr::LOCALHOST));
        // A host has no `:` outside brackets, and one of digits alone is read
        // as an IPv4 address: what begins with `https:` is no host with its port.
        let scheme = if url.scheme() == "https" {
            "https:"
        } else {
            ""
        };
        let own_port = url
            .port()
            .map_or_else(String::new, |port| format!(":{port}"));
        Some(Self {
            word: format!("{scheme}{host}:{port}{}", in_word(path)),
            shown: format!("{host}{own_port}{path}"),
            here,
            port_here: (is_plain && is_usual).then_some(port),
            port,
            root,
        })
    }
}

/// A path as an id has it: `~` for each `/`, and `=` with two digits for a byte
/// that is no letter, digit, `-`, `.` or `_`, so that no two are the same.
fn in_word(path: &str) -> String {
    let mut word = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'/' => word.push('~'),
            b'-' | b'.' | b'_' => word.push(byte.into()),
            _ if byte.is_ascii_alphanumeric() => word.push(byte.into()),
            _ => word.push_str(&format!("={byte:02X}")),
        }
    }
    word
}

/// Where servers are looked for.
#[derive(Debug, Clone, Copy)]
pub struct Sought<'a> {
    pub usual: &'a [Usual],
    /// The addresses the user added.
    pub own: &'a [String],
    /// The port Floti's own llama.cpp listens at: that is none of the user's.
    pub ours: Option<u16>,
}

/// One server to look for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    address: String,
    place: Place,
    /// The one that is usual there, or `None` for one the user added.
    expected: Option<Kind>,
    is_ours: bool,
}

impl Target {
    /// Whether both are one server that is asked the same.
    pub fn is_same(&self, other: &Self) -> bool {
        self.place == other.place && self.expected == other.expected
    }
}

impl Sought<'_> {
    /// All of them, each place once, those at the usual ports first.
    pub fn targets(&self) -> Vec<Target> {
        let mut added: Vec<Target> = Vec::new();
        for address in self.own {
            let Some(place) = Place::of(address) else {
                continue;
            };
            if added.iter().all(|had| had.place.root != place.root) {
                added.push(Target {
                    address: address.clone(),
                    is_ours: place.here && Some(place.port) == self.ours,
                    place,
                    expected: None,
                });
            }
        }
        // Two addresses can lead to one usual port. Its word goes to one of them.
        let by_number: HashSet<u16> = added
            .iter()
            .filter(|target| !target.place.root.contains("localhost"))
            .filter_map(|target| target.place.port_here)
            .collect();
        for target in &mut added {
            let place = &mut target.place;
            if place.root.contains("localhost") {
                place.port_here = place.port_here.filter(|port| !by_number.contains(port));
            }
        }
        let is_added = |port: u16| {
            let mut all = added.iter();
            all.any(|target| target.place.port_here == Some(port))
        };
        let mut targets: Vec<Target> = self
            .usual
            .iter()
            .filter(|usual| Some(usual.port) != self.ours && !is_added(usual.port))
            .filter_map(|usual| {
                let address = usual.address();
                Some(Target {
                    place: Place::of(&address)?,
                    address,
                    expected: Some(usual.kind),
                    is_ours: false,
                })
            })
            .collect();
        targets.append(&mut added);
        targets
    }

    /// What the ids of the models of `kind` at `place` begin with. Before it is
    /// known what is there, it is taken for the one that is usual there.
    fn word(&self, place: &Place, kind: Option<Kind>) -> String {
        let mut usual = self.usual.iter();
        let usual = usual.find(|usual| {
            place.port_here == Some(usual.port) && kind.is_none_or(|kind| kind == usual.kind)
        });
        usual.map_or_else(|| place.word.clone(), |usual| usual.kind.word().to_owned())
    }
}

/// Asks the servers `targets`, all at once and each for no longer than
/// `within`, and has each one's answer `told` as it comes. Dropped, it asks no
/// more, as does one whose time is over.
pub async fn look(
    client: &reqwest::Client,
    targets: Vec<Target>,
    within: Duration,
    mut told: impl FnMut(Target, Said),
) {
    let until = Instant::now() + within;
    let mut left: Vec<Option<Target>> = Vec::new();
    let mut asked = JoinSet::new();
    for target in targets {
        if target.is_ours {
            told(target, Said::Nothing);
            continue;
        }
        let (client, root) = (client.clone(), target.place.root.clone());
        let (at, expected) = (left.len(), target.expected);
        asked.spawn(async move { (at, ask(&client, &root, expected, until).await) });
        left.push(Some(target));
    }
    while let Some(done) = asked.join_next().await {
        let Ok((at, said)) = done else { continue };
        if let Some(target) = left[at].take() {
            told(target, said);
        }
    }
    for target in left.into_iter().flatten() {
        told(target, Said::Nothing);
    }
}

/// Has `servers` be those that are sought: one the user added is there before
/// it has answered, and one that is not sought any more is gone.
pub fn arrange(servers: &mut Vec<ModelServer>, sought: &Sought) {
    let mut had = std::mem::take(servers);
    for target in sought.targets() {
        let own = target.expected.is_none();
        let at = had.iter().position(|server| server.place == target.place);
        let mut server = match at.map(|at| had.swap_remove(at)) {
            Some(server) => server,
            None if own => ModelServer {
                name: String::new(),
                address: String::new(),
                own,
                standing: LocalModelServerStanding::Looking,
                models: Vec::new(),
                kind: None,
                word: sought.word(&target.place, None),
                place: target.place,
            },
            None => continue,
        };
        let is_expected = server.kind == target.expected
            && server.standing != LocalModelServerStanding::Silent
            && server.standing != LocalModelServerStanding::Looking;
        if own || is_expected {
            server.address = target.address;
            server.own = own;
            servers.push(server);
        }
    }
    name(servers);
}

/// Has `servers` hold what `target` said, if it is sought still.
pub fn take(servers: &mut Vec<ModelServer>, target: Target, said: Said, sought: &Sought) {
    if !sought.targets().iter().any(|now| now.is_same(&target)) {
        return;
    }
    let had = servers
        .iter()
        .position(|server| server.place == target.place);
    let had = had.map(|at| servers.swap_remove(at));
    let (kind, standing, models) = match said {
        // What it was is known still.
        Said::Nothing => (
            had.and_then(|had| had.kind),
            LocalModelServerStanding::Silent,
            Vec::new(),
        ),
        Said::WantsKey(kind) => (kind, LocalModelServerStanding::WantsKey, Vec::new()),
        Said::Models(kind, models) => (kind, LocalModelServerStanding::Answers, models),
    };
    let word = match (standing, kind) {
        // It is none of those that are usual anywhere.
        (LocalModelServerStanding::Answers, None) => target.place.word.clone(),
        _ => sought.word(&target.place, kind),
    };
    let models = models
        .into_iter()
        .map(|model| model.served(&word, &target.place.root))
        .collect();
    servers.push(ModelServer {
        name: String::new(),
        address: target.address,
        own: target.expected.is_none(),
        standing,
        models,
        kind,
        word,
        place: target.place,
    });
    arrange(servers, sought);
}

/// Names each by what it is, else by where, and has those of one name say
/// where they are, but for the one found by itself.
fn name(servers: &mut [ModelServer]) {
    for server in servers.iter_mut() {
        let place = || server.place.shown.clone();
        server.name = server
            .kind
            .map_or_else(place, |kind| kind.name().to_owned());
    }
    let several = |servers: &[ModelServer]| {
        let mut count: HashMap<String, usize> = HashMap::new();
        for server in servers {
            *count.entry(server.name.clone()).or_default() += 1;
        }
        count.retain(|_, count| *count > 1);
        count
    };
    let same = several(servers);
    for server in servers.iter_mut() {
        if server.own && server.kind.is_some() && same.contains_key(&server.name) {
            server.name = format!("{} {}", server.name, server.place.shown);
        }
    }
    // Two that differ only in their scheme.
    let same = several(servers);
    for server in servers.iter_mut() {
        if server.own && same.contains_key(&server.name) {
            server.name = match server.kind {
                Some(kind) => format!("{} {}", kind.name(), server.place.root),
                None => server.place.root.clone(),
            };
        }
    }
}

/// The server model `id` is of, or a sentence where there is none.
fn server_of<'a>(servers: &'a [ModelServer], id: &str) -> Result<&'a ModelServer, String> {
    let word = id.split('/').next().unwrap_or(id);
    if let Some(server) = servers.iter().find(|server| server.word == word) {
        return Ok(server);
    }
    if let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.word() == word) {
        return Err(silent(kind.name()));
    }
    let shown: String = word.chars().take(100).collect();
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
        LocalModelServerStanding::Silent | LocalModelServerStanding::Looking => silent(name),
        LocalModelServerStanding::WantsKey => wants_key(name),
        LocalModelServerStanding::Answers => {
            let its = id.split_once('/').map_or(id, |(_, its)| its);
            let its: String = its.chars().take(200).collect();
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
        .filter(|server| server.place.here && server.kind == Some(Kind::LmStudio));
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
