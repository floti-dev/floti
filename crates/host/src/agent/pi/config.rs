//! Pi's config files, read and never written here, and what a launch on Pi
//! would be given of them. What the user changes on the Pi page is
//! [`super::setup`]'s.
//!
//! Pi keeps its config in its folder (`~/.pi/agent`) beside its sessions,
//! the packages it installed and its credentials. Only the places that hold
//! configuration are listed: its instructions (`AGENTS.md`, `SYSTEM.md`,
//! `APPEND_SYSTEM.md`), `settings.json`, `models.json`, `mcp.json`, skills,
//! prompts (`prompts/<name>.md`, `/<name>`), extensions and themes. A project
//! holds its instructions, the shared `.agents/skills`, and the same in its
//! `.pi`. Links are not followed, and a credential (`auth.json`,
//! `mcp-auth.json`) is neither listed nor opened.
//!
//! `mcp.json` can hold a server's headers and environment and `models.json`
//! a key, so neither is copied into a template, from Pi's folder or from a
//! project; nor are the user's own settings, whose proxy, commands and
//! packages can name a password. Of the settings only [`SHOWN_SETTINGS`] are
//! shown, and of a server only its name with its `command` or `url`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use floti_protocol::channels::workspace::{
    ConfigFile, ConfigFileKind, EffectiveEntry, EffectiveInstruction, EffectiveMcpServer,
    EffectiveOverlay, EffectiveSetting, EffectiveSource, EffectiveView, McpScope, SettingCandidate,
    SettingsLayer, SettingsLayerKind,
};
use serde::Deserialize;
use serde_json::Value;

use super::PiBackend;
use crate::agent::AgentBackend;
use crate::agent::config_listing::{
    TEXT_EXT, entry, extension, frontmatter_field, is_credential, parts, read_head, sort_files,
};
use crate::agent::workspace::{project_names, same_folder};
use crate::agent_config::time::now_iso;
use crate::agent_config::{AgentConfig, EffectiveInput, compare_names, normalize};
use crate::{Error, Result};

const SETTINGS_FILE: &str = "settings.json";
const MODELS_FILE: &str = "models.json";
const MCP_FILE: &str = "mcp.json";

/// Pi's folder in a project.
const PROJECT_FOLDER: &str = ".pi";

/// The names an instructions file goes by, in the order Pi takes one of a
/// folder.
const INSTRUCTIONS: [&str; 3] = ["AGENTS.override.md", "AGENTS.md", "CLAUDE.md"];

/// Deep enough for a skill's bundled files, shallow enough to end.
const MAX_DEPTH: usize = 8;

/// The settings shown of a `settings.json`, by their dotted path: those that
/// hold no secret and name nothing of the user's machine.
const SHOWN_SETTINGS: &[&str] = &[
    "branchSummary.skipPrompt",
    "cacheWarming",
    "codemode.mode",
    "compaction.enabled",
    "compaction.keepRecentTokens",
    "compaction.reserveTokens",
    "defaultModel",
    "defaultProjectTrust",
    "defaultProvider",
    "defaultThinkingLevel",
    "defaultTools",
    "enableSkillCommands",
    "enabledModels",
    "followUpMode",
    "hideThinkingBlock",
    "retry.enabled",
    "retry.maxRetries",
    "steeringMode",
    "theme",
    "transport",
    "tuiMode",
];

impl PiBackend {
    /// Where Pi keeps its config, whose `mcp.json` holds its MCP servers,
    /// which `pi mcp` edits.
    pub(super) fn own_config(&self) -> AgentConfig {
        let config_dir = self.settings().agent_dir.clone();
        AgentConfig {
            global_config: config_dir.join(MCP_FILE),
            config_dir,
            own_commands: vec!["pi config".to_owned(), "pi mcp".to_owned()],
        }
    }
}

/// The user's config files, then `project`'s. A folder of Pi's that is not
/// there lists nothing; one that cannot be read is an error.
pub(super) fn config_files(
    agent_dir: &Path,
    project: Option<&Path>,
    credentials: &[PathBuf],
) -> Result<Vec<ConfigFile>> {
    let mut files = match std::fs::read_dir(agent_dir) {
        Ok(_) => user_files(agent_dir, credentials),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(source) => return Err(Error::path("list", agent_dir, source)),
    };
    if let Some(project) = project {
        files.extend(project_files(project, credentials));
    }
    sort_files(&mut files);
    Ok(files)
}

