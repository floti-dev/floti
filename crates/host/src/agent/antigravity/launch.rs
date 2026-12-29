//! What one Antigravity launch is given, all of it in its launch folder,
//! which agy is pointed at with `--add-dir`, and one `--settings` file there:
//!
//! - `.agents/hooks.json`: `floti hook antigravity` at each of
//!   [`super::HOOK_EVENTS`], its command line spelled for the system's own
//!   command processor, which agy runs hooks in (`cmd.exe /s /c` on Windows,
//!   `sh -c` elsewhere).
//! - `.agents/mcp_config.json`: Floti's tool families, each with its URL and
//!   the session's token written into its `Authorization` header, since agy
//!   reads no variable there; then the servers of each composed project
//!   agy's walk stops short of (a workspace above the repository), as the
//!   user wrote them, but for one named as one of Floti's. The file is
//!   owner-only and goes with the launch folder.
//! - `.agents/rules/floti*.md`: what agy does not walk to itself (another
//!   project's instructions, an agent's body, Floti's own sections), as
//!   always-on rules, cut on line boundaries into files under agy's
//!   per-file cap.
//! - `.agents/skills/<name>`: a link to each skill of a project agy does not
//!   walk to, and to each Floti ships.
//! - `settings.json`, given with `--settings` and never saved by agy: the
//!   session's folder trusted, Default as `agentMode ""` where Floti's mode
//!   is not one of agy's `--mode` values, the rules under `permissions`, and
//!   Agent View, the survey and tips kept off. A list under `permissions`
//!   here replaces the user's list of the same name, so `allow` and `deny`
//!   each hold what the user has saved in agy's own settings, as agy spelled
//!   it, then each rule of the launch agy has a measured spelling for
//!   ([`agy_rule`]). agy holds a deny ahead of any allow or hook answer. The
//!   file is owner-only, since the user's rules name their folders and
//!   commands.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use floti_protocol::channels::common::PermissionMode;
use serde_json::{Value, json};

use super::config::{AGENTS_FOLDERS, MCP_FILE, SavedPermissions};
use crate::agent::AgentToolServer;
use crate::agent::rules::{Effect, Kind, Rule, RuleSet};
use crate::agent::workspace::{PortableLayer, WorkspaceProject};
use crate::platform::links::{FolderLinks, Native as Links};
use crate::platform::private_files::{Native as PrivateNative, PrivateFiles};
use crate::plugins::exec::program::plain;
use crate::{Error, Result};

/// The folder agy reads a launch folder's own hooks, tools, rules and skills
/// from.
pub const AGENTS_DIR: &str = ".agents";

/// The per-launch settings file, given with `--settings`.
pub const SETTINGS_FILE: &str = "settings.json";

/// The name Floti's hooks go under in `hooks.json`, and its rule files
/// start with.
const FLOTI: &str = "floti";

/// What agy keeps of one rule file: 24,000 bytes, cut on a line boundary
/// past it. Floti's are cut below that, so nothing is lost.
const RULE_FILE_BYTES: usize = 23_000;

/// How long agy gives each hook run, in seconds. floti hook answers well
/// inside it ([`super::hook::FIND_AGENT_WITHIN`] is its one wait).
pub const HOOK_TIMEOUT_SECS: u64 = 30;

/// `hooks.json`, running `line` at each of `events`: `PreToolUse` for every
/// tool, the rest as they come.
pub fn hooks_json(line: &str, events: &[&str]) -> Value {
    let handler = json!({ "type": "command", "command": line, "timeout": HOOK_TIMEOUT_SECS });
    let mut hooks = serde_json::Map::new();
    for event in events {
        let entry = if *event == "PreToolUse" {
            json!([{ "matcher": "*", "hooks": [handler.clone()] }])
        } else {
            json!([handler.clone()])
        };
        hooks.insert((*event).to_owned(), entry);
    }
    json!({ FLOTI: hooks })
}

