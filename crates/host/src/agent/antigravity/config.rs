//! Antigravity's config files, read and never written, and what a launch on
//! agy would be given of them.
//!
//! agy keeps the user's settings in its state root (`settings.json` and
//! `keybindings.json` in `~/.gemini/antigravity-cli`), beside its
//! conversations, logs and credential, and a project keeps its own in
//! `AGENTS.md`, `GEMINI.md` and `.agents/` (agy also reads `.agent/` and
//! `_agents/` as the same folder): `rules/*.md`, `skills/<name>/SKILL.md`,
//! `mcp_config.json` and `hooks.json`. Only those are listed. Nothing else
//! in the state root is, its `antigravity-oauth-token` above all, links are
//! not followed, a plugin's folder is never walked and no file named
//! `auth.json` is listed anywhere.
//!
//! Both JSON files can hold secrets: `settings.json` a `sandboxProxy` (and
//! names the user's folders), and a server in `mcp_config.json` its
//! `headers` and `env`. So what is kept of each is chosen as it is parsed,
//! into types that have a field for nothing else: the settings in
//! [`SHOWN_SETTINGS`], and each server's name with its `command` or `url`.
//! For the same reason neither is ever copied into a template. A launch
//! alone reads the rules the user has saved under `permissions`
//! ([`saved_permissions`]), and writes them only into its own settings file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use floti_protocol::channels::workspace::{
    ConfigFile, ConfigFileKind, EffectiveEntry, EffectiveInstruction, EffectiveMcpServer,
    EffectiveOverlay, EffectiveSetting, EffectiveSource, EffectiveView, McpScope, SettingCandidate,
    SettingsLayer, SettingsLayerKind,
};
use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny};

use super::{AntigravityBackend, walk_root};
use crate::agent::AgentBackend;
use crate::agent::config_listing::{
    TEXT_EXT, entry, extension, frontmatter_field, is_credential, parts, read_head, sort_files,
};
use crate::agent::workspace::{is_same_or_ancestor, project_names, same_folder};
use crate::agent_config::time::now_iso;
use crate::agent_config::{AgentConfig, EffectiveInput, compare_names, normalize};
use crate::{Error, Result};

/// The user's settings, in the state root.
pub const SETTINGS_FILE: &str = "settings.json";

/// The user's key bindings, in the state root.
pub const KEYBINDINGS_FILE: &str = "keybindings.json";

/// A project's MCP servers, in its `.agents` folder.
pub const MCP_FILE: &str = "mcp_config.json";

/// A project's hooks, in its `.agents` folder.
pub const HOOKS_FILE: &str = "hooks.json";

/// The names agy reads a project's `.agents` folder under.
pub const AGENTS_FOLDERS: [&str; 3] = [".agents", ".agent", "_agents"];

/// The instruction files agy reads at a project's top, in the order it
/// reads them.
pub const INSTRUCTION_FILES: [&str; 2] = ["AGENTS.md", "GEMINI.md"];

/// A file that holds a plugin's sign-in, never listed or opened wherever it
/// is.
const PLUGIN_AUTH: &str = "auth.json";

/// Deep enough for a skill's bundled files, shallow enough to end.
const MAX_DEPTH: usize = 8;

/// The settings shown of `settings.json`: those the re-proof measured, which
/// hold no secret and name nothing of the user's machine. `trustedWorkspaces`
/// and `permissions` name the user's folders, and `sandboxProxy` can hold a
/// secret, so none of them is.
pub const SHOWN_SETTINGS: [&str; 5] = [
    "agentMode",
    "agentViewOnStart",
    "sharedServer",
    "showFeedbackSurvey",
    "showTips",
];

impl AntigravityBackend {
    /// Where agy keeps its config: its state root, whose `settings.json`
    /// agy's own `/config` edits.
    pub fn agent_config(&self) -> AgentConfig {
        let config_dir = self.settings().state_dir.clone();
        AgentConfig {
            global_config: config_dir.join(SETTINGS_FILE),
            config_dir,
            own_commands: vec!["agy /config".to_owned()],
        }
    }
}