fn user_files(agent_dir: &Path, credentials: &[PathBuf]) -> Vec<ConfigFile> {
    let mut listing = Listing::new(agent_dir, credentials);
    listing.instructions();
    listing.own(agent_dir);
    listing.files
}

fn project_files(project: &Path, credentials: &[PathBuf]) -> Vec<ConfigFile> {
    let mut listing = Listing::new(project, credentials);
    listing.instructions();
    listing.skills(&project.join(".agents").join("skills"));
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

    fn instructions(&mut self) {
        for (name, kind) in INSTRUCTIONS.into_iter().zip([
            ConfigFileKind::AgentsMd,
            ConfigFileKind::AgentsMd,
            ConfigFileKind::ClaudeMd,
        ]) {
            self.file(&self.base.join(name), kind, name.to_owned());
        }
    }

    /// What Pi reads of `folder`, its own or a project's `.pi`.
    fn own(&mut self, folder: &Path) {
        // Pi reads no `models.json` of a project's.
        if folder == self.base {
            let path = folder.join(MODELS_FILE);
            self.file(&path, ConfigFileKind::Settings, MODELS_FILE.to_owned());
        }
        for (name, kind) in [
            (SETTINGS_FILE, ConfigFileKind::Settings),
            (MCP_FILE, ConfigFileKind::Mcp),
            ("SYSTEM.md", ConfigFileKind::Other),
            ("APPEND_SYSTEM.md", ConfigFileKind::Other),
        ] {
            self.file(&folder.join(name), kind, name.to_owned());
        }
        self.skills(&folder.join("skills"));
        for (path, name) in files_in(&folder.join("prompts")) {
            if let Some(name) = name.strip_suffix(".md") {
                self.file(&path, ConfigFileKind::Command, name.to_owned());
            }
        }
        for (path, name) in files_in(&folder.join("themes")) {
            if name.ends_with(".json") {
                self.file(&path, ConfigFileKind::Other, name);
            }
        }
        let extensions = folder.join("extensions");
        for path in files_below(&extensions, 0) {
            let name = parts(&extensions, &path).join("/");
            self.file(&path, ConfigFileKind::Other, name);
        }
    }

    /// Each `SKILL.md` under `root` as its folder's skill, and every other
    /// file as what its skill bundles.
    fn skills(&mut self, root: &Path) {
        for path in files_below(root, 0) {
            let inside = parts(root, &path);
            match inside.as_slice() {
                [.., folder, file] if file.eq_ignore_ascii_case("SKILL.md") => {
                    self.file(&path, ConfigFileKind::Skill, folder.clone());
                }
                _ => self.file(&path, ConfigFileKind::Other, inside.join("/")),
            }
        }
    }

    /// Lists `path` when it is a file, its description read from its head
    /// where its kind carries one.
    fn file(&mut self, path: &Path, kind: ConfigFileKind, name: String) {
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
        let described = matches!(kind, ConfigFileKind::Skill | ConfigFileKind::Command) && !binary;
        let description = described
            .then(|| frontmatter_field(&read_head(path), "description"))
            .flatten();
        let rel = parts(self.base, path).join("/");
        self.files
            .push(entry(path, rel, kind, name, &meta, description, binary));
    }
}

/// The files directly in `dir`, never a link, with their names.
fn files_in(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|item| item.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|item| (item.path(), item.file_name().to_string_lossy().into_owned()))
        .collect()
}

/// The files under `dir`, in folders neither hidden nor an extension's
/// installed modules, as Pi looks.
fn files_below(dir: &Path, depth: usize) -> Vec<PathBuf> {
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

/// A JSON file parsed into `T`: `Ok(None)` when it is not there, `Err` with
/// the reason when it is there and not what Pi reads.
fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> std::result::Result<Option<T>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text))
            .map(Some)
            .map_err(|err| err.to_string()),
        Err(_) => Ok(None),
    }
}

