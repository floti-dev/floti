//! Pi's configuration, read and changed when the user or an agent of theirs
//! asks on the Pi page or by its tools (`piSetup:*`), and never by a launch.
//!
//! - [`document`]: a JSON file changed in place, its comments kept.
//! - [`rules`]: what Pi takes for a `models.json`.
//! - [`files`]: reading, replacing, and Pi's lock on `settings.json`.
//! - [`probe`]: a server asked for its models.
//! - [`commands`]: Pi's own commands and providers, and [`own`] running Pi
//!   for them.
//!
//! A change reads the file afresh, changes only what was asked, is checked
//! whole by Pi's rules and replaces the file in one step. A file Pi would
//! ignore is never written: [`PiFile::problem`] says which line is wrong.
//! `auth.json` is never opened. A key in `models.json` leaves this module
//! only for the server it belongs to ([`SetupFiles::key_of`]).

pub mod commands;
pub mod document;
pub mod files;
pub mod own;
pub mod probe;
pub mod rules;

use std::path::{Path, PathBuf};

use floti_protocol::channels::pi_setup::{
    PiFile, PiFileProblem, PiKey, PiPreset, PiServer, PiServerDraft, PiServerModel,
    PiSettingsPatch, PiSetup, PiSwitch,
};
use serde::Serialize;
use url::Url;

use self::document::Step::{At, Key};
use self::document::{Dialect, Document, Fault, Kind, Node};
use self::files::Lock;
use super::packages::is_same;

/// The APIs a form offers.
pub const OPENAI_API: &str = "openai-completions";
pub const ANTHROPIC_API: &str = "anthropic-messages";

/// What is written for a server that needs no key: Pi lists no model of a
/// provider without one.
const NO_KEY: &str = "not-needed";

/// Pi's built-in tools, and which of them a new session has on.
const TOOLS: [(&str, bool); 9] = [
    ("read", true),
    ("bash", true),
    ("edit", true),
    ("write", true),
    ("grep", false),
    ("find", false),
    ("ls", false),
    ("powershell", false),
    ("tool_search", false),
];

/// Pi's built-in extensions, all on unless `extensions` turns one off.
const EXTENSIONS: [&str; 4] = ["mcp", "llama.cpp", "codemode", "tool-search"];

/// What a form starts from, by the server a person runs. The names of the
/// models these serve are their own, and none of them takes OpenAI's
/// `developer` role or `reasoning_effort` for every model.
fn presets() -> Vec<PiPreset> {
    [
        ("ollama", "Ollama", "http://localhost:11434/v1"),
        ("lm-studio", "LM Studio", "http://localhost:1234/v1"),
        ("vllm", "vLLM", "http://localhost:8000/v1"),
        ("other", "Other", ""),
    ]
    .map(|(id, name, base_url)| PiPreset {
        id: id.to_owned(),
        name: name.to_owned(),
        base_url: base_url.to_owned(),
        api: OPENAI_API.to_owned(),
        developer_role: false,
        reasoning_effort: false,
    })
    .to_vec()
}

/// A change that was written, by which it is undone.
#[derive(Clone, PartialEq, Eq)]
pub struct Written {
    path: PathBuf,
    /// What the file held, or `None` where there was none. It may hold a key,
    /// so nothing prints it.
    before: Option<String>,
    after: String,
}

/// An entry of `packages`, by which it is put back whole. Its source may hold
/// a sign-in, so nothing prints it.
#[derive(Clone, PartialEq, Eq)]
pub struct PackageEntry {
    /// Its place in the list.
    at: usize,
    pub source: String,
    /// The entry as it was written, with what it loads of the package.
    raw: String,
}

/// Pi's two files in its folder.
#[derive(Debug, Clone)]
pub struct SetupFiles {
    agent_dir: PathBuf,
}

/// One of them as it is now.
struct Opened {
    path: PathBuf,
    before: Option<String>,
    /// The file, an empty one standing for none, or why Pi ignores it.
    file: Result<Document, Fault>,
}

impl Opened {
    fn told(&self) -> PiFile {
        PiFile {
            path: self.path.to_string_lossy().into_owned(),
            problem: self.file.as_ref().err().map(|fault| PiFileProblem {
                line: Some(fault.line),
                message: fault.message.clone(),
            }),
        }
    }