/// The user's config files, then `project`'s. A state root that is not
/// there lists nothing; one that cannot be read is an error.
pub(super) fn config_files(
    state_dir: &Path,
    project: Option<&Path>,
    credentials: &[PathBuf],
) -> Result<Vec<ConfigFile>> {
    let mut files = Vec::new();
    match std::fs::read_dir(state_dir) {
        Ok(_) => list_user(state_dir, credentials, &mut files),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => return Err(Error::path("list", state_dir, source)),
    }
    if let Some(project) = project {
        list_project(project, credentials, &mut files);
    }
    sort_files(&mut files);
    Ok(files)
}

fn list_user(state_dir: &Path, credentials: &[PathBuf], files: &mut Vec<ConfigFile>) {
    let listing = Listing {
        base: state_dir,
        credentials,
    };
    for (name, kind) in [
        (SETTINGS_FILE, ConfigFileKind::Settings),
        (KEYBINDINGS_FILE, ConfigFileKind::Other),
    ] {
        files.extend(listing.file(&state_dir.join(name), kind, name.to_owned()));
    }
}

fn list_project(project: &Path, credentials: &[PathBuf], files: &mut Vec<ConfigFile>) {
    let listing = Listing {
        base: project,
        credentials,
    };
    for name in INSTRUCTION_FILES {
        files.extend(listing.file(
            &project.join(name),
            ConfigFileKind::AgentsMd,
            name.to_owned(),
        ));
    }
    for folder in agents_folders(project) {
        let skills = folder.join("skills");
        listing.skills(&skills, &skills, 0, files);
        for (path, name) in plain_files(&folder.join("rules")) {
            if extension(&name).as_deref() == Some("md") {
                let stem = name[..name.len() - ".md".len()].to_owned();
                files.extend(listing.file(&path, ConfigFileKind::Rule, stem));
            }
        }
        files.extend(listing.file(
            &folder.join(MCP_FILE),
            ConfigFileKind::Mcp,
            MCP_FILE.to_owned(),
        ));
        files.extend(listing.file(
            &folder.join(HOOKS_FILE),
            ConfigFileKind::Hook,
            HOOKS_FILE.to_owned(),
        ));
    }
}

/// The `.agents` folders `project` holds, under each name agy reads, that
/// are folders and not links.
fn agents_folders(project: &Path) -> Vec<PathBuf> {
    AGENTS_FOLDERS
        .iter()
        .map(|name| project.join(name))
        .filter(|folder| std::fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_dir()))
        .collect()
}

/// The files directly in `dir` that are files, not links or folders, with
/// their names.
fn plain_files(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|item| item.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|item| (item.path(), item.file_name().to_string_lossy().into_owned()))
        .collect()
}

/// Whether `path` is a plugin's sign-in or one of the agent's credentials:
/// listed nowhere and never opened.
fn is_secret(credentials: &[PathBuf], path: &Path) -> bool {
    is_credential(credentials, path)
        || path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(PLUGIN_AUTH))
}

struct Listing<'a> {
    base: &'a Path,
    credentials: &'a [PathBuf],
}

impl Listing<'_> {
    /// `path` as a row of `kind` named `name`, a skill's or rule's
    /// description read from its head; `None` when it is not a file or is a
    /// secret.
    fn file(&self, path: &Path, kind: ConfigFileKind, name: String) -> Option<ConfigFile> {
        let meta = std::fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || is_secret(self.credentials, path) {
            return None;
        }
        let file_name = path.file_name()?.to_string_lossy().into_owned();
        let binary = !extension(&file_name).is_some_and(|ext| TEXT_EXT.contains(&ext.as_str()));
        let description = match kind {
            ConfigFileKind::Skill | ConfigFileKind::Rule if !binary => {
                frontmatter_field(&read_head(path), "description")
            }
            _ => None,
        };
        let rel = parts(self.base, path).join("/");
        Some(entry(path, rel, kind, name, &meta, description, binary))
    }

    /// A skills folder: each `SKILL.md` as its folder's skill, every other
    /// file as what its skill bundles. Hidden folders and links are not
    /// walked into.
    fn skills(&self, root: &Path, dir: &Path, depth: usize, files: &mut Vec<ConfigFile>) {
        if depth > MAX_DEPTH {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for item in entries.flatten() {
            let Ok(kind) = item.file_type() else {
                continue;
            };
            let path = item.path();
            let name = item.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                if !name.starts_with('.') {
                    self.skills(root, &path, depth + 1, files);
                }
                continue;
            }
            if !kind.is_file() || depth == 0 {
                continue;
            }
            let inside = parts(root, &path);
            let (kind, label) = if name.eq_ignore_ascii_case("SKILL.md") {
                let folder = inside.len().checked_sub(2).map_or("", |at| &inside[at]);
                (ConfigFileKind::Skill, folder.to_owned())
            } else {
                (ConfigFileKind::Other, inside.join("/"))
            };
            files.extend(self.file(&path, kind, label));
        }
    }
}