/// `mcp_config.json`: each family by its name, its URL and the session's
/// token in its header.
pub fn mcp_config(servers: &[AgentToolServer]) -> Value {
    with_workspace_servers(servers, serde_json::Map::new())
}

/// `mcp_config.json`: Floti's families as [`mcp_config`] writes them, then
/// each of `workspace`'s servers as the user wrote it, but for one that has
/// the name of one of Floti's, which is left out.
fn with_workspace_servers(
    servers: &[AgentToolServer],
    workspace: serde_json::Map<String, Value>,
) -> Value {
    let mut all: serde_json::Map<String, Value> = servers
        .iter()
        .map(|server| {
            (
                server.name.clone(),
                json!({
                    "url": server.url,
                    "headers": { "Authorization": format!("Bearer {}", server.token) },
                }),
            )
        })
        .collect();
    for (name, server) in workspace {
        all.entry(name).or_insert(server);
    }
    json!({ "mcpServers": all })
}

/// The MCP servers of every project in `layer` that agy's own walk does not
/// reach: each one's `mcp_config.json` in its `.agents` folder, under each
/// name agy reads that folder by, as the user wrote it. Of two with one
/// name, the first composed wins. A file that cannot be read, or is not a
/// JSON object whose `mcpServers` is an object, adds nothing.
pub fn unwalked_servers(layer: &PortableLayer) -> serde_json::Map<String, Value> {
    let mut servers = serde_json::Map::new();
    for project in layer.unwalked_projects() {
        for folder in AGENTS_FOLDERS {
            let file = project.path.join(folder).join(MCP_FILE);
            let Some(Value::Object(found)) = std::fs::read_to_string(&file)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .and_then(|mut config| config.get_mut("mcpServers").map(Value::take))
            else {
                continue;
            };
            for (name, server) in found {
                servers.entry(name).or_insert(server);
            }
        }
    }
    servers
}

/// agy's `--mode` for `mode`, where it has one: Plan, Accept edits and Auto.
/// Ask, Don't ask and Bypass run in agy's Default, which a launch sets as
/// `agentMode ""` in its settings, and the hook's answers make the
/// difference.
pub fn mode_arg(mode: PermissionMode) -> Option<&'static str> {
    match mode {
        PermissionMode::Plan => Some("plan"),
        PermissionMode::AcceptEdits => Some("accept-edits"),
        PermissionMode::Auto => Some("auto"),
        PermissionMode::Manual | PermissionMode::DontAsk | PermissionMode::BypassPermissions => {
            None
        }
    }
}

/// The subject of `rule`, as Floti's grammar writes it inside `kind(...)`.
fn subject_of(rule: &Rule) -> String {
    let written = rule.to_string();
    let inner = written
        .split_once('(')
        .and_then(|(_, rest)| rest.strip_suffix(')'))
        .unwrap_or_default();
    inner.to_owned()
}

/// `rule`, in the list `effect` names, in agy's own permission spelling,
/// where agy 1.6.0 was measured to hold one; `None` where it was not, and
/// the hook alone decides it. This is the one place the settings file's
/// grammar is written.
///
/// Measured, as denies: `command(<the whole command line>)`, which refuses
/// that exact line; `read_file(<absolute path>)` and
/// `write_file(<absolute path>)`, which refuse that file, or a folder and
/// everything under it, compared without case or slash direction; and
/// `mcp(<server>/<tool>)`, which refuses that one tool. As an allow,
/// `mcp(<server>/<tool>)`, which runs that tool unasked. agy accepts a `*`
/// or `**` anywhere and a command meant as a prefix, but they match nothing,
/// so none is written: such a rule, a site, a search and one of agy's own
/// tools are the hook's alone.
pub fn agy_rule(effect: Effect, rule: &Rule) -> Option<String> {
    let subject = subject_of(rule);
    let exact = !subject.is_empty() && !subject.contains('*');
    match (effect, rule.kind()) {
        (Effect::Deny, Kind::Command) if exact => Some(format!("command({subject})")),
        (Effect::Deny, Kind::Read) => {
            measured_path(&subject).map(|path| format!("read_file({path})"))
        }
        (Effect::Deny, Kind::Write) => {
            measured_path(&subject).map(|path| format!("write_file({path})"))
        }
        (_, Kind::Tool) if exact && subject.contains('/') => Some(format!("mcp({subject})")),
        _ => None,
    }
}