    /// The file to change, or why it is left alone.
    fn to_change(&self) -> Result<Document, String> {
        self.file.clone().map_err(|fault| {
            format!(
                "Pi ignores {}, so it was not changed. Line {}: {}",
                self.path.display(),
                fault.line,
                fault.message
            )
        })
    }

    /// Puts `file` in its place, or nothing where it is as it was.
    fn write(self, file: &Document) -> Result<Option<Written>, String> {
        let after = file.text().to_owned();
        if self.before.as_ref() == Some(&after) {
            return Ok(None);
        }
        files::write(&self.path, &after, self.before.is_none())?;
        Ok(Some(Written {
            path: self.path,
            before: self.before,
            after,
        }))
    }
}

/// What `$NAME` or `${NAME}` names, where that is all of `key`.
fn variable(key: &str) -> Option<&str> {
    let name = key.strip_prefix('$')?;
    let name = name
        .strip_prefix('{')
        .and_then(|name| name.strip_suffix('}'))
        .unwrap_or(name);
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let named = !name.starts_with(|c: char| c.is_ascii_digit());
    (!name.is_empty() && named && name.chars().all(word)).then_some(name)
}

fn is_command(key: &str) -> bool {
    key.strip_prefix('!')
        .is_some_and(|command| !command.trim().is_empty() && !command.contains(char::is_control))
}

fn told_key(node: Option<&Node>) -> PiKey {
    match node.and_then(Node::text) {
        None => PiKey::None,
        Some(NO_KEY) => PiKey::None,
        Some(key) => match variable(key) {
            Some(name) => PiKey::Variable {
                name: name.to_owned(),
            },
            None if is_command(key) => PiKey::Command,
            None => PiKey::Set,
        },
    }
}

/// `address` without what could sign in with it.
fn shown_address(address: &str) -> String {
    match Url::parse(address) {
        Ok(mut url) if url.password().is_some() || !url.username().is_empty() => {
            let _ = url.set_password(None);
            let _ = url.set_username("");
            url.into()
        }
        _ => address.to_owned(),
    }
}

/// A package's `source` without what could sign in to its repository. The user
/// of an `ssh:` address is no secret.
pub fn shown_source(source: &str) -> String {
    let (git, address) = match source.strip_prefix("git:") {
        Some(address) => ("git:", address),
        None => ("", source),
    };
    if address.starts_with("http://") || address.starts_with("https://") {
        format!("{git}{}", shown_address(address))
    } else {
        source.to_owned()
    }
}

/// The entries of `packages` in the settings, as they are written there.
fn package_entries(settings: &Document) -> Vec<PackageEntry> {
    let entries = settings.find(&[Key("packages")]).map(Node::items);
    entries
        .unwrap_or_default()
        .iter()
        .enumerate()
        .filter_map(|(at, entry)| {
            let source = entry.text().or_else(|| entry.get("source")?.text())?;
            Some(PackageEntry {
                at,
                source: source.to_owned(),
                raw: settings.raw(entry).to_owned(),
            })
        })
        .collect()
}

/// A `compat` flag, which Pi takes as on where it is not there.
fn compat(provider: &Node, flag: &str) -> bool {
    provider
        .get("compat")
        .and_then(|compat| compat.get(flag))
        .and_then(Node::bool)
        .unwrap_or(true)
}

fn is_chat(model: &Node) -> bool {
    model
        .get("type")
        .is_none_or(|kind| kind.text() == Some("chat"))
}

/// Tokens as a whole number, as a form has them.
fn tokens(node: Option<&Node>) -> Option<u64> {
    let number = node?.number()?;
    // Whole and far below what an f64 holds exactly.
    (1.0..1e15).contains(&number).then_some(number as u64)
}

fn told_model(node: &Node) -> PiServerModel {
    PiServerModel {
        id: node
            .get("id")
            .and_then(Node::text)
            .unwrap_or_default()
            .to_owned(),
        context_window: tokens(node.get("contextWindow")),
        max_tokens: tokens(node.get("maxTokens")),
        reasoning: node.get("reasoning").and_then(Node::bool) == Some(true),
    }
}