/// A shown setting's value: a scalar, kept as JSON; anything else is
/// skipped as it is read and not kept.
#[derive(Debug, Clone, PartialEq)]
struct Scalar(Option<serde_json::Value>);

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Visit;
        impl<'de> serde::de::Visitor<'de> for Visit {
            type Value = Scalar;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_bool<E>(self, value: bool) -> std::result::Result<Scalar, E> {
                Ok(Scalar(Some(value.into())))
            }
            fn visit_i64<E>(self, value: i64) -> std::result::Result<Scalar, E> {
                Ok(Scalar(Some(value.into())))
            }
            fn visit_u64<E>(self, value: u64) -> std::result::Result<Scalar, E> {
                Ok(Scalar(Some(value.into())))
            }
            fn visit_f64<E>(self, value: f64) -> std::result::Result<Scalar, E> {
                Ok(Scalar(Some(value.into())))
            }
            fn visit_str<E>(self, value: &str) -> std::result::Result<Scalar, E> {
                Ok(Scalar(Some(value.into())))
            }
            fn visit_unit<E>(self) -> std::result::Result<Scalar, E> {
                Ok(Scalar(None))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Scalar, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Scalar(None))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Scalar, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Scalar(None))
            }
        }
        deserializer.deserialize_any(Visit)
    }
}

/// What is kept of `settings.json`: the [`SHOWN_SETTINGS`], and nothing
/// else is kept as it is parsed.
#[derive(Debug, Default, Deserialize)]
struct ShownSettings {
    #[serde(rename = "agentMode")]
    agent_mode: Option<Scalar>,
    #[serde(rename = "agentViewOnStart")]
    agent_view_on_start: Option<Scalar>,
    #[serde(rename = "sharedServer")]
    shared_server: Option<Scalar>,
    #[serde(rename = "showFeedbackSurvey")]
    show_feedback_survey: Option<Scalar>,
    #[serde(rename = "showTips")]
    show_tips: Option<Scalar>,
}

impl ShownSettings {
    /// Each shown setting there, by name, its value as JSON text.
    fn values(self) -> Vec<(String, String)> {
        [
            self.agent_mode,
            self.agent_view_on_start,
            self.shared_server,
            self.show_feedback_survey,
            self.show_tips,
        ]
        .into_iter()
        .zip(SHOWN_SETTINGS)
        .filter_map(|(value, key)| Some((key.to_owned(), value?.0?.to_string())))
        .collect()
    }
}

/// A server's text field: a string is kept, anything else is skipped as it
/// is read.
fn text_only<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    Ok(match Scalar::deserialize(deserializer)?.0 {
        Some(serde_json::Value::String(text)) => Some(text),
        _ => None,
    })
}

/// What is kept of one MCP server: how it is reached. Its `headers`, `env`
/// and `args` have no field here, so they are skipped as they are read.
#[derive(Debug, Default, Deserialize)]
struct ServerEntry {
    #[serde(default, deserialize_with = "text_only")]
    command: Option<String>,
    #[serde(default, deserialize_with = "text_only")]
    url: Option<String>,
    #[serde(default, rename = "serverUrl", deserialize_with = "text_only")]
    server_url: Option<String>,
}