/// A path rule's subject as agy holds it: an absolute path with no glob, or
/// an absolute folder followed by `/**` or `\**`, which agy holds as the
/// folder alone (a folder covers everything under it). Anything else agy
/// would accept and never match.
fn measured_path(subject: &str) -> Option<&str> {
    let path = subject
        .strip_suffix("/**")
        .or_else(|| subject.strip_suffix("\\**"))
        .unwrap_or(subject);
    let glob = path.contains(['*', '?', '[', ']', '{', '}']);
    (!glob && !path.is_empty() && Path::new(path).is_absolute()).then_some(path)
}

/// The folders a session in `cwd` tells agy to trust: `cwd` as the host was
/// given it and, where it differs, the folder it resolves to, links followed
/// and Windows' short names spelled out, without the `\\?\` prefix a
/// resolved Windows path starts with. agy compares a trusted folder with
/// the one it runs in, and a program reads its own working folder resolved
/// (macOS's `/var` is `/private/var`), so a project reached through a link
/// is not stopped on agy's trust question. A folder that cannot be resolved
/// is trusted as given.
pub fn trusted_folders(cwd: &Path) -> Vec<String> {
    let given = cwd.to_string_lossy().into_owned();
    let resolved = std::fs::canonicalize(cwd)
        .map(|resolved| plain(&resolved).to_string_lossy().into_owned())
        .ok()
        .filter(|resolved| *resolved != given);
    std::iter::once(given).chain(resolved).collect()
}

/// The settings file for a session in `cwd` in `mode`: the rules the user has
/// `saved` in agy, then each of `rules` agy has a measured spelling for
/// ([`agy_rule`]), none twice in one list.
pub fn settings(
    cwd: &Path,
    mode: PermissionMode,
    rules: &RuleSet,
    saved: &SavedPermissions,
) -> Value {
    let list = |effect: Effect, saved: &[String]| -> Vec<String> {
        let mut seen = HashSet::new();
        saved
            .iter()
            .cloned()
            .chain(
                rules
                    .rules(effect)
                    .iter()
                    .filter_map(|rule| agy_rule(effect, rule)),
            )
            .filter(|entry| seen.insert(entry.clone()))
            .collect()
    };
    let mut settings = json!({
        "trustedWorkspaces": trusted_folders(cwd),
        "permissions": {
            "deny": list(Effect::Deny, &saved.deny),
            "allow": list(Effect::Allow, &saved.allow),
        },
        "agentViewOnStart": false,
        "showFeedbackSurvey": false,
        "showTips": false,
    });
    if mode_arg(mode).is_none() {
        settings["agentMode"] = json!("");
    }
    settings
}

/// `instructions` as always-on rule files' contents, each under agy's
/// per-file cap, cut where a line ends.
pub fn rule_files(instructions: &str) -> Vec<String> {
    const HEADER: &str = "---\ntrigger: always_on\n---\n\n";
    let mut files = Vec::new();
    let mut current = String::new();
    for line in instructions.split_inclusive('\n') {
        if !current.is_empty() && current.len() + line.len() > RULE_FILE_BYTES {
            files.push(format!("{HEADER}{current}"));
            current.clear();
        }
        current.push_str(line);
    }
    if !current.trim().is_empty() {
        files.push(format!("{HEADER}{current}"));
    }
    files
}

/// The name of the `n`th rule file (from 0).
fn rule_file_name(n: usize) -> String {
    if n == 0 {
        format!("{FLOTI}.md")
    } else {
        format!("{FLOTI}-{}.md", n + 1)
    }
}

