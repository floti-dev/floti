//! A preset file the user already has for llama.cpp's router (`--models-preset`):
//! what it sets of each model, and the models only it names.
//!
//! It is read as llama.cpp's own reader does (`common/preset.cpp` of build 13368):
//! a section for each model and `[*]` for all, `key = value` with a key by any of
//! an option's names or its variable, and a comment from any `;` or `#` on. It is
//! never written, and the user's own router may use it at the same time. An
//! option goes through the check of the user's further options, and one that is
//! not among those is passed over ([`preset::of_file`]).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use crate::platform::file_identity::{FileIdentities, FileIdentity, Native as Identities};

use super::server::preset::{self, FromFile};
use super::{Finder, Found, Model, models};

/// The section that is for every model.
const ALL: &str = "*";

/// The most a file may have, in bytes.
const FILE_MAX: u64 = 256 * 1024;
/// The most the options of one model may have, those of `[*]` with them: each
/// model is told with its own.
const OPTIONS_MAX: usize = 16 * 1024;

/// What llama.cpp takes of a repository where nothing says which.
const PREFERRED: [&str; 2] = ["Q4_K_M", "Q8_0"];

/// Tells whether a file is as it was when it was read.
pub type Stamp = Option<(u64, Option<SystemTime>)>;

pub fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

/// What a preset file says, as far as Floti goes by it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PresetFile {
    all: Sets,
    /// In the order they are in.
    sections: Vec<Section>,
}

/// What each option is set to, by its name in the lists of [`preset`].
type Sets = BTreeMap<&'static str, String>;

#[derive(Debug, Default, PartialEq, Eq)]
struct Section {
    name: String,
    /// Where it begins, counted from 1.
    line: usize,
    /// Each a full path of this computer.
    model: Option<PathBuf>,
    projector: Option<PathBuf>,
    /// The section says `model`, whether or not that can be used.
    has_path: bool,
    repository: Option<String>,
    file: Option<String>,
    sets: Sets,
}

/// Reads the file at `path`, unless it is the one at `ours`, which Floti writes
/// for llama.cpp itself.
///
/// # Errors
///
/// Why it cannot be used, a sentence, with the line where it is one.
pub fn read(path: &Path, ours: &Path) -> Result<PresetFile, String> {
    let failed = |err: std::io::Error| match err.kind() {
        ErrorKind::NotFound => "The file is not there.".to_owned(),
        _ => format!("The file can’t be read: {err}."),
    };
    // Before it is opened, which a pipe or a device may never answer.
    let meta = std::fs::metadata(path).map_err(failed)?;
    if !meta.is_file() {
        return Err("This is not a file.".to_owned());
    }
    if let (Ok(ours), Ok(theirs)) = (Identities.at(ours), Identities.at(path))
        && ours == theirs
    {
        return Err("Floti writes this file itself. Choose another.".to_owned());
    }
    let mut bytes = Vec::new();
    let file = File::open(path).map_err(failed)?;
    file.take(FILE_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > FILE_MAX {
        return Err("The file is larger than 256 KB.".to_owned());
    }
    let text = String::from_utf8(bytes).map_err(|_| "The file is not UTF-8 text.".to_owned())?;
    parse(&text, path.parent().unwrap_or(path))
}

/// Reads `text`, of a file in `folder`.
fn parse(text: &str, folder: &Path) -> Result<PresetFile, String> {
    let mut file = PresetFile::default();
    // What is before the first section is for none.
    let (mut name, mut begins) = (String::new(), 0);
    let mut lines: BTreeMap<&str, &str> = BTreeMap::new();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (at, line) in text.lines().enumerate() {
        let wrong = |why: &str| Err(format!("Line {}: {why}.", at + 1));
        let line = line.split([';', '#']).next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            let Some(next) = header.strip_suffix(']').map(str::trim) else {
                return wrong("the section has no ] at its end");
            };
            if next.is_empty() || next.contains(']') {
                return wrong("the section has no name");
            }
            file.end_section(&name, begins, &std::mem::take(&mut lines), folder);
            next.clone_into(&mut name);
            begins = at + 1;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return wrong("this is neither a section nor an option");
        };
        let (key, value) = (key.trim_end(), value.trim_start());
        if !is_key(key) {
            return wrong("this is not the name of an option");
        }
        if let Err(why) = preset::of_file(key, value, folder) {
            return wrong(&why);
        }
        lines.insert(key, value);
    }
    file.end_section(&name, begins, &lines, folder);
    // A section stands in for those before it of its name.
    let mut seen = HashSet::new();
    file.sections.reverse();
    file.sections
        .retain(|section| seen.insert(section.name.clone()));
    file.sections.reverse();
    match file.too_much() {
        Some(why) => Err(why),
        None => Ok(file),
    }
}