/// What is kept of `mcp_config.json`: its servers, by name.
#[derive(Debug, Default, Deserialize)]
struct McpFile {
    #[serde(default, rename = "mcpServers")]
    servers: BTreeMap<String, ServerEntry>,
}

/// A JSON file parsed into `T`: `Ok(None)` when it is not there, `Err` with
/// the reason when it is there and not what agy reads.
fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> std::result::Result<Option<T>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|err| err.to_string()),
        Err(_) => Ok(None),
    }
}

/// What Enter does during a turn, of `settings.json`.
#[derive(Debug, Default, Deserialize)]
struct Entering {
    #[serde(default, rename = "queuedMessages", deserialize_with = "text_only")]
    queued_messages: Option<String>,
}

/// Whether the user has set agy to give what is entered during a turn to that
/// turn. By default agy keeps it until the turn ends, and one whose settings
/// cannot be read is taken to be set so.
pub(super) fn enter_gives_at_once(state_dir: &Path) -> bool {
    read_json::<Entering>(&state_dir.join(SETTINGS_FILE))
        .ok()
        .flatten()
        .and_then(|settings| settings.queued_messages)
        .is_some_and(|set| set == "send-immediately")
}

/// The rules the user has saved in agy's own settings, their "always allow"
/// and "always deny" answers among them, each as agy spelled it. They name
/// the user's folders and commands, so there is no `Debug` to print them by.
#[derive(Default)]
pub struct SavedPermissions {
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

/// What a launch keeps of `settings.json`: `permissions`, and nothing else is
/// kept as it is parsed.
#[derive(Deserialize)]
struct Permitted {
    permissions: Option<serde_json::Value>,
}

/// The rules the user has saved in the `settings.json` of `state_dir`: none
/// where there is no such file, and `None` when it is there and does not
/// read. A list that is not one of texts is no list.
pub(super) fn saved_permissions(state_dir: &Path) -> Option<SavedPermissions> {
    let text = match std::fs::read_to_string(state_dir.join(SETTINGS_FILE)) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Some(SavedPermissions::default());
        }
        Err(_) => return None,
    };
    let permissions = serde_json::from_str::<Permitted>(&text).ok()?.permissions;
    let list = |name: &str| -> Vec<String> {
        permissions
            .as_ref()
            .and_then(|permissions| permissions.get(name))
            .and_then(|list| Vec::deserialize(list).ok())
            .unwrap_or_default()
    };
    Some(SavedPermissions {
        allow: list("allow"),
        deny: list("deny"),
    })
}

/// The user's `settings.json`, as a layer holding only what may be shown.
struct Layer {
    file: PathBuf,
    exists: bool,
    error: Option<String>,
    values: Vec<(String, String)>,
}

impl Layer {
    fn load(file: PathBuf) -> Self {
        let (settings, error) = match read_json::<ShownSettings>(&file) {
            Ok(settings) => (settings, None),
            Err(error) => (None, Some(error)),
        };
        let exists = settings.is_some() || error.is_some();
        Self {
            file,
            exists,
            error,
            values: settings.map(ShownSettings::values).unwrap_or_default(),
        }
    }
}

fn settings_of(layer: &Layer) -> Vec<EffectiveSetting> {
    let mut settings: Vec<EffectiveSetting> = layer
        .values
        .iter()
        .map(|(key, value)| {
            let candidate = SettingCandidate {
                layer: SettingsLayerKind::User,
                file: layer.file.display().to_string(),
                value: value.clone(),
            };
            EffectiveSetting {
                key: key.clone(),
                value: value.clone(),
                winner: SettingsLayerKind::User,
                winner_file: candidate.file.clone(),
                overridden: false,
                candidates: vec![candidate],
            }
        })
        .collect();
    settings.sort_by(|a, b| compare_names(&a.key, &b.key));
    settings
}

/// The folders agy's own walk reads from `cwd`: `cwd`, then each above it
/// up to the repository's root.
fn walk(cwd: &Path) -> Vec<PathBuf> {
    let root = walk_root(cwd);
    let mut folders = Vec::new();
    for folder in cwd.ancestors() {
        folders.push(folder.to_path_buf());
        if folder == root {
            break;
        }
    }
    folders
}