fn told_server(id: &str, provider: &Node) -> PiServer {
    let text = |field: &str| provider.get(field).and_then(Node::text).unwrap_or_default();
    let name = text("name");
    PiServer {
        id: id.to_owned(),
        name: if name.is_empty() { id } else { name }.to_owned(),
        base_url: shown_address(text("baseUrl")),
        api: text("api").to_owned(),
        key: told_key(provider.get("apiKey")),
        developer_role: compat(provider, "supportsDeveloperRole"),
        reasoning_effort: compat(provider, "supportsReasoningEffort"),
        models: provider
            .get("models")
            .map(|models| {
                models
                    .items()
                    .iter()
                    .filter(|model| is_chat(model))
                    .map(told_model)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// The servers of a file: each provider with an address of its own.
fn servers(file: &Document) -> Vec<PiServer> {
    let providers = file.find(&[Key("providers")]).map(Node::members);
    providers
        .unwrap_or_default()
        .iter()
        .filter(|member| member.value.get("baseUrl").is_some())
        .map(|member| told_server(&member.key, &member.value))
        .collect()
}

fn texts(file: &Document, key: &str) -> Vec<String> {
    let list = file.find(&[Key(key)]).map(Node::items).unwrap_or_default();
    list.iter()
        .filter_map(Node::text)
        .map(str::to_owned)
        .collect()
}

/// The tools a list of `defaultTools` leaves on: plain names stand for Pi's
/// own, and `+name` and `-name` change them in order.
fn tools_on(list: Option<&[String]>) -> Vec<String> {
    let own = || {
        let on = TOOLS.iter().filter(|(_, on)| *on);
        on.map(|(name, _)| (*name).to_owned()).collect()
    };
    let Some(list) = list else {
        return own();
    };
    let signed = |entry: &&String| entry.starts_with(['+', '-']);
    let mut on: Vec<String> = if list.is_empty() || !list.iter().all(|entry| signed(&entry)) {
        list.iter()
            .filter(|entry| !signed(entry))
            .cloned()
            .collect()
    } else {
        own()
    };
    for entry in list.iter().filter(signed) {
        let name = &entry[1..];
        on.retain(|tool| tool != name);
        if entry.starts_with('+') {
            on.push(name.to_owned());
        }
    }
    on
}

/// `list` with tool `name` on or off, or `None` where that is Pi's own
/// choice.
fn with_tool(list: Option<Vec<String>>, name: &str, on: bool) -> Option<Vec<String>> {
    let mut wanted = tools_on(list.as_deref());
    if wanted.iter().any(|tool| tool == name) == on {
        return list;
    }
    wanted.retain(|tool| tool != name);
    if on {
        wanted.push(name.to_owned());
    }
    let same = |list: Option<&[String]>| {
        let mut got = tools_on(list);
        let mut wanted = wanted.clone();
        got.sort();
        wanted.sort();
        got == wanted
    };
    let mut others = list.unwrap_or_default();
    others.retain(|entry| entry.trim_start_matches(['+', '-']) != name);
    if others.is_empty() && same(None) {
        return None;
    }
    if !others.is_empty() && same(Some(&others)) {
        return Some(others);
    }
    others.push(format!("{}{name}", if on { '+' } else { '-' }));
    // A list of plain names that ran out says no more than that none is on.
    Some(if same(Some(&others)) { others } else { wanted })
}

/// An id for a new server called `name`, which no other of `taken` has.
fn new_id(name: &str, taken: &[&str]) -> String {
    let mut id = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() || c == '.' {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = match id.trim_end_matches('-') {
        "" => "server",
        id => id,
    };
    // One of Pi's own would be changed by it rather than added.
    let is_taken = |id: &str| taken.contains(&id) || commands::is_own(id);
    (1..)
        .map(|n| {
            if n == 1 {
                id.to_owned()
            } else {
                format!("{id}-{n}")
            }
        })
        .find(|id| !is_taken(id))
        .unwrap_or_default()
}

/// A model as it is written in a server's list.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NewModel<'a> {
    id: &'a str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    reasoning: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    context_window: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u64>,
}

impl SetupFiles {
    pub fn new(agent_dir: &Path) -> Self {
        Self {
            agent_dir: agent_dir.to_path_buf(),
        }
    }

    fn models(&self) -> Result<Opened, String> {
        let path = self.agent_dir.join("models.json");
        let before = files::read(&path)?;
        let text = before.as_deref().unwrap_or("{\n  \"providers\": {}\n}\n");
        let file = Document::parse(text, Dialect::Comments)
            .and_then(|file| rules::fault_of(&file).map_or(Ok(file), Err));
        Ok(Opened { path, before, file })
    }

    fn settings(&self) -> Result<Opened, String> {
        let path = self.agent_dir.join("settings.json");
        let before = files::read(&path)?;
        // Pi takes an empty one for one that sets nothing.
        let text = before.as_deref().filter(|text| !text.trim().is_empty());
        let text = text.unwrap_or("{}\n");
        let file = Document::parse(text, Dialect::Strict).and_then(|file| match file.root().kind {
            Kind::Object(_) => Ok(file),
            _ => Err(Fault {
                line: file.line_of(file.root()),
                message: "It must be an object.".to_owned(),
            }),
        });
        Ok(Opened { path, before, file })
    }

    pub fn read(&self) -> Result<PiSetup, String> {
        let models = self.models()?;
        let settings = self.settings()?;
        let list = |key: &str| match &settings.file {
            Ok(file) => texts(file, key),
            Err(_) => Vec::new(),
        };
        let has_tools = |file: &Document| file.find(&[Key("defaultTools")]).is_some();
        let tools = settings
            .file
            .as_ref()
            .is_ok_and(has_tools)
            .then(|| list("defaultTools"));
        let tools = tools_on(tools.as_deref());
        let extensions = list("extensions");
        let packages = settings.file.as_ref().map(package_entries);
        Ok(PiSetup {
            models_file: models.told(),
            settings_file: settings.told(),
            servers: models.file.as_ref().map(servers).unwrap_or_default(),
            presets: presets(),
            favorites: list("enabledModels"),
            tools: TOOLS
                .iter()
                .map(|(name, _)| PiSwitch {
                    id: (*name).to_owned(),
                    on: tools.iter().any(|tool| tool == name),
                })
                .collect(),
            extensions: EXTENSIONS
                .iter()
                .map(|name| PiSwitch {
                    id: (*name).to_owned(),
                    on: !extensions.contains(&switched_off(name)),
                })
                .collect(),
            packages: packages
                .unwrap_or_default()
                .iter()
                .map(|entry| shown_source(&entry.source))
                .collect(),
        })
    }

    /// The package listed as `shown`, as the settings write it; `shown` itself
    /// where none is.
    pub fn package_shown_as(&self, shown: &str) -> Result<String, String> {
        let settings = self.settings()?;
        let packages = settings.file.as_ref().map(package_entries);
        let listed = packages
            .unwrap_or_default()
            .into_iter()
            .find(|entry| shown_source(&entry.source) == shown);
        Ok(listed.map_or_else(|| shown.to_owned(), |entry| entry.source))
    }

    /// The entries of the package `source` names, a path in it being one from
    /// `folder`.
    pub fn entries_of(&self, source: &str, folder: &Path) -> Result<Vec<PackageEntry>, String> {
        let mut entries = package_entries(&self.settings()?.to_change()?);
        entries.retain(|entry| is_same(source, folder, &entry.source, &self.agent_dir));
        Ok(entries)
    }

    /// Has the list name a package by `entries` as they were, each in its
    /// place, instead of what names it now.
    pub fn put_back(&self, entries: &[PackageEntry]) -> Result<(), String> {
        const PACKAGES: [document::Step; 1] = [Key("packages")];
        let _lock = Lock::take(&self.agent_dir.join("settings.json"))?;
        let opened = self.settings()?;
        let mut file = opened.to_change()?;
        for now in package_entries(&file).iter().rev() {
            let dir = &self.agent_dir;
            if entries
                .iter()
                .any(|entry| is_same(&entry.source, dir, &now.source, dir))
            {
                file.remove(&[PACKAGES[0], At(now.at)])?;
            }
        }
        if file.find(&PACKAGES).is_none() {
            file.set(&PACKAGES, &[(); 0])?;
        }
        for entry in entries {
            file.put_back(&PACKAGES, entry.at, &entry.raw)?;
        }
        opened.write(&file).map(drop)
    }

    /// Adds or changes a server, and answers its id with what was written.
    pub fn save_server(&self, draft: &PiServerDraft) -> Result<(String, Option<Written>), String> {
        let name = draft.name.trim();
        if name.is_empty() {
            return Err("Type a name.".to_owned());
        }
        let api = draft.api.trim();
        let key = draft.key.as_deref().map(given_key).transpose()?;
        let mut seen: Vec<&str> = Vec::new();
        for model in &draft.models {
            let id = model.id.trim();
            if id.is_empty() {
                return Err("A model has no id.".to_owned());
            }
            if seen.contains(&id) {
                return Err(format!("{id} is listed twice."));
            }
            seen.push(id);
            if model.context_window == Some(0) || model.max_tokens == Some(0) {
                return Err(format!("{id} needs a number above 0."));
            }
        }

        let opened = self.models()?;
        let mut file = opened.to_change()?;
        let listed = servers(&file);
        let id = match &draft.id {
            Some(id) if listed.iter().any(|server| server.id == *id) => id.clone(),
            Some(id) => return Err(format!("{id} is not in models.json any more.")),
            None => {
                let providers = file.find(&[Key("providers")]).map(Node::members);
                let taken: Vec<&str> = providers
                    .unwrap_or_default()
                    .iter()
                    .map(|member| member.key.as_str())
                    .collect();
                new_id(name, &taken)
            }
        };
        let before = listed
            .into_iter()
            .find(|server| Some(&server.id) == draft.id.as_ref());
        let of = |field: fn(&PiServer) -> &str| before.as_ref().map(field);
        let at = |field| [Key("providers"), Key(&id), Key(field)];
        if of(|server| &server.name) != Some(name) {
            file.set(&at("name"), &name)?;
        }
        if of(|server| &server.base_url) != Some(draft.base_url.trim()) {
            let base_url = probe::whole(&draft.base_url);
            probe::address(&base_url)?;
            file.set(&at("baseUrl"), &base_url)?;
        }
        if of(|server| &server.api) != Some(api) {
            if api.is_empty() {
                return Err("Choose how the server is spoken to.".to_owned());
            }
            file.set(&at("api"), &api)?;
        }
        let had_key = before.as_ref().map(|server| server.key != PiKey::None);
        match key {
            Some(key) if key != NO_KEY => file.set(&at("apiKey"), &key)?,
            // It has none already, or its own is left as it is.
            _ if had_key == Some(false) => {}
            None if before.is_some() => {}
            // One of Pi's own then signs in as it does without the file.
            _ if commands::is_own(&id) => file.remove(&at("apiKey"))?,
            _ => file.set(&at("apiKey"), &NO_KEY)?,
        }
        for (flag, on, was) in [
            (
                "supportsDeveloperRole",
                draft.developer_role,
                before.as_ref().is_none_or(|server| server.developer_role),
            ),
            (
                "supportsReasoningEffort",
                draft.reasoning_effort,
                before.as_ref().is_none_or(|server| server.reasoning_effort),
            ),
        ] {
            if on != was {
                file.set(&[&at("compat")[..], &[Key(flag)]].concat(), &on)?;
            }
        }
        // One of Pi's own with no list of its own has Pi's models.
        if before.is_none() || !draft.models.is_empty() || file.find(&at("models")).is_some() {
            set_models(&mut file, &at("models"), &draft.models)?;
        }
        self.checked(opened, &file).map(|written| (id, written))
    }

    pub fn remove_server(&self, id: &str) -> Result<Option<Written>, String> {
        let opened = self.models()?;
        let mut file = opened.to_change()?;
        if !servers(&file).iter().any(|server| server.id == id) {
            return Err(format!("{id} is not in models.json any more."));
        }
        file.remove(&[Key("providers"), Key(id)])?;
        self.checked(opened, &file)
    }

    /// Writes a changed `models.json`, once Pi would take it.
    fn checked(&self, opened: Opened, file: &Document) -> Result<Option<Written>, String> {
        if let Some(fault) = rules::fault_of(file) {
            return Err(format!("Pi would not take that: {}", fault.message));
        }
        opened.write(file)
    }

    pub fn change(&self, patch: &PiSettingsPatch) -> Result<Option<Written>, String> {
        let path = self.agent_dir.join("settings.json");
        let _lock = Lock::take(&path)?;
        let opened = self.settings()?;
        let mut file = opened.to_change()?;
        if let Some(favorites) = &patch.favorites {
            let mut kept: Vec<&str> = Vec::new();
            for model in favorites.iter().map(|model| model.trim()) {
                if !model.is_empty() && !kept.contains(&model) {
                    kept.push(model);
                }
            }
            if kept != texts(&file, "enabledModels") {
                set_or_remove(
                    &mut file,
                    "enabledModels",
                    Some(&kept).filter(|kept| !kept.is_empty()),
                )?;
            }
        }
        if let Some(tools) = &patch.tools {
            let was = list_of(&file, "defaultTools")?;
            let mut now = was.clone();
            for tool in tools {
                if !TOOLS.iter().any(|(name, _)| *name == tool.id) {
                    return Err(format!("{} is no tool of Pi's.", tool.id));
                }
                now = with_tool(now, &tool.id, tool.on);
            }
            if now != was {
                set_or_remove(&mut file, "defaultTools", now.as_ref())?;
            }
        }
        for extension in patch.extensions.iter().flatten() {
            if !EXTENSIONS.contains(&extension.id.as_str()) {
                return Err(format!("{} is no extension of Pi's.", extension.id));
            }
            switch(&mut file, &extension.id, extension.on)?;
        }
        opened.write(&file)
    }

    /// Puts back what a change wrote over, unless the file has changed since.
    pub fn undo(&self, written: &Written) -> Result<(), String> {
        let is_settings = written.path == self.agent_dir.join("settings.json");
        let _lock = is_settings.then(|| Lock::take(&written.path)).transpose()?;
        if files::read(&written.path)?.as_ref() != Some(&written.after) {
            return Err("Pi's settings were changed since, so they stay as they are.".to_owned());
        }
        match &written.before {
            Some(before) => files::write(&written.path, before, false),
            None => std::fs::remove_file(&written.path)
                .map_err(|err| format!("{} could not be removed: {err}", written.path.display())),
        }
    }

    /// The key server `id` is asked with, as written in the file, where
    /// `address` is still on its own host; and nothing for one that needs
    /// none.
    pub fn key_of(&self, id: &str, address: &Url) -> Result<Option<String>, String> {
        let file = self.models()?.to_change()?;
        let field = |field| {
            file.find(&[Key("providers"), Key(id), Key(field)])
                .and_then(Node::text)
        };
        let own = field("baseUrl").and_then(|own| Url::parse(own).ok());
        let key = field("apiKey").filter(|key| *key != NO_KEY);
        if key.is_some() && own.is_none_or(|own| own.origin() != address.origin()) {
            return Err("Give the key again: it was given for another server.".to_owned());
        }
        Ok(key.map(str::to_owned))
    }
}

/// A key as a draft gives it: a variable, a command, or nothing.
pub fn given_key(key: &str) -> Result<&str, String> {
    let key = key.trim();
    if key.is_empty() {
        return Ok(NO_KEY);
    }
    if variable(key).is_some() || is_command(key) {
        return Ok(key);
    }
    Err(
        "Give the key as a variable, such as $LAB_KEY, or a command after !. Floti keeps no key."
            .to_owned(),
    )
}

/// A key as a server is asked with it, from what the file or a draft has.
pub fn resolved_key(
    key: &str,
    variable_of: impl Fn(&str) -> Option<String>,
) -> Result<Option<String>, String> {
    if key == NO_KEY {
        return Ok(None);
    }
    if let Some(name) = variable(key) {
        return match variable_of(name) {
            Some(value) => Ok(Some(value)),
            None => Err(format!("{name} is not set where Floti's host runs.")),
        };
    }
    if key.starts_with('!') {
        return Err(
            "Its key comes from a command, which only Pi runs. Type its models.".to_owned(),
        );
    }
    // `$$` and `$!` stand for the character itself.
    let rest = key.replace("$$", "").replace("$!", "");
    let mut after = rest.split('$').skip(1);
    if after.any(|name| name.starts_with(|c: char| c == '{' || c == '_' || c.is_ascii_alphabetic()))
    {
        return Err("Only Pi puts its key together. Type its models.".to_owned());
    }
    Ok(Some(key.replace("$$", "$").replace("$!", "!")))
}

fn switched_off(extension: &str) -> String {
    format!("-builtin:{extension}")
}

/// The list under `key`, or `None` where there is none.
fn list_of(file: &Document, key: &str) -> Result<Option<Vec<String>>, String> {
    match file.find(&[Key(key)]) {
        None => Ok(None),
        Some(node) if matches!(node.kind, Kind::List(_)) => Ok(Some(texts(file, key))),
        Some(node) => Err(format!(
            "{key} in settings.json is no list. Line {} is wrong.",
            file.line_of(node)
        )),
    }
}

fn set_or_remove<T: Serialize>(
    file: &mut Document,
    key: &str,
    value: Option<&T>,
) -> Result<(), String> {
    match value {
        Some(value) => file.set(&[Key(key)], value),
        None => file.remove(&[Key(key)]),
    }
}

/// Turns a built-in extension on or off, leaving the rest of the list.
fn switch(file: &mut Document, extension: &str, on: bool) -> Result<(), String> {
    const KEY: &str = "extensions";
    let off = switched_off(extension);
    let list = list_of(file, KEY)?;
    let is_on = !list.iter().flatten().any(|entry| *entry == off);
    if is_on == on {
        return Ok(());
    }
    if !on {
        return match list {
            Some(_) => file.push(&[Key(KEY)], &off),
            None => file.set(&[Key(KEY)], &[off]),
        };
    }
    let items = file.find(&[Key(KEY)]).map(Node::items).unwrap_or_default();
    let named: Vec<usize> = (0..items.len())
        .filter(|at| items[*at].text() == Some(&off))
        .collect();
    if named.len() == items.len() {
        return file.remove(&[Key(KEY)]);
    }
    named
        .into_iter()
        .rev()
        .try_for_each(|at| file.remove(&[Key(KEY), At(at)]))
}

/// Has the chat models at `path` be `wanted`, each that was there changed
/// only in what differs.
fn set_models(
    file: &mut Document,
    path: &[document::Step],
    wanted: &[PiServerModel],
) -> Result<(), String> {
    let there = |file: &Document| -> Vec<Option<PiServerModel>> {
        let items = file.find(path).map(Node::items).unwrap_or_default();
        items
            .iter()
            .map(|item| is_chat(item).then(|| told_model(item)))
            .collect()
    };
    let was = there(file);
    for (at, model) in was.iter().enumerate().rev() {
        let gone = |model: &PiServerModel| !wanted.iter().any(|want| want.id.trim() == model.id);
        if model.as_ref().is_some_and(gone) {
            file.remove(&[path, &[At(at)]].concat())?;
        }
    }
    if file.find(path).is_none() {
        file.set(path, &[(); 0])?;
    }
    for want in wanted {
        let id = want.id.trim();
        let now = there(file);
        let found = now.iter().enumerate().find_map(|(at, model)| {
            model
                .as_ref()
                .filter(|model| model.id == id)
                .map(|model| (at, model))
        });
        let Some((at, now)) = found else {
            file.push(
                path,
                &NewModel {
                    id,
                    reasoning: want.reasoning,
                    context_window: want.context_window,
                    max_tokens: want.max_tokens,
                },
            )?;
            continue;
        };
        let field = |field| [path, &[At(at), Key(field)]].concat();
        for (name, was, wants) in [
            ("contextWindow", now.context_window, want.context_window),
            ("maxTokens", now.max_tokens, want.max_tokens),
        ] {
            match wants {
                _ if was == wants => {}
                Some(tokens) => file.set(&field(name), &tokens)?,
                None => file.remove(&field(name))?,
            }
        }
        if now.reasoning != want.reasoning {
            file.set(&field("reasoning"), &want.reasoning)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
