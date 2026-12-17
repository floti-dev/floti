//! What a config scope's entries become inside a template, for "import
//! into template": the files the user ticked in a scope's tree, with a
//! skill brought whole, each mapped to where a workspace made from the
//! template expects it.
//!
//! The scope is read through the agents' own trees, so nothing a tree would
//! not list - a credential file above all - can be named into a template. An
//! agent's config folder is read through that agent, and each file lands
//! where that agent keeps it in a project
//! ([`ConfigSource::in_project`](crate::agent::ConfigSource::in_project)),
//! except a file the agent keeps out of templates
//! ([`ConfigSource::kept_out`](crate::agent::ConfigSource::kept_out)), which
//! is reported instead; a project keeps every agent's files where they are,
//! but one an agent keeps out of templates
//! ([`ConfigSource::kept_out_of_project`](crate::agent::ConfigSource::kept_out_of_project)).

use std::collections::HashSet;
use std::path::Path;

use floti_protocol::channels::workspace::{ConfigFile, ImportIntoTemplateRequest};

use super::authoring::ImportFile;
use super::below;
use crate::agent_config::{ConfigAgents, NO_AGENT_CONFIG, config_unit, normalize};

/// The files `request` names, resolved against its scope's tree, and a
/// sentence for each one that was skipped. An `Err` is a refusal of the
/// whole request.
pub fn resolve_import(
    agents: &ConfigAgents,
    request: &ImportIntoTemplateRequest,
) -> Result<(Vec<ImportFile>, Vec<String>), String> {
    if agents.is_empty() {
        return Err(NO_AGENT_CONFIG.to_owned());
    }
    let wanted = normalize(Path::new(&request.scope_path));
    let owner = agents.owning(&wanted);
    let scope = agents.scope(&wanted);
    let tree = agents.tree(&scope);
    let base = Path::new(&scope.path);
    let markers = agents.project_markers();
    let target_for = |file: &ConfigFile| match owner {
        Some(agent) => agent
            .backend
            .config()
            .and_then(|source| source.in_project(&file.rel_path)),
        None => in_template(file, base, &markers),
    };

    let mut files = Vec::new();
    let mut problems = Vec::new();
    let mut seen = HashSet::new();
    for path in &request.paths {
        let asked = normalize(Path::new(path));
        let Some(file) = tree.files.iter().find(|file| {
            normalize(Path::new(&file.path))
                .as_os_str()
                .eq_ignore_ascii_case(asked.as_os_str())
        }) else {
            problems.push(format!(
                "{path} is not in {} any more. Re-read the scope and try again.",
                scope.label
            ));
            continue;
        };
        for member in config_unit(&tree.files, file) {
            if !seen.insert(member.path.to_lowercase()) {
                continue;
            }
            if agents.is_credential(Path::new(&member.path)) {
                problems.push(format!(
                    "{} holds a credential, which Floti never opens, so it was skipped.",
                    member.rel_path
                ));
                continue;
            }
            let kept_out = match owner {
                Some(agent) => agent
                    .backend
                    .config()
                    .and_then(|source| source.kept_out(&member.rel_path)),
                None => agents.kept_out_of_project(&member.rel_path),
            };
            if let Some(reason) = kept_out {
                problems.push(reason.to_owned());
                continue;
            }
            match target_for(member) {
                Some(target) => files.push(ImportFile {
                    source: Path::new(&member.path).to_path_buf(),
                    target,
                }),
                None => problems.push(format!(
                    "{} is not somewhere a template can hold it, so it was skipped.",
                    member.rel_path
                )),
            }
        }
    }
    Ok((files, problems))
}

/// Where a project's `file` lands in a template: where it is, when it sits
/// directly in the project's folder (`CLAUDE.md`, `AGENTS.md`, `.mcp.json`)
/// or under a folder one of the agents keeps there (`.claude`, `.agents`,
/// `.codex`), and nowhere otherwise.
fn in_template(file: &ConfigFile, base: &Path, markers: &[String]) -> Option<String> {
    let parts = below(base, Path::new(&file.path))?;
    let kept = parts.len() == 1
        || parts.first().is_some_and(|top| {
            markers
                .iter()
                .any(|marker| marker.eq_ignore_ascii_case(top))
        });
    kept.then(|| parts.join("/"))
}