/// The MCP servers of each folder's `mcp_config.json`, the nearest's first
/// and a later one of the same name shadowed by it, with a warning for a
/// file agy cannot read.
fn effective_mcp(folders: &[PathBuf], warnings: &mut Vec<String>) -> Vec<EffectiveMcpServer> {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut rows = Vec::new();
    for folder in folders {
        for agents in agents_folders(folder) {
            let file = agents.join(MCP_FILE);
            let servers = match read_json::<McpFile>(&file) {
                Ok(Some(parsed)) => parsed.servers,
                Ok(None) => continue,
                Err(error) => {
                    warnings.push(format!(
                        "{} is not valid JSON, so agy will not load its servers: {error}",
                        file.display()
                    ));
                    continue;
                }
            };
            for (name, server) in servers {
                let shown = file.display().to_string();
                let shadowed_by = seen.get(&name).cloned();
                seen.entry(name.clone()).or_insert_with(|| shown.clone());
                let url = server.url.or(server.server_url);
                let mut config = serde_json::Map::new();
                if let Some(command) = &server.command {
                    config.insert("command".to_owned(), command.clone().into());
                }
                if let Some(url) = &url {
                    config.insert("url".to_owned(), url.clone().into());
                }
                rows.push(EffectiveMcpServer {
                    name,
                    scope: McpScope::Project,
                    file: shown,
                    config: serde_json::to_string_pretty(&config).unwrap_or_default(),
                    transport: if url.is_some() { "http" } else { "stdio" }.to_owned(),
                    approved: None,
                    approved_by: None,
                    shadowed_by,
                });
            }
        }
    }
    rows.sort_by(|a, b| compare_names(&a.name, &b.name).then_with(|| a.file.cmp(&b.file)));
    rows
}

fn entry_of(file: &ConfigFile, source: EffectiveSource, origin: &Path) -> EffectiveEntry {
    EffectiveEntry {
        invocation: file.name.clone(),
        name: file.name.clone(),
        source,
        namespace: None,
        origin: origin.display().to_string(),
        path: file.path.clone(),
        description: file.description.clone(),
    }
}

fn file_bytes(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|meta| meta.len())
}

/// The folders [`effective_view`] finds `input`'s skills in, there or not.
pub(super) fn skill_folders(input: &EffectiveInput) -> Vec<PathBuf> {
    walk(&normalize(&input.cwd))
        .into_iter()
        .chain(input.overlays.iter().map(|path| normalize(path)))
        .flat_map(|folder| AGENTS_FOLDERS.map(|name| folder.join(name).join("skills")))
        .collect()
}

/// The skills a project folder holds, as its listing has them.
fn skills_in(folder: &Path, credentials: &[PathBuf]) -> Vec<ConfigFile> {
    let mut listed = Vec::new();
    list_project(folder, credentials, &mut listed);
    listed.retain(|file| file.kind == ConfigFileKind::Skill);
    listed
}

