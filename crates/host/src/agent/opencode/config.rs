//! OpenCode's config files, read and never written, and what a launch on
//! OpenCode would be given of them.
//!
//! OpenCode keeps its config in `~/.config/opencode`, apart from its database
//! and sign-ins. Only the places that hold configuration are listed: its
//! `AGENTS.md`, `opencode.json` and `opencode.jsonc`, the screen's `cli.json`,
//! agents (`agents/`, and the older `agent/`, `modes/` and `mode/`), commands
//! (`commands/`, `command/`), skills (`skills/`, `skill/`) and plugins. A
//! project holds its `AGENTS.md` and `CLAUDE.md`, the config files at its top,
//! the shared `.agents/skills` and `.claude/skills`, and the same in its
//! `.opencode`. Links are not followed, and a credential (`auth.json`,
//! `service.json`, the database) is neither listed nor opened.
//!
//! A config file can hold secrets anywhere: a provider's key, a server's
//! headers and environment. So what is shown of one is chosen as it is parsed,
//! by an allow-list: the settings in [`SHOWN_SETTINGS`] and of an MCP server
//! its name with its program or `url`. For the same reason no config file is
//! copied into a template, from OpenCode's folder or from a project.

use std::path::{Path, PathBuf};

use floti_protocol::channels::workspace::{
    ConfigFile, ConfigFileKind, EffectiveEntry, EffectiveInstruction, EffectiveMcpServer,
    EffectiveOverlay, EffectiveSetting, EffectiveSource, EffectiveView, McpScope, SettingCandidate,
    SettingsLayer, SettingsLayerKind,
};
use serde_json::Value;

use super::OpenCodeBackend;
use crate::agent::AgentBackend;
use crate::agent::config_listing::{
    TEXT_EXT, entry, extension, frontmatter_field, is_credential, parts, read_head, sort_files,
};
use crate::agent::workspace::{is_same_or_ancestor, project_names};
use crate::agent_config::time::now_iso;
use crate::agent_config::{AgentConfig, EffectiveInput, compare_names, normalize};
use crate::{Error, Result};

/// The config files of one folder, the one whose values stand first.
const CONFIG_FILES: [&str; 2] = ["opencode.jsonc", "opencode.json"];

/// The screen's own settings, in OpenCode's folder only.
const SCREEN_FILE: &str = "cli.json";

/// OpenCode's folder in a project.
const PROJECT_FOLDER: &str = ".opencode";

/// Deep enough for a skill's bundled files, shallow enough to end.
const MAX_DEPTH: usize = 8;

/// The settings shown of a config file, by their dotted path: those that hold
/// no secret and name nothing of the user's machine.
const SHOWN_SETTINGS: &[&str] = &[
    "agents.compaction.model",
    "agents.title.model",
    "autoupdate",
    "compaction.auto",
    "compaction.prune",
    "default_agent",
    "formatter",
    "lsp",
    "model",
    "share",
    "small_model",
    "snapshot",
    "snapshots",
    "update",
];

impl OpenCodeBackend {
    /// Where OpenCode keeps its config, which its own screen edits.
    pub(super) fn own_config(&self) -> AgentConfig {
        let config_dir = self.settings.config_dir.clone();
        let global_config = CONFIG_FILES
            .iter()
            .map(|name| config_dir.join(name))
            .find(|path| path.is_file())
            .unwrap_or_else(|| config_dir.join("opencode.json"));
        AgentConfig {
            config_dir,
            global_config,
            own_commands: ["/mcps", "/plugins", "/settings"]
                .map(str::to_owned)
                .to_vec(),
        }
    }
}

/// The user's config files, then `project`'s. A config folder that is not
/// there lists nothing; one that cannot be read is an error.
pub(super) fn config_files(
    config_dir: &Path,
    project: Option<&Path>,
    credentials: &[PathBuf],
) -> Result<Vec<ConfigFile>> {
    let mut files = match std::fs::read_dir(config_dir) {
        Ok(_) => user_files(config_dir, credentials),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(source) => return Err(Error::path("list", config_dir, source)),
    };
    if let Some(project) = project {
        files.extend(project_files(project, credentials));
    }
    sort_files(&mut files);
    Ok(files)
}