fn is_key(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

impl PresetFile {
    /// Why a model would have too many options, a sentence.
    fn too_much(&self) -> Option<String> {
        let bytes = |sets: &Sets| sets.values().map(String::len).sum::<usize>();
        if bytes(&self.all) > OPTIONS_MAX {
            return Some("[*] sets more than 16 KB of options.".to_owned());
        }
        let over = self.sections.iter().find(|section| {
            let of_all = self.all.iter();
            let of_all = of_all.filter(|(option, _)| !section.sets.contains_key(*option));
            let of_all: usize = of_all.map(|(_, value)| value.len()).sum();
            bytes(&section.sets) + of_all > OPTIONS_MAX
        })?;
        Some(format!(
            "Line {}: this section has more than 16 KB of options.",
            over.line
        ))
    }

    /// Keeps the section `name`, which begins at `line`. Of two names of one option the last by the alphabet counts, as
    /// llama.cpp has it.
    fn end_section(
        &mut self,
        name: &str,
        line: usize,
        lines: &BTreeMap<&str, &str>,
        folder: &Path,
    ) {
        if name.is_empty() {
            return;
        }
        let mut section = Section {
            name: name.to_owned(),
            line,
            ..Section::default()
        };
        let path = |value: &str| preset::path_in(folder, value).map(PathBuf::from);
        for (key, value) in lines {
            match *key {
                "m" | "model" | "LLAMA_ARG_MODEL" => {
                    section.has_path = true;
                    section.model = path(value);
                }
                "mm" | "mmproj" | "LLAMA_ARG_MMPROJ" => section.projector = path(value),
                "hf" | "hfr" | "hf-repo" | "LLAMA_ARG_HF_REPO" => {
                    section.repository = Some((*value).to_owned());
                }
                "hff" | "hf-file" | "LLAMA_ARG_HF_FILE" => section.file = Some((*value).to_owned()),
                key => {
                    if let Ok(Some((option, value))) = preset::of_file(key, value, folder) {
                        section.sets.insert(option, value);
                    }
                }
            }
        }
        if name == ALL {
            self.all = section.sets;
            return;
        }
        self.sections.push(section);
    }

    /// `found` with the models only this file names and the projectors it
    /// gives, and what it sets of each model, by its id. A model two sections
    /// name goes by the first. It can take long.
    pub fn among(
        &self,
        finder: &Finder,
        found: &Found,
        give_up: &AtomicBool,
    ) -> (Found, HashMap<String, FromFile>) {
        let mut found = found.clone();
        let mut files = Files::default();
        let mut sections: HashMap<String, &Section> = HashMap::new();
        for section in &self.sections {
            let at = if section.has_path {
                section.model.as_deref().and_then(|path| {
                    files.position(&found.models, path).or_else(|| {
                        let model = models::at(finder, path, give_up)?;
                        found.models.push(model);
                        Some(found.models.len() - 1)
                    })
                })
            } else {
                section.names_one_of(&found.models)
            };
            let Some(model) = at.map(|at| &mut found.models[at]) else {
                continue;
            };
            if sections.contains_key(&model.id) {
                continue;
            }
            if let Some(projector) = section.projector.as_ref().filter(|path| path.is_file()) {
                model.projector = Some(projector.clone());
            }
            sections.insert(model.id.clone(), section);
        }
        models::sort(&mut found.models);
        let sets = found.models.iter().filter_map(|model| {
            let mut sets = self.all.clone();
            if let Some(section) = sections.get(&model.id) {
                sets.extend(section.sets.clone());
            }
            let from = FromFile::new(sets, model.context_length);
            (from != FromFile::default()).then(|| (model.id.clone(), from))
        });
        let sets = sets.collect();
        (found, sets)
    }
}

/// Which file each model is, asked of the disk once.
#[derive(Default)]
struct Files(HashMap<PathBuf, Option<FileIdentity>>);

impl Files {
    /// The model the file at `path` is, or is a part of, under whatever name.
    fn position(&mut self, models: &[Model], path: &Path) -> Option<usize> {
        let named = models
            .iter()
            .position(|model| model.files.iter().any(|file| file == path));
        if named.is_some() {
            return named;
        }
        let file = self.identity(path)?;
        models.iter().position(|model| {
            let mut files = model.files.iter();
            files.any(|part| self.identity(part).as_ref() == Some(&file))
        })
    }

    fn identity(&mut self, path: &Path) -> Option<FileIdentity> {
        if let Some(known) = self.0.get(path) {
            return *known;
        }
        let identity = Identities.at(path).ok();
        self.0.insert(path.to_owned(), identity);
        identity
    }
}

impl Section {
    /// The model this section means by its repository, or by the name of its
    /// file or of the folder that has it alone, as llama.cpp calls those of
    /// `--models-dir`.
    fn names_one_of(&self, models: &[Model]) -> Option<usize> {
        let named = self.repository.as_deref().unwrap_or(&self.name);
        if !named.contains('/') {
            let is =
                |name: Option<&OsStr>| name.is_some_and(|name| name.eq_ignore_ascii_case(named));
            return models
                .iter()
                .position(|model| is(model.path.file_stem()) || is(model.path.file_name()))
                .or_else(|| {
                    let folder = |model: &Model| is(model.path.parent().and_then(Path::file_name));
                    let mut of_it = (0..models.len()).filter(|at| folder(&models[*at]));
                    of_it.next().filter(|_| of_it.next().is_none())
                });
        }
        let (repository, tag) = match named.rsplit_once(':') {
            Some((repository, tag)) => (repository, Some(tag)),
            None => (named, None),
        };
        let is_meant = |model: &Model| {
            let is_file = self.file.as_deref().is_none_or(|file| {
                let name = file.rsplit('/').next().unwrap_or(file);
                let mut files = model.files.iter().filter_map(|file| file.file_name());
                files.any(|file| file == name)
            });
            is_file
                && repository_of(model).is_some_and(|is| is.eq_ignore_ascii_case(repository))
                && tag.is_none_or(|tag| is_of(model, tag))
        };
        let meant: Vec<usize> = (0..models.len())
            .filter(|at| is_meant(&models[*at]))
            .collect();
        let preferred = PREFERRED.iter().find_map(|tag| {
            let mut meant = meant.iter();
            meant.find(|at| is_of(&models[**at], tag))
        });
        preferred.or(meant.first()).copied()
    }
}

/// Whether `model` is the one a repository has under `tag`.
fn is_of(model: &Model, tag: &str) -> bool {
    if model
        .quantization
        .is_some_and(|is| is.eq_ignore_ascii_case(tag))
    {
        return true;
    }
    let stem = model.path.file_stem().unwrap_or_default();
    let stem = stem.to_string_lossy().to_lowercase();
    let rest = stem.strip_suffix(&tag.to_lowercase());
    rest.is_some_and(|rest| rest.ends_with(['-', '.']))
}

/// The repository `model` came from, `owner/name`, as its folders say it.
fn repository_of(model: &Model) -> Option<String> {
    let folders = model.path.parent()?;
    let mut names = folders
        .components()
        .rev()
        .filter_map(|folder| folder.as_os_str().to_str());
    // As Hugging Face's cache has them.
    let mut cached = names.clone();
    if let Some(cached) = cached.find_map(|name| name.strip_prefix("models--")) {
        return Some(cached.replace("--", "/"));
    }
    let (name, owner) = (names.next()?, names.next()?);
    Some(format!("{owner}/{name}"))
}

#[cfg(test)]
mod tests;
