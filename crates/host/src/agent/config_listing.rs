//! What every agent's config listing shares: how a file becomes a row
//! ([`entry`]), the head read for its description and the frontmatter field
//! it is taken from, which files are text, the credential check that keeps a
//! file unopened, and the order a listing is sorted in.

use std::path::{Component, Path, PathBuf};

use floti_protocol::channels::workspace::{ConfigFile, ConfigFileKind, Millis};

use crate::agent_config::compare_names;

/// Extensions worth opening as text. Everything else is listed as binary.
pub(crate) const TEXT_EXT: &[&str] = &[
    "md", "markdown", "json", "jsonc", "yaml", "yml", "toml", "txt", "js", "mjs", "cjs", "ts",
    "sh", "ps1", "py", "bat", "cmd",
];

/// The order a listing groups kinds in.
const ORDER: &[ConfigFileKind] = &[
    ConfigFileKind::ClaudeMd,
    ConfigFileKind::AgentsMd,
    ConfigFileKind::Settings,
    ConfigFileKind::SettingsLocal,
    ConfigFileKind::Mcp,
    ConfigFileKind::Skill,
    ConfigFileKind::Command,
    ConfigFileKind::Agent,
    ConfigFileKind::Workflow,
    ConfigFileKind::Hook,
    ConfigFileKind::Rule,
    ConfigFileKind::Other,
];

/// How far into a file a description is looked for: frontmatter and a
/// workflow's `meta` are at the top by definition.
const HEAD_BYTES: usize = 4096;

/// Whether `path` might be one of `credentials`, ignoring case on every OS:
/// a look-alike left unopened costs nothing.
pub(crate) fn is_credential(credentials: &[PathBuf], path: &Path) -> bool {
    credentials.iter().any(|credential| {
        credential
            .as_os_str()
            .eq_ignore_ascii_case(path.as_os_str())
    })
}

fn rank(kind: ConfigFileKind) -> usize {
    ORDER.iter().position(|k| *k == kind).unwrap_or(ORDER.len())
}

pub(crate) fn entry(
    path: &Path,
    rel_path: String,
    kind: ConfigFileKind,
    name: String,
    meta: &std::fs::Metadata,
    description: Option<String>,
    binary: bool,
) -> ConfigFile {
    let mtime = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0.0, |at| at.as_secs_f64() * 1_000.0);
    ConfigFile {
        path: path.display().to_string(),
        rel_path,
        kind,
        name,
        size: meta.len(),
        mtime_ms: Millis(mtime),
        description,
        binary,
    }
}

/// `path`'s components below `from`.
pub(crate) fn parts(from: &Path, path: &Path) -> Vec<String> {
    path.strip_prefix(from)
        .unwrap_or(path)
        .components()
        .filter_map(|part| match part {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

pub(crate) fn extension(name: &str) -> Option<String> {
    let dot = name.rfind('.').filter(|&dot| dot > 0)?;
    Some(name[dot + 1..].to_lowercase())
}

pub(crate) fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> &'a str {
    if text.len() >= suffix.len()
        && text.is_char_boundary(text.len() - suffix.len())
        && text[text.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
    {
        &text[..text.len() - suffix.len()]
    } else {
        text
    }
}

pub(crate) fn read_head(path: &Path) -> String {
    use std::io::Read;
    let mut head = Vec::with_capacity(HEAD_BYTES);
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(HEAD_BYTES as u64).read_to_end(&mut head);
    }
    String::from_utf8_lossy(&head).into_owned()
}

/// A top-level scalar from a file's frontmatter, unquoted.
pub(crate) fn frontmatter_field(text: &str, key: &str) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if lines.first()?.trim() != "---" {
        return None;
    }
    // No closing fence means no frontmatter.
    let end = lines.iter().skip(1).position(|line| line.trim() == "---")? + 1;
    lines[1..end].iter().find_map(|line| {
        if line.starts_with(char::is_whitespace) {
            return None;
        }
        let (name, value) = line.split_once(':')?;
        let name = name.trim_end();
        let valid = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
        if !valid || name != key {
            return None;
        }
        let value = value.trim();
        let value = value.strip_prefix(['\'', '"']).unwrap_or(value);
        let value = value.strip_suffix(['\'', '"']).unwrap_or(value);
        (!value.is_empty()).then(|| value.to_owned())
    })
}

/// Sorts a listing by kind, in [`ORDER`], then by name and path.
pub(crate) fn sort_files(files: &mut [ConfigFile]) {
    files.sort_by(|a, b| {
        rank(a.kind)
            .cmp(&rank(b.kind))
            .then_with(|| compare_names(&a.name, &b.name))
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });
}