/// What [`write`] wrote that the launch names.
pub struct Written {
    /// The settings file, given with `--settings`.
    pub settings: PathBuf,
    /// The links made to the skills it is given, by their paths in the launch
    /// folder.
    pub skills: Vec<PathBuf>,
}

/// What one launch writes into its launch folder.
pub struct Contents<'a> {
    pub cwd: &'a Path,
    pub mode: PermissionMode,
    pub rules: &'a RuleSet,
    /// The rules the user has saved in agy's own settings.
    pub saved: &'a SavedPermissions,
    pub servers: &'a [AgentToolServer],
    pub instructions: Option<&'a str>,
    pub layer: &'a PortableLayer,
}

/// Writes `contents` into `folder`: tools, rules, skills and settings.
/// `hooks.json` is the hook binding's, written before.
///
/// # Errors
///
/// Any file or link that cannot be made: a launch missing one would run
/// without what it was given.
pub fn write(folder: &Path, contents: &Contents<'_>) -> Result<Written> {
    let agents = folder.join(AGENTS_DIR);
    create_dir(&agents)?;
    let workspace = unwalked_servers(contents.layer);
    if !contents.servers.is_empty() || !workspace.is_empty() {
        let text = format!("{:#}", with_workspace_servers(contents.servers, workspace));
        PrivateNative.write(&agents.join(MCP_FILE), text.as_bytes())?;
    }
    if let Some(instructions) = contents.instructions {
        let rules = agents.join("rules");
        create_dir(&rules)?;
        for (n, text) in rule_files(instructions).iter().enumerate() {
            let path = rules.join(rule_file_name(n));
            std::fs::write(&path, text).map_err(|source| Error::path("write", &path, source))?;
        }
    }
    let skills = link_skills(folder, contents.layer)?;
    let settings = folder.join(SETTINGS_FILE);
    let text = format!(
        "{:#}",
        self::settings(contents.cwd, contents.mode, contents.rules, contents.saved)
    );
    PrivateNative.write(&settings, text.as_bytes())?;
    Ok(Written { settings, skills })
}

/// Links each skill of a project agy does not walk to, then each Floti ships,
/// into the `.agents/skills` of `folder`, by its folder's name; of two with
/// one name, the first composed wins. Answers the links, by their paths in
/// `folder`.
fn link_skills(folder: &Path, layer: &PortableLayer) -> Result<Vec<PathBuf>> {
    let skills = Path::new(AGENTS_DIR).join("skills");
    let composed = layer
        .unwalked_projects()
        .flat_map(WorkspaceProject::shared_skill_entries);
    let mut links = Vec::new();
    for skill in composed.chain(layer.shipped.iter().cloned()) {
        let Some(target) = skill.file.parent() else {
            continue;
        };
        let Some(name) = target.file_name() else {
            continue;
        };
        let inside = skills.join(name);
        let link = folder.join(&inside);
        if std::fs::symlink_metadata(&link).is_ok() {
            continue;
        }
        create_dir(&folder.join(&skills))?;
        Links.link_folder(target, &link)?;
        links.push(inside);
    }
    Ok(links)
}

fn create_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).map_err(|source| Error::path("create", path, source))
}

/// agy's arguments for one launch: no Shared Server, the launch folder, its
/// settings, the mode where agy has one, and the opening prompt as its
/// first turn.
pub fn argv(
    folder: &Path,
    settings: &Path,
    mode: PermissionMode,
    prompt: Option<&str>,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--no-server".into(),
        "--add-dir".into(),
        folder.as_os_str().to_owned(),
        "--settings".into(),
        settings.as_os_str().to_owned(),
    ];
    if let Some(mode) = mode_arg(mode) {
        args.extend(["--mode".into(), mode.into()]);
    }
    if let Some(prompt) = prompt {
        args.extend(["-i".into(), prompt.into()]);
    }
    args
}

#[cfg(test)]
mod tests;
