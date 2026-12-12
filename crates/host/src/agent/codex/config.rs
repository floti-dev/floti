//! Codex's config files, read and never written, and what a launch on Codex
//! would be given of them.
//!
//! Codex keeps its config in `$CODEX_HOME` (else `~/.codex`), beside its
//! databases, logs, sessions and credentials. Only the places that hold
//! configuration are listed, each named the way Codex addresses it: its
//! `AGENTS.md` (or `AGENTS.override.md`, read in its place), `config.toml`,
//! skills (`skills/<name>/SKILL.md`, Codex's own `.system` ones left out),
//! prompts (`prompts/<name>.md`, `/prompts:<name>`), agents
//! (`agents/<name>.toml`) and rules (`rules/*.rules`). A project holds its
//! `AGENTS.md`, the shared `.agents/skills`, and its own `.codex`: a
//! `config.toml`, agents and rules. Nothing else is walked, links are not
//! followed, and a credential (`auth.json`, `.sandbox-secrets`) is neither
//! listed nor opened.
//!
//! MCP servers are the `[mcp_servers.<name>]` tables of the user's
//! `config.toml` and of the project's `.codex/config.toml`, which Codex
//! loads only in a project the user trusted (`[projects."<folder>"]
//! trust_level = "trusted"` in the user's file). A server's environment,
//! headers and token are left out of what is shown of it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use floti_protocol::channels::workspace::{
    ConfigFile, ConfigFileKind, EffectiveEntry, EffectiveInstruction, EffectiveMcpServer,
    EffectiveOverlay, EffectiveSetting, EffectiveSource, EffectiveView, McpScope, SettingCandidate,
    SettingsLayer, SettingsLayerKind,
};
use toml::{Table, Value};

use super::CodexBackend;
use crate::agent::AgentBackend;
use crate::agent::config_listing::{
    TEXT_EXT, entry, extension, frontmatter_field, is_credential, parts, read_head, sort_files,
    strip_suffix_ci,
};
use crate::agent::workspace::{is_same_or_ancestor, project_names, same_folder};
use crate::agent_config::time::now_iso;
use crate::agent_config::{AgentConfig, EffectiveInput, compare_names, normalize};
use crate::{Error, Result};

impl CodexBackend {
    /// Where Codex keeps its config: its config folder, whose `config.toml`
    /// holds its MCP servers, which `codex mcp` edits.
    pub fn agent_config(&self) -> AgentConfig {
        let config_dir = self.settings().config_dir.clone();
        AgentConfig {
            global_config: config_dir.join(CONFIG_FILE),
            config_dir,
            own_commands: vec!["codex mcp".to_owned()],
        }
    }
}

const CONFIG_FILE: &str = "config.toml";

/// Deep enough for a skill's bundled files, shallow enough to end.
const MAX_DEPTH: usize = 8;

/// One place configuration is kept, by its path from the scope's folder.
enum Place {
    /// One file.
    File(&'static [&'static str], ConfigFileKind),
    /// Skill folders, each a `SKILL.md` with what it bundles.
    Skills(&'static [&'static str]),
    /// The files of one folder ending in `ext`, one entry each.
    Each {
        dir: &'static [&'static str],
        ext: &'static str,
        kind: ConfigFileKind,
    },
}

/// What the user's config folder holds, in Codex's shape.
const USER: &[Place] = &[
    Place::File(&["AGENTS.md"], ConfigFileKind::AgentsMd),
    Place::File(&["AGENTS.override.md"], ConfigFileKind::AgentsMd),
    Place::File(&[CONFIG_FILE], ConfigFileKind::Settings),
    Place::Skills(&["skills"]),
    Place::Each {
        dir: &["prompts"],
        ext: "md",
        kind: ConfigFileKind::Command,
    },
    Place::Each {
        dir: &["agents"],
        ext: "toml",
        kind: ConfigFileKind::Agent,
    },
    Place::Each {
        dir: &["rules"],
        ext: "rules",
        kind: ConfigFileKind::Rule,
    },
];