/// What an agy launch for `input` would be given: the skills of every
/// folder agy walks from the working folder to the repository's root, and
/// each overlay's that the walk does not reach; the `AGENTS.md` and
/// `GEMINI.md` of the same folders, outermost first; the settings shown of
/// the user's `settings.json`; and the MCP servers of the walk's
/// `mcp_config.json` files.
pub(super) fn effective_view(
    backend: &AntigravityBackend,
    input: &EffectiveInput,
) -> EffectiveView {
    let state_dir = normalize(&backend.settings().state_dir);
    let credentials = backend.credential_paths();
    let cwd = normalize(&input.cwd);
    let folders = walk(&cwd);
    let mut warnings = Vec::new();

    let mut overlay_paths: Vec<PathBuf> = Vec::new();
    for path in input.overlays.iter().map(|path| normalize(path)) {
        if !overlay_paths.contains(&path) {
            overlay_paths.push(path);
        }
    }
    let names = project_names(&overlay_paths);

    let mut skills = Vec::new();
    for folder in &folders {
        for file in skills_in(folder, &credentials) {
            skills.push(entry_of(&file, EffectiveSource::Cwd, folder));
        }
    }
    let walked = |path: &Path| folders.iter().any(|folder| same_folder(folder, path));

    let mut overlays = Vec::new();
    for (index, path) in overlay_paths.iter().enumerate() {
        let name = names.get(index).cloned().unwrap_or_default();
        let shown = path.display().to_string();
        let exists = path.is_dir();
        let mut count = 0;
        if !exists {
            warnings.push(format!("{shown} is not on disk."));
        } else if !walked(path) {
            for file in skills_in(path, &credentials) {
                skills.push(entry_of(&file, EffectiveSource::Overlay, path));
                count += 1;
            }
        }
        overlays.push(EffectiveOverlay {
            name,
            project_path: shown,
            exists,
            skills: count,
            commands: 0,
            agents: 0,
            workflows: 0,
        });
    }
    skills.sort_by(|a, b| compare_names(&a.invocation, &b.invocation));

    let user = Layer::load(state_dir.join(SETTINGS_FILE));
    if let Some(error) = &user.error {
        warnings.push(format!(
            "{} is not valid JSON, so agy will not read its settings: {error}",
            user.file.display()
        ));
    }
    let settings_layers = vec![SettingsLayer {
        kind: SettingsLayerKind::User,
        file: user.file.display().to_string(),
        exists: user.exists,
        keys: u32::try_from(user.values.len()).unwrap_or(u32::MAX),
        error: user.error.clone(),
    }];

    // The walk's instructions, outermost first as agy reads them, then each
    // overlay's that the walk does not reach.
    let mut instructions = Vec::new();
    let mut add = |path: PathBuf, source: EffectiveSource, origin: &Path| {
        if let Some(bytes) = file_bytes(&path) {
            instructions.push(EffectiveInstruction {
                path: path.display().to_string(),
                source,
                bytes,
                origin: origin.display().to_string(),
            });
        }
    };
    for folder in folders.iter().rev() {
        for name in INSTRUCTION_FILES {
            add(folder.join(name), EffectiveSource::Cwd, folder);
        }
    }
    for overlay in overlay_paths.iter().filter(|path| path.is_dir()) {
        if !walked(overlay) && !is_same_or_ancestor(overlay, &cwd) {
            for name in INSTRUCTION_FILES {
                add(overlay.join(name), EffectiveSource::Overlay, overlay);
            }
        }
    }

    EffectiveView {
        cwd: cwd.display().to_string(),
        profile_id: input.profile_id,
        profile_name: input.profile_name.clone(),
        overlays,
        skills,
        commands: Vec::new(),
        agents: Vec::new(),
        workflows: Vec::new(),
        shared_names: Vec::new(),
        settings: settings_of(&user),
        mcp_servers: effective_mcp(&folders, &mut warnings),
        settings_layers,
        instructions,
        warnings,
        computed_at: now_iso(),
    }
}

/// Where a file of agy's state root goes in a project agy reads: nowhere.
/// Its `settings.json` is kept out ([`kept_out`]), its key bindings are the
/// user's own, and nothing else there is configuration.
pub(super) fn in_project(_rel_path: &str) -> Option<String> {
    None
}

/// Why a file of agy's state root is never copied out of it.
pub(super) fn kept_out(rel_path: &str) -> Option<&'static str> {
    (rel_path == SETTINGS_FILE)
        .then_some("settings.json was left out, because it can hold secrets.")
}

/// Why a file of a project is never copied into a template: an
/// `mcp_config.json`, whose servers' headers and environment can hold
/// tokens.
pub(super) fn kept_out_of_project(rel_path: &str) -> Option<&'static str> {
    let (folder, name) = rel_path.split_once('/')?;
    let is_agents = AGENTS_FOLDERS
        .iter()
        .any(|agents| agents.eq_ignore_ascii_case(folder));
    (is_agents && name.eq_ignore_ascii_case(MCP_FILE))
        .then_some("mcp_config.json was left out, because it can hold secrets.")
}

#[cfg(test)]
mod tests;