fn user_files(config_dir: &Path, credentials: &[PathBuf]) -> Vec<ConfigFile> {
    let mut listing = Listing::new(config_dir, credentials);
    listing.file_of(
        &config_dir.join("AGENTS.md"),
        ConfigFileKind::AgentsMd,
        "AGENTS.md",
    );
    listing.file_of(
        &config_dir.join(SCREEN_FILE),
        ConfigFileKind::Settings,
        SCREEN_FILE,
    );
    listing.own(config_dir);
    listing.files
}

fn project_files(project: &Path, credentials: &[PathBuf]) -> Vec<ConfigFile> {
    let mut listing = Listing::new(project, credentials);
    for (name, kind) in [
        ("AGENTS.md", ConfigFileKind::AgentsMd),
        ("CLAUDE.md", ConfigFileKind::ClaudeMd),
    ] {
        listing.file_of(&project.join(name), kind, name);
    }
    for shared in [".agents", ".claude"] {
        listing.skills(&project.join(shared).join("skills"));
    }
    listing.config(project);
    listing.own(&project.join(PROJECT_FOLDER));
    listing.files
}

/// The files of one scope, each named by its path from `base`.
struct Listing<'a> {
    base: &'a Path,
    credentials: &'a [PathBuf],
    files: Vec<ConfigFile>,
}

impl<'a> Listing<'a> {
    fn new(base: &'a Path, credentials: &'a [PathBuf]) -> Self {
        Self {
            base,
            credentials,
            files: Vec::new(),
        }
    }

    /// The config files of `folder`.
    fn config(&mut self, folder: &Path) {
        for name in CONFIG_FILES {
            self.file_of(&folder.join(name), ConfigFileKind::Settings, name);
        }
    }

    /// What OpenCode reads of `folder`, its own or a project's `.opencode`.
    fn own(&mut self, folder: &Path) {
        self.config(folder);
        for (name, deep) in [
            ("agents", true),
            ("agent", true),
            ("modes", false),
            ("mode", false),
        ] {
            self.markdown(&folder.join(name), ConfigFileKind::Agent, deep);
        }
        for name in ["commands", "command"] {
            self.markdown(&folder.join(name), ConfigFileKind::Command, true);
        }
        for name in ["skills", "skill"] {
            self.skills(&folder.join(name));
        }
        let plugins = folder.join("plugins");
        for path in files_below(&plugins, 0) {
            let name = parts(&plugins, &path).join("/");
            self.file_of(&path, ConfigFileKind::Other, &name);
        }
    }

    /// The Markdown files of `root`, and of its folders where `deep`, each
    /// named by its path from there as OpenCode names it.
    fn markdown(&mut self, root: &Path, kind: ConfigFileKind, deep: bool) {
        for path in files_below(root, 0) {
            let mut inside = parts(root, &path);
            if !deep && inside.len() > 1 {
                continue;
            }
            let Some(last) = inside.last_mut() else {
                continue;
            };
            let Some(stem) = last.strip_suffix(".md").map(str::to_owned) else {
                continue;
            };
            *last = stem;
            self.file_of(&path, kind, &inside.join("/"));
        }
    }

    /// Each `SKILL.md` under `root` as its folder's skill, a Markdown file at
    /// its top as a skill of its own, and every other file as what a skill
    /// bundles.
    fn skills(&mut self, root: &Path) {
        for path in files_below(root, 0) {
            let inside = parts(root, &path);
            let (kind, name) = match inside.as_slice() {
                [folders @ .., file] if file == "SKILL.md" && !folders.is_empty() => {
                    (ConfigFileKind::Skill, folders.join("/"))
                }
                [file] if file.ends_with(".md") => (
                    ConfigFileKind::Skill,
                    file.trim_end_matches(".md").to_owned(),
                ),
                _ => (ConfigFileKind::Other, inside.join("/")),
            };
            self.file_of(&path, kind, &name);
        }
    }