/// What a project holds for Codex.
const PROJECT: &[Place] = &[
    Place::File(&["AGENTS.md"], ConfigFileKind::AgentsMd),
    Place::File(&["AGENTS.override.md"], ConfigFileKind::AgentsMd),
    Place::Skills(&[".agents", "skills"]),
    Place::File(&[".codex", CONFIG_FILE], ConfigFileKind::Settings),
    Place::Each {
        dir: &[".codex", "agents"],
        ext: "toml",
        kind: ConfigFileKind::Agent,
    },
    Place::Each {
        dir: &[".codex", "rules"],
        ext: "rules",
        kind: ConfigFileKind::Rule,
    },
];

fn joined(base: &Path, segments: &[&str]) -> PathBuf {
    segments
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

/// The user's config files, then `project`'s. A config folder that is not
/// there lists nothing; one that cannot be read is an error.
pub(super) fn config_files(
    config_dir: &Path,
    project: Option<&Path>,
    credentials: &[PathBuf],
) -> Result<Vec<ConfigFile>> {
    let mut files = Vec::new();
    match std::fs::read_dir(config_dir) {
        Ok(_) => list(config_dir, USER, credentials, &mut files),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => return Err(Error::path("list", config_dir, source)),
    }
    if let Some(project) = project {
        list(project, PROJECT, credentials, &mut files);
    }
    sort_files(&mut files);
    Ok(files)
}

/// Every file of `places` under `base`.
fn list(base: &Path, places: &[Place], credentials: &[PathBuf], files: &mut Vec<ConfigFile>) {
    let listing = Listing { base, credentials };
    for place in places {
        match place {
            Place::File(segments, kind) => {
                let path = joined(base, segments);
                let name = segments.last().copied().unwrap_or_default().to_owned();
                if let Some(file) = listing.file(&path, *kind, name) {
                    files.push(file);
                }
            }
            Place::Skills(segments) => {
                let root = joined(base, segments);
                listing.skills(&root, &root, 0, files);
            }
            Place::Each { dir, ext, kind } => {
                let dir = joined(base, dir);
                for (path, name) in plain_files(&dir) {
                    if extension(&name).as_deref() != Some(ext) {
                        continue;
                    }
                    let stem = strip_suffix_ci(&name, &format!(".{ext}")).to_owned();
                    let name = match kind {
                        ConfigFileKind::Command => format!("prompts:{stem}"),
                        _ => stem,
                    };
                    if let Some(file) = listing.file(&path, *kind, name) {
                        files.push(file);
                    }
                }
            }
        }
    }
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

struct Listing<'a> {
    base: &'a Path,
    credentials: &'a [PathBuf],
}

impl Listing<'_> {
    /// `path` as a row of `kind` named `name`, its description read from its
    /// head where its kind carries one; `None` when it is not a file.
    fn file(&self, path: &Path, kind: ConfigFileKind, name: String) -> Option<ConfigFile> {
        let meta = std::fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || is_credential(self.credentials, path) {
            return None;
        }
        let file_name = path.file_name()?.to_string_lossy().into_owned();
        let binary = !extension(&file_name)
            .is_some_and(|ext| TEXT_EXT.contains(&ext.as_str()) || ext == "rules");
        let (name, description) = match kind {
            ConfigFileKind::Skill | ConfigFileKind::Command if !binary => {
                (name, frontmatter_field(&read_head(path), "description"))
            }
            ConfigFileKind::Agent if !binary => {
                let table = read_toml(path).ok().flatten();
                let field = |key: &str| {
                    table
                        .as_ref()
                        .and_then(|table| table.get(key))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(str::to_owned)
                };
                (field("name").unwrap_or(name), field("description"))
            }
            _ => (name, None),
        };
        let rel = parts(self.base, path).join("/");
        Some(entry(path, rel, kind, name, &meta, description, binary))
    }

    /// A skills folder: each `SKILL.md` as its folder's skill, every other
    /// file as what its skill bundles. Hidden folders (Codex's own
    /// `.system`) and links are not walked into.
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
            if let Some(file) = self.file(&path, kind, label) {
                files.push(file);
            }
        }
    }
}

/// A TOML file's table: `Ok(None)` when it is not there, `Err` with the
/// reason when it is there and not valid TOML.
fn read_toml(path: &Path) -> std::result::Result<Option<Table>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => text
            .parse::<Table>()
            .map(Some)
            .map_err(|err| err.to_string()),
        Err(_) => Ok(None),
    }
}