/// One `settings.json` as a layer holding only what may be shown.
struct Layer {
    kind: SettingsLayerKind,
    file: PathBuf,
    exists: bool,
    error: Option<String>,
    values: Vec<(&'static str, String)>,
}

impl Layer {
    fn load(kind: SettingsLayerKind, file: PathBuf) -> Self {
        let (settings, error) = match read_json::<Value>(&file) {
            Ok(settings) => (settings, None),
            // The parser's words name a place, never what is there.
            Err(error) => (None, Some(error)),
        };
        let exists = settings.is_some() || error.is_some();
        let settings = settings.unwrap_or_default();
        let values = SHOWN_SETTINGS
            .iter()
            .filter_map(|key| {
                let value = key
                    .split('.')
                    .try_fold(&settings, |at, part| at.get(part))?;
                (!value.is_object() && !value.is_null()).then(|| (*key, value.to_string()))
            })
            .collect();
        Self {
            kind,
            file,
            exists,
            error,
            values,
        }
    }
}

/// Each setting shown, the first layer of `chain` that has it winning.
fn resolve_settings(chain: &[&Layer]) -> Vec<EffectiveSetting> {
    SHOWN_SETTINGS
        .iter()
        .filter_map(|key| {
            let candidates: Vec<SettingCandidate> = chain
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

/// What is kept of `mcp.json`: its servers by name, and of each only how it
/// is reached. Headers, environment and arguments have no field here.
#[derive(Debug, Default, Deserialize)]
struct McpFile {
    #[serde(default, rename = "mcpServers")]
    servers: BTreeMap<String, ServerEntry>,
}

#[derive(Debug, Deserialize)]
struct ServerEntry {
    command: Option<String>,
    url: Option<String>,
}

/// The servers of the project's `mcp.json`, then the user's, one of the same
/// name shadowed. A project's entry that only switches the user's on or off
/// is no server of its own.
fn effective_mcp(
    project: PathBuf,
    user: PathBuf,
    warnings: &mut Vec<String>,
) -> Vec<EffectiveMcpServer> {
    let mut rows: Vec<EffectiveMcpServer> = Vec::new();
    for (file, scope) in [(project, McpScope::Project), (user, McpScope::User)] {
        let shown = file.display().to_string();
        let servers = match read_json::<McpFile>(&file) {
            Ok(parsed) => parsed.unwrap_or_default().servers,
            Err(error) => {
                warnings.push(format!(
                    "Pi cannot read {shown}, so it loads none of its servers: {error}"
                ));
                continue;
            }
        };
        for (name, server) in servers {
            let mut config = serde_json::Map::new();
            for (key, value) in [("command", &server.command), ("url", &server.url)] {
                if let Some(value) = value {
                    config.insert(key.to_owned(), value.clone().into());
                }
            }
            if config.is_empty() {
                continue;
            }
            let shadowed_by = rows
                .iter()
                .find(|row| row.name == name)
                .map(|_| "project".to_owned());
            rows.push(EffectiveMcpServer {
                name,
                scope,
                file: shown.clone(),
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
    // Stable, so a project's stays before the user's of the same name.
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

/// The instructions file Pi takes of `folder`.
fn instructions_in(folder: &Path) -> Option<(PathBuf, u64)> {
    INSTRUCTIONS.iter().find_map(|name| {
        let path = folder.join(name);
        let meta = std::fs::metadata(&path).ok()?;
        meta.is_file().then_some((path, meta.len()))
    })
}

/// What a Pi launch for `input` would be given: the user's skills and
/// prompts; the working folder's; each overlay's skills; the settings and MCP
/// servers of Pi's folder and the working folder's `.pi`, which Pi reads once
/// the project is trusted; and the instructions Pi reads itself, then each
/// overlay's.
pub(super) fn effective_view(backend: &PiBackend, input: &EffectiveInput) -> EffectiveView {
    let agent_dir = normalize(&backend.settings().agent_dir);
    let credentials = backend.credential_paths();
    let cwd = normalize(&input.cwd);
    let mut warnings = Vec::new();

    let mut overlay_paths: Vec<PathBuf> = Vec::new();
    for path in input.overlays.iter().map(|path| normalize(path)) {
        if !overlay_paths.contains(&path) {
            overlay_paths.push(path);
        }
    }

    let (mut skills, mut commands) = (Vec::new(), Vec::new());
    for (files, source, origin) in [
        (
            user_files(&agent_dir, &credentials),
            EffectiveSource::User,
            &agent_dir,
        ),
        (
            project_files(&cwd, &credentials),
            EffectiveSource::Cwd,
            &cwd,
        ),
    ] {
        for file in &files {
            match file.kind {
                ConfigFileKind::Skill => skills.push(entry_of(file, source, origin)),
                ConfigFileKind::Command => commands.push(entry_of(file, source, origin)),
                _ => {}
            }
        }
    }

    let walked = |path: &Path| cwd.ancestors().any(|folder| same_folder(folder, path));
    let mut instructions = Vec::new();
    let mut add = |folder: &Path, source: EffectiveSource| {
        if let Some((path, bytes)) = instructions_in(folder) {
            instructions.push(EffectiveInstruction {
                path: path.display().to_string(),
                source,
                bytes,
                origin: folder.display().to_string(),
            });
        }
    };
    add(&agent_dir, EffectiveSource::User);
    // From the top of the drive down, as Pi reads them.
    let mut folders: Vec<&Path> = cwd.ancestors().collect();
    folders.reverse();
    for folder in folders {
        add(folder, EffectiveSource::Cwd);
    }

    let names = project_names(&overlay_paths);
    let mut overlays = Vec::new();
    for (path, name) in overlay_paths.iter().zip(names) {
        let shown = path.display().to_string();
        let exists = path.is_dir();
        let mut count = 0;
        if !exists {
            warnings.push(format!("{shown} is not on disk."));
        } else if !walked(path) {
            let mut listing = Listing::new(path, &credentials);
            listing.skills(&path.join(".agents").join("skills"));
            for file in &listing.files {
                if file.kind == ConfigFileKind::Skill {
                    skills.push(entry_of(file, EffectiveSource::Overlay, path));
                    count += 1;
                }
            }
            add(path, EffectiveSource::Overlay);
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
    for list in [&mut skills, &mut commands] {
        list.sort_by(|a, b| compare_names(&a.invocation, &b.invocation));
    }

    let own = cwd.join(PROJECT_FOLDER);
    let project = Layer::load(SettingsLayerKind::Project, own.join(SETTINGS_FILE));
    let user = Layer::load(SettingsLayerKind::User, agent_dir.join(SETTINGS_FILE));
    let chain = [&project, &user];
    for layer in chain {
        if let Some(error) = &layer.error {
            warnings.push(format!(
                "Pi cannot read {}, so it goes without its settings: {error}",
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
    let mcp_servers = effective_mcp(own.join(MCP_FILE), agent_dir.join(MCP_FILE), &mut warnings);

    EffectiveView {
        cwd: cwd.display().to_string(),
        profile_id: input.profile_id,
        profile_name: input.profile_name.clone(),
        overlays,
        skills,
        commands,
        agents: Vec::new(),
        workflows: Vec::new(),
        shared_names: Vec::new(),
        settings: resolve_settings(&chain),
        mcp_servers,
        settings_layers,
        instructions,
        warnings,
        computed_at: now_iso(),
    }
}

/// Where a file of Pi's folder goes in a project Pi reads: its instructions
/// at the top, its skills in the shared `.agents/skills`, and the rest in the
/// project's `.pi`.
pub(super) fn in_project(rel_path: &str) -> Option<String> {
    let (top, rest) = rel_path.split_once('/').unwrap_or((rel_path, ""));
    match (top, rest) {
        ("AGENTS.md" | "AGENTS.override.md" | "CLAUDE.md", "") => Some(top.to_owned()),
        ("SYSTEM.md" | "APPEND_SYSTEM.md", "") => Some(format!("{PROJECT_FOLDER}/{top}")),
        ("skills", rest) if !rest.is_empty() => Some(format!(".agents/skills/{rest}")),
        ("prompts" | "extensions" | "themes", rest) if !rest.is_empty() => {
            Some(format!("{PROJECT_FOLDER}/{rel_path}"))
        }
        _ => None,
    }
}

/// Why a file of Pi's folder is never copied out of it.
pub(super) fn kept_out(rel_path: &str) -> Option<&'static str> {
    let is = |name: &str| rel_path.eq_ignore_ascii_case(name);
    if is(SETTINGS_FILE) {
        Some("settings.json was left out, because it can hold secrets.")
    } else {
        kept_out_anywhere(rel_path)
    }
}

/// Why a file of a project is never copied into a template.
pub(super) fn kept_out_of_project(rel_path: &str) -> Option<&'static str> {
    let (folder, name) = rel_path.split_once('/')?;
    folder
        .eq_ignore_ascii_case(PROJECT_FOLDER)
        .then(|| kept_out_anywhere(name))
        .flatten()
}

fn kept_out_anywhere(name: &str) -> Option<&'static str> {
    if name.eq_ignore_ascii_case(MCP_FILE) {
        Some("mcp.json was left out, because it can hold secrets.")
    } else if name.eq_ignore_ascii_case(MODELS_FILE) {
        Some("models.json was left out, because it can hold secrets.")
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