    /// Lists `path` when it is a file, its description read from its head
    /// where its kind carries one. An agent that names itself is named so.
    fn file_of(&mut self, path: &Path, kind: ConfigFileKind, name: &str) {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return;
        };
        if !meta.is_file() || is_credential(self.credentials, path) {
            return;
        }
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let binary =
            !extension(&file_name).is_some_and(|extension| TEXT_EXT.contains(&extension.as_str()));
        let described = matches!(
            kind,
            ConfigFileKind::Skill | ConfigFileKind::Command | ConfigFileKind::Agent
        ) && !binary;
        let head = if described {
            read_head(path)
        } else {
            String::new()
        };
        let name = (kind == ConfigFileKind::Agent)
            .then(|| frontmatter_field(&head, "name"))
            .flatten()
            .unwrap_or_else(|| name.to_owned());
        let description = frontmatter_field(&head, "description");
        let rel = parts(self.base, path).join("/");
        self.files
            .push(entry(path, rel, kind, name, &meta, description, binary));
    }
}

/// The files under `dir`, in folders neither hidden nor a plugin's installed
/// modules. Links are left out.
fn files_below(dir: &Path, depth: usize) -> Vec<PathBuf> {
    // A folder that is itself a link is not walked into either.
    if depth == 0 && !std::fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir()) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for item in entries.flatten() {
        let Ok(kind) = item.file_type() else {
            continue;
        };
        if kind.is_file() {
            files.push(item.path());
        } else if kind.is_dir() && depth < MAX_DEPTH {
            let name = item.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with('.') && name != "node_modules" {
                files.extend(files_below(&item.path(), depth + 1));
            }
        }
    }
    files
}

/// `text`, which may hold comments and a comma after a last item as
/// OpenCode's config files may, as plain JSON. A comment is blanked and keeps
/// its line breaks, so that a parser's line is the file's.
pub(super) fn plain_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    // Where the last comma stands in `out`, with nothing but blanks and
    // comments since.
    let mut comma = None;
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            match c {
                '\\' => out.extend(chars.next()),
                '"' => quoted = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|&c| c != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut star = false;
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                    } else if star && c == '/' {
                        break;
                    }
                    star = c == '*';
                }
                out.push(' ');
            }
            _ => {
                if matches!(c, '}' | ']')
                    && let Some(at) = comma
                {
                    out.replace_range(at..=at, " ");
                }
                if !c.is_whitespace() {
                    comma = (c == ',').then_some(out.len());
                }
                quoted = c == '"';
                out.push(c);
            }
        }
    }
    out
}

/// How one MCP server is reached: nothing else of it is kept.
struct Server {
    name: String,
    command: Option<String>,
    url: Option<String>,
}