/// Keys whose values are secrets or the user's machine, never shown: a
/// server's environment, headers and token, and the tables `config.toml`
/// keeps of folders and providers.
const HIDDEN_KEYS: &[&str] = &[
    "env",
    "http_headers",
    "bearer_token",
    "experimental_bearer_token",
];
const HIDDEN_TABLES: &[&str] = &["mcp_servers", "projects", "model_providers"];

/// One `config.toml`, as a layer of settings.
struct Layer {
    kind: SettingsLayerKind,
    file: PathBuf,
    exists: bool,
    table: Option<Table>,
    error: Option<String>,
    /// Leaf path to the JSON of its value, in the file's order.
    values: Vec<(String, String)>,
}

impl Layer {
    fn load(kind: SettingsLayerKind, file: PathBuf) -> Self {
        let (table, error) = match read_toml(&file) {
            Ok(table) => (table, None),
            Err(error) => (None, Some(error)),
        };
        let mut values = Vec::new();
        if let Some(table) = &table {
            for (key, value) in table {
                if !HIDDEN_TABLES.contains(&key.as_str()) {
                    flatten(value, key, &mut values);
                }
            }
        }
        Self {
            kind,
            file,
            exists: table.is_some() || error.is_some(),
            table,
            error,
            values,
        }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    fn servers(&self) -> Vec<(&String, &Table)> {
        self.table
            .as_ref()
            .and_then(|table| table.get("mcp_servers"))
            .and_then(Value::as_table)
            .map(|servers| {
                servers
                    .iter()
                    .filter_map(|(name, server)| Some((name, server.as_table()?)))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Tables are descended into; an array is a leaf, as Codex takes a list
/// whole. A hidden key is left out with all it holds.
fn flatten(value: &Value, path: &str, into: &mut Vec<(String, String)>) {
    if path
        .rsplit('.')
        .next()
        .is_some_and(|key| HIDDEN_KEYS.contains(&key))
    {
        return;
    }
    match value {
        Value::Table(table) if !table.is_empty() => {
            for (key, child) in table {
                flatten(child, &format!("{path}.{key}"), into);
            }
        }
        _ => into.push((path.to_owned(), json_of(value).to_string())),
    }
}

fn json_of(value: &Value) -> serde_json::Value {
    match value {
        Value::String(text) => serde_json::Value::String(text.clone()),
        Value::Integer(number) => serde_json::Value::from(*number),
        Value::Float(number) => serde_json::Value::from(*number),
        Value::Boolean(flag) => serde_json::Value::Bool(*flag),
        Value::Datetime(at) => serde_json::Value::String(at.to_string()),
        Value::Array(items) => serde_json::Value::Array(items.iter().map(json_of).collect()),
        Value::Table(table) => serde_json::Value::Object(
            table
                .iter()
                .filter(|(key, _)| !HIDDEN_KEYS.contains(&key.as_str()))
                .map(|(key, child)| (key.clone(), json_of(child)))
                .collect(),
        ),
    }
}

/// A folder as `config.toml` keys `projects`: without the `\\?\` prefix,
/// separators folded to one, no trailing one, lowercase.
fn fold_key(path: &str) -> String {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let mut out = String::with_capacity(path.len());
    let mut last_was_separator = false;
    for c in path.chars() {
        if c == '/' || c == '\\' {
            if !last_was_separator {
                out.push('/');
            }
            last_was_separator = true;
        } else {
            out.extend(c.to_lowercase());
            last_was_separator = false;
        }
    }
    if out.ends_with('/') && out.len() > 1 {
        out.pop();
    }
    out
}

/// Whether the user's `config.toml` trusts `cwd`, the only folder whose
/// `.codex/config.toml` Codex loads.
fn trusted(user: &Layer, cwd: &Path) -> bool {
    let wanted = fold_key(&cwd.display().to_string());
    user.table
        .as_ref()
        .and_then(|table| table.get("projects"))
        .and_then(Value::as_table)
        .is_some_and(|projects| {
            projects.iter().any(|(folder, entry)| {
                fold_key(folder) == wanted
                    && entry.get("trust_level").and_then(Value::as_str) == Some("trusted")
            })
        })
}

/// Every MCP server a session in `cwd` could load: the project's, which
/// Codex loads only where the user trusted the folder, over the user's.
fn effective_mcp(project: &Layer, user: &Layer, cwd: &Path) -> Vec<EffectiveMcpServer> {
    let is_trusted = trusted(user, cwd);
    let mut seen: BTreeMap<String, McpScope> = BTreeMap::new();
    let mut rows = Vec::new();
    let scope_name = |scope: McpScope| match scope {
        McpScope::Project => "project",
        McpScope::User | McpScope::Local => "user",
    };
    for (layer, scope) in [(project, McpScope::Project), (user, McpScope::User)] {
        for (name, server) in layer.servers() {
            let shadowed_by = seen.get(name).map(|first| scope_name(*first).to_owned());
            seen.entry(name.clone()).or_insert(scope);
            let (approved, approved_by) = if scope == McpScope::Project {
                (
                    Some(is_trusted),
                    is_trusted.then(|| user.file.display().to_string()),
                )
            } else {
                (None, None)
            };
            let config = json_of(&Value::Table(server.clone()));
            rows.push(EffectiveMcpServer {
                name: name.clone(),
                scope,
                file: layer.file.display().to_string(),
                config: serde_json::to_string_pretty(&config).unwrap_or_default(),
                transport: if server.contains_key("url") {
                    "http".to_owned()
                } else {
                    "stdio".to_owned()
                },
                approved,
                approved_by,
                shadowed_by,
            });
        }
    }
    rows.sort_by(|a, b| {
        compare_names(&a.name, &b.name).then_with(|| scope_name(a.scope).cmp(scope_name(b.scope)))
    });
    rows
}

/// Each setting leaf, the project's over the user's.
fn resolve_settings(chain: &[&Layer]) -> Vec<EffectiveSetting> {
    let mut keys: Vec<&str> = chain
        .iter()
        .flat_map(|layer| layer.values.iter().map(|(key, _)| key.as_str()))
        .collect();
    keys.sort_by(|a, b| compare_names(a, b));
    keys.dedup();
    keys.into_iter()
        .filter_map(|key| {
            let candidates: Vec<SettingCandidate> = chain
                .iter()
                .filter_map(|layer| {
                    layer.get(key).map(|value| SettingCandidate {
                        layer: layer.kind,
                        file: layer.file.display().to_string(),
                        value: value.to_owned(),
                    })
                })
                .collect();
            let winner = candidates.first()?.clone();
            Some(EffectiveSetting {
                key: key.to_owned(),
                overridden: candidates.iter().any(|c| c.value != winner.value),
                value: winner.value,
                winner: winner.layer,
                winner_file: winner.file,
                candidates,
            })
        })
        .collect()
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

/// What a Codex launch for `input` would be given: the user's skills,
/// prompts and agents; the working folder's skills and agents; each
/// overlay's skills, which the launch indexes by name; the settings and MCP
/// servers of the user's `config.toml` and the folder's `.codex/config.toml`;
/// and the `AGENTS.md` files, in the order a session reads them.
pub(super) fn effective_view(backend: &CodexBackend, input: &EffectiveInput) -> EffectiveView {
    let config_dir = normalize(&backend.settings().config_dir);
    let credentials = backend.credential_paths();
    let cwd = normalize(&input.cwd);
    let mut warnings = Vec::new();

    let mut overlay_paths: Vec<PathBuf> = Vec::new();
    for path in input.overlays.iter().map(|path| normalize(path)) {
        if !overlay_paths.contains(&path) {
            overlay_paths.push(path);
        }
    }
    let names = project_names(&overlay_paths);

    let (mut skills, mut commands, mut agents) = (Vec::new(), Vec::new(), Vec::new());
    let mut user = Vec::new();
    if std::fs::read_dir(&config_dir).is_ok() {
        list(&config_dir, USER, &credentials, &mut user);
    }
    for file in &user {
        match file.kind {
            ConfigFileKind::Skill => {
                skills.push(entry_of(file, EffectiveSource::User, &config_dir))
            }
            ConfigFileKind::Command => {
                commands.push(entry_of(file, EffectiveSource::User, &config_dir));
            }
            ConfigFileKind::Agent => {
                agents.push(entry_of(file, EffectiveSource::User, &config_dir))
            }
            _ => {}
        }
    }
    let mut here = Vec::new();
    list(&cwd, PROJECT, &credentials, &mut here);
    for file in &here {
        match file.kind {
            ConfigFileKind::Skill => skills.push(entry_of(file, EffectiveSource::Cwd, &cwd)),
            ConfigFileKind::Agent => agents.push(entry_of(file, EffectiveSource::Cwd, &cwd)),
            _ => {}
        }
    }

    let mut overlays = Vec::new();
    for (index, path) in overlay_paths.iter().enumerate() {
        let name = names.get(index).cloned().unwrap_or_default();
        let shown = path.display().to_string();
        let exists = path.is_dir();
        let mut count = 0;
        if !exists {
            warnings.push(format!(
                "{shown} is not on disk, so nothing would be composed from it."
            ));
        } else if !same_folder(path, &cwd) {
            let mut listed = Vec::new();
            list(path, PROJECT, &credentials, &mut listed);
            for file in listed
                .iter()
                .filter(|file| file.kind == ConfigFileKind::Skill)
            {
                skills.push(entry_of(file, EffectiveSource::Overlay, path));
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

    let by_invocation =
        |a: &EffectiveEntry, b: &EffectiveEntry| compare_names(&a.invocation, &b.invocation);
    for list in [&mut skills, &mut commands, &mut agents] {
        list.sort_by(by_invocation);
    }
    let project_layer = Layer::load(
        SettingsLayerKind::Project,
        cwd.join(".codex").join(CONFIG_FILE),
    );
    let user_layer = Layer::load(SettingsLayerKind::User, config_dir.join(CONFIG_FILE));
    let chain = [&project_layer, &user_layer];
    for layer in chain {
        if let Some(error) = &layer.error {
            warnings.push(format!(
                "{} is not valid TOML, so Codex will not start with it: {error}",
                layer.file.display()
            ));
        }
    }
    let settings_layers = chain
        .iter()
        .map(|layer| SettingsLayer {
            kind: layer.kind,
            file: layer.file.display().to_string(),
            exists: layer.exists,
            keys: u32::try_from(layer.values.len()).unwrap_or(u32::MAX),
            error: layer.error.clone(),
        })
        .collect();

    // The user's instructions (its override in their place), then the
    // folder's, then each overlay's that the folder's walk does not reach.
    let mut instructions = Vec::new();
    let mut add = |path: PathBuf, source: EffectiveSource, origin: &Path| {
        if let Some(bytes) = file_bytes(&path) {
            instructions.push(EffectiveInstruction {
                path: path.display().to_string(),
                source,
                bytes,
                origin: origin.display().to_string(),
            });
            true
        } else {
            false
        }
    };
    if !add(
        config_dir.join("AGENTS.override.md"),
        EffectiveSource::User,
        &config_dir,
    ) {
        add(
            config_dir.join("AGENTS.md"),
            EffectiveSource::User,
            &config_dir,
        );
    }
    add(cwd.join("AGENTS.md"), EffectiveSource::Cwd, &cwd);
    for overlay in overlay_paths.iter().filter(|path| path.is_dir()) {
        if !is_same_or_ancestor(overlay, &cwd) {
            add(overlay.join("AGENTS.md"), EffectiveSource::Overlay, overlay);
        }
    }

    EffectiveView {
        cwd: cwd.display().to_string(),
        profile_id: input.profile_id,
        profile_name: input.profile_name.clone(),
        overlays,
        skills,
        commands,
        agents,
        workflows: Vec::new(),
        // Codex addresses each by its bare name: there are no prefixed
        // copies to map.
        shared_names: Vec::new(),
        settings: resolve_settings(&chain),
        mcp_servers: effective_mcp(&project_layer, &user_layer, &cwd),
        settings_layers,
        instructions,
        warnings,
        computed_at: now_iso(),
    }
}

/// Where a file of `$CODEX_HOME` goes in a project Codex reads: its
/// `AGENTS.md` at the top, its skills in the shared `.agents/skills`, and
/// its `config.toml`, agents and rules in the project's `.codex`. Its
/// prompts have no place in a project, and nothing else is configuration.
pub(super) fn in_project(rel_path: &str) -> Option<String> {
    let (top, rest) = rel_path.split_once('/').unwrap_or((rel_path, ""));
    match (top, rest) {
        ("AGENTS.md" | "AGENTS.override.md", "") => Some(top.to_owned()),
        (CONFIG_FILE, "") => Some(format!(".codex/{CONFIG_FILE}")),
        ("skills", rest) if !rest.is_empty() => Some(format!(".agents/skills/{rest}")),
        ("agents" | "rules", rest) if !rest.is_empty() => Some(format!(".codex/{rel_path}")),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