/// One config file, holding only what may be shown from the moment it is
/// parsed.
struct Layer {
    kind: SettingsLayerKind,
    file: PathBuf,
    exists: bool,
    error: Option<String>,
    values: Vec<(&'static str, String)>,
    servers: Vec<Server>,
    instructions: Vec<String>,
}

impl Layer {
    fn load(kind: SettingsLayerKind, file: PathBuf) -> Self {
        let (config, exists, error) = match std::fs::read_to_string(&file) {
            Ok(text) => match serde_json::from_str::<Value>(&plain_json(&text)) {
                Ok(config) => (config, true, None),
                // The parser's words name a place, never what is there.
                Err(error) => (Value::Null, true, Some(error.to_string())),
            },
            Err(_) => (Value::Null, false, None),
        };
        let values = SHOWN_SETTINGS
            .iter()
            .filter_map(|key| {
                let value = key.split('.').try_fold(&config, |at, part| at.get(part))?;
                (!value.is_object() && !value.is_array() && !value.is_null())
                    .then(|| (*key, value.to_string()))
            })
            .collect();
        let instructions = config
            .get("instructions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        Self {
            kind,
            file,
            exists,
            error,
            values,
            servers: servers_of(&config),
            instructions,
        }
    }
}

/// The servers `config` names, under `mcp.servers` or, as version 1 wrote
/// them, under `mcp` itself. An entry that only switches one on or off is no
/// server of its own.
fn servers_of(config: &Value) -> Vec<Server> {
    let Some(mcp) = config.get("mcp").and_then(Value::as_object) else {
        return Vec::new();
    };
    let named = mcp.get("servers").and_then(Value::as_object);
    let older = mcp
        .iter()
        .filter(|(name, server)| *name != "servers" || server.get("type").is_some());
    older
        .chain(named.into_iter().flatten())
        .filter_map(|(name, server)| {
            let command = server.get("command").and_then(|command| {
                command
                    .as_str()
                    .or_else(|| command.get(0).and_then(Value::as_str))
                    .map(str::to_owned)
            });
            let url = server.get("url").and_then(Value::as_str).map(str::to_owned);
            (command.is_some() || url.is_some()).then(|| Server {
                name: name.clone(),
                command,
                url,
            })
        })
        .collect()
}

/// The config files a session in `cwd` reads, the one whose values stand
/// first: the project's `.opencode`, the project's top, then the user's. A
/// scope without any is shown by the file it would have.
fn layers(cwd: &Path, config_dir: &Path) -> Vec<Layer> {
    let mut layers = Vec::new();
    for (kind, folders) in [
        (
            SettingsLayerKind::Project,
            vec![cwd.join(PROJECT_FOLDER), cwd.to_path_buf()],
        ),
        (SettingsLayerKind::User, vec![config_dir.to_path_buf()]),
    ] {
        let there: Vec<PathBuf> = folders
            .iter()
            .flat_map(|folder| CONFIG_FILES.map(|name| folder.join(name)))
            .filter(|file| file.is_file())
            .collect();
        if there.is_empty() {
            let usual = folders.last().map(|folder| folder.join("opencode.json"));
            layers.extend(usual.map(|file| Layer::load(kind, file)));
        } else {
            layers.extend(there.into_iter().map(|file| Layer::load(kind, file)));
        }
    }
    layers
}

/// Each setting shown, the first layer that has it winning.
fn resolve_settings(layers: &[Layer]) -> Vec<EffectiveSetting> {
    SHOWN_SETTINGS
        .iter()
        .filter_map(|key| {
            let candidates: Vec<SettingCandidate> = layers
                .iter()
                .filter_map(|layer| {
                    let (_, value) = layer.values.iter().find(|(name, _)| name == key)?;
                    Some(SettingCandidate {
                        layer: layer.kind,
                        file: layer.file.display().to_string(),
                        value: value.clone(),
                    })
                })
                .collect();
            let winner = candidates.first()?.clone();
            Some(EffectiveSetting {
                key: (*key).to_owned(),
                overridden: candidates.iter().any(|each| each.value != winner.value),
                value: winner.value,
                winner: winner.layer,
                winner_file: winner.file,
                candidates,
            })
        })
        .collect()
}

/// Every server the layers name, one of a name already taken shadowed.
fn effective_mcp(layers: &[Layer]) -> Vec<EffectiveMcpServer> {
    let mut rows: Vec<EffectiveMcpServer> = Vec::new();
    for layer in layers {
        let scope = match layer.kind {
            SettingsLayerKind::User => McpScope::User,
            _ => McpScope::Project,
        };
        for server in &layer.servers {
            let shadowed_by = rows.iter().find(|row| row.name == server.name).map(|row| {
                match row.scope {
                    McpScope::Project => "project",
                    McpScope::User | McpScope::Local => "user",
                }
                .to_owned()
            });
            let mut config = serde_json::Map::new();
            for (key, value) in [("command", &server.command), ("url", &server.url)] {
                if let Some(value) = value {
                    config.insert(key.to_owned(), value.clone().into());
                }
            }
            rows.push(EffectiveMcpServer {
                name: server.name.clone(),
                scope,
                file: layer.file.display().to_string(),
                config: serde_json::to_string_pretty(&config).unwrap_or_default(),
                transport: if server.url.is_some() {
                    "http"
                } else {
                    "stdio"
                }
                .to_owned(),
                approved: None,
                approved_by: None,
                shadowed_by,
            });
        }
    }
    // Stable, so the one that stands stays before those it shadows.
    rows.sort_by(|a, b| compare_names(&a.name, &b.name));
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

/// The instructions file OpenCode takes of `folder`.
fn instructions_in(folder: &Path) -> Option<PathBuf> {
    ["AGENTS.md", "CLAUDE.md"]
        .iter()
        .map(|name| folder.join(name))
        .find(|path| path.is_file())
}

/// A file a config's `instructions` names by itself, from `cwd` or the
/// user's `home`; `None` for a pattern or an address.
fn named_instruction(entry: &str, cwd: &Path, home: &Path) -> Option<PathBuf> {
    if entry.contains(['*', '?', '{']) || entry.contains("://") {
        return None;
    }
    let path = match entry.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => cwd.join(entry),
    };
    Some(normalize(&path))
}

/// What an OpenCode launch for `input` would be given: the user's skills,
/// commands and agents; the working folder's; each overlay's shared skills;
/// the settings and MCP servers of the folder's config files and the user's;
/// and the instructions OpenCode reads itself, then each overlay's.
pub(super) fn effective_view(backend: &OpenCodeBackend, input: &EffectiveInput) -> EffectiveView {
    let config_dir = normalize(&backend.settings.config_dir);
    let home = normalize(&backend.settings.home);
    let credentials = backend.credential_paths();
    let cwd = normalize(&input.cwd);
    let mut warnings = Vec::new();

    let mut overlay_paths: Vec<PathBuf> = Vec::new();
    for path in input.overlays.iter().map(|path| normalize(path)) {
        if !overlay_paths.contains(&path) {
            overlay_paths.push(path);
        }
    }

    let (mut skills, mut commands, mut agents) = (Vec::new(), Vec::new(), Vec::new());
    for (files, source, origin) in [
        (
            user_files(&config_dir, &credentials),
            EffectiveSource::User,
            &config_dir,
        ),
        (
            project_files(&cwd, &credentials),
            EffectiveSource::Cwd,
            &cwd,
        ),
    ] {
        for file in &files {
            let list = match file.kind {
                ConfigFileKind::Skill => &mut skills,
                ConfigFileKind::Command => &mut commands,
                ConfigFileKind::Agent => &mut agents,
                _ => continue,
            };
            list.push(entry_of(file, source, origin));
        }
    }

    let layers = layers(&cwd, &config_dir);
    for layer in &layers {
        if let Some(error) = &layer.error {
            warnings.push(format!(
                "OpenCode cannot read {}: {error}",
                layer.file.display()
            ));
        }
    }

    let mut instructions: Vec<EffectiveInstruction> = Vec::new();
    let mut add = |path: PathBuf, source: EffectiveSource, origin: &Path| {
        let shown = path.display().to_string();
        let Ok(meta) = std::fs::metadata(&path) else {
            return;
        };
        let taken = instructions.iter().any(|seen| seen.path == shown);
        if meta.is_file() && !taken && !is_credential(&credentials, &path) {
            instructions.push(EffectiveInstruction {
                path: shown,
                source,
                bytes: meta.len(),
                origin: origin.display().to_string(),
            });
        }
    };
    // Its own, or Claude Code's where it has none.
    let own = config_dir.join("AGENTS.md");
    if own.is_file() {
        add(own, EffectiveSource::User, &config_dir);
    } else {
        let claude = home.join(".claude");
        add(claude.join("CLAUDE.md"), EffectiveSource::User, &claude);
    }
    // From the user's folder down to the working one, or from the drive's top
    // for one that is elsewhere.
    let mut folders: Vec<&Path> = cwd
        .ancestors()
        .filter(|folder| !is_same_or_ancestor(&home, &cwd) || is_same_or_ancestor(&home, folder))
        .collect();
    folders.reverse();
    for folder in folders {
        if let Some(path) = instructions_in(folder) {
            add(path, EffectiveSource::Cwd, folder);
        }
    }
    for layer in layers.iter().rev() {
        let source = match layer.kind {
            SettingsLayerKind::User => EffectiveSource::User,
            _ => EffectiveSource::Cwd,
        };
        let base = if source == EffectiveSource::User {
            &config_dir
        } else {
            &cwd
        };
        for named in &layer.instructions {
            if let Some(path) = named_instruction(named, base, &home) {
                add(path, source, base);
            }
        }
    }

    let names = project_names(&overlay_paths);
    let mut overlays = Vec::new();
    for (path, name) in overlay_paths.iter().zip(names) {
        let shown = path.display().to_string();
        let exists = path.is_dir();
        let mut count = 0;
        if !exists {
            warnings.push(format!("{shown} is not on disk."));
        } else if !is_same_or_ancestor(path, &cwd) {
            let mut listing = Listing::new(path, &credentials);
            listing.skills(&path.join(".agents").join("skills"));
            for file in &listing.files {
                if file.kind == ConfigFileKind::Skill {
                    skills.push(entry_of(file, EffectiveSource::Overlay, path));
                    count += 1;
                }
            }
            if let Some(path_of) = instructions_in(path) {
                add(path_of, EffectiveSource::Overlay, path);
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
    for list in [&mut skills, &mut commands, &mut agents] {
        list.sort_by(|a, b| compare_names(&a.invocation, &b.invocation));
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
        shared_names: Vec::new(),
        settings: resolve_settings(&layers),
        mcp_servers: effective_mcp(&layers),
        settings_layers: layers
            .iter()
            .map(|layer| SettingsLayer {
                kind: layer.kind,
                file: layer.file.display().to_string(),
                exists: layer.exists,
                keys: u32::try_from(layer.values.len()).unwrap_or(u32::MAX),
                error: layer.error.clone(),
            })
            .collect(),
        instructions,
        warnings,
        computed_at: now_iso(),
    }
}

/// Where a file of OpenCode's folder goes in a project OpenCode reads: its
/// instructions at the top, its skills in the shared `.agents/skills`, and its
/// agents, commands and plugins in the project's `.opencode`.
pub(super) fn in_project(rel_path: &str) -> Option<String> {
    let (top, rest) = rel_path.split_once('/').unwrap_or((rel_path, ""));
    match (top, rest) {
        ("AGENTS.md", "") => Some(top.to_owned()),
        ("skills" | "skill", rest) if !rest.is_empty() => Some(format!(".agents/skills/{rest}")),
        ("agents" | "agent" | "modes" | "mode" | "commands" | "command" | "plugins", rest)
            if !rest.is_empty() =>
        {
            Some(format!("{PROJECT_FOLDER}/{rel_path}"))
        }
        _ => None,
    }
}

/// Why a file of OpenCode's folder is never copied out of it.
pub(super) fn kept_out(rel_path: &str) -> Option<&'static str> {
    CONFIG_FILES
        .iter()
        .any(|name| rel_path.eq_ignore_ascii_case(name))
        .then_some("OpenCode's config file was left out, because it can hold secrets.")
}

/// Why a file of a project is never copied into a template.
pub(super) fn kept_out_of_project(rel_path: &str) -> Option<&'static str> {
    let name = match rel_path.split_once('/') {
        Some((folder, name)) if folder.eq_ignore_ascii_case(PROJECT_FOLDER) => name,
        Some(_) => return None,
        None => rel_path,
    };
    kept_out(name)
}

#[cfg(test)]
mod tests;
