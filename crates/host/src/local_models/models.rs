//! Which of the files found are models: the parts of one put together, what
//! is no model to talk to left out, each projector given to its models.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::platform::file_identity::{FileIdentities, Native as Identities};
use crate::sha256::hex_digest;

use super::gguf::{Fault, Header};
use super::walk::{Directory, Entry, Walk};
use super::{Finder, Found, MAX_ENTRIES, Model, ModelFolder, Skipped, Source};

/// Architectures that make vectors or speech, and do not converse.
const NOT_CONVERSING: [&str; 12] = [
    "bert",
    "eurobert",
    "gemma-embedding",
    "jina-bert-v2",
    "jina-bert-v3",
    "llama-embed",
    "modern-bert",
    "neo-bert",
    "nomic-bert",
    "nomic-bert-moe",
    "t5encoder",
    "wavtokenizer-dec",
];
/// What llama.cpp starts the file name of a draft head with, which works only
/// beside its model. Further into a name the same marks are a complete model
/// with the head built in, so only the start counts.
const DRAFT_HEADS: [&str; 4] = ["mtp-", "dflash-", "eagle3-", "dspark-"];
/// The longest readable part of an id.
const ID_NAME: usize = 64;

/// What a model file is for.
enum Role {
    Model,
    Projector,
    Other,
}

/// A model, or a projector, in one directory.
struct Candidate<'a> {
    /// The file name without `.gguf` and the part numbers.
    stem: &'a str,
    parts: Vec<&'a Entry>,
    header: Arc<Header>,
}

/// Looks in `folders`, reading at most `limit` directory entries.
pub fn look(
    finder: &Finder,
    folders: &[ModelFolder],
    limit: usize,
    give_up: &AtomicBool,
) -> Option<Found> {
    let mut walk = Walk {
        left: limit,
        directories: Vec::new(),
        unreadable: Vec::new(),
        give_up,
    };
    let mut found = Found::default();
    let mut files = HashSet::new();
    let mut ids = HashSet::new();
    for folder in folders {
        walk.root(&folder.path, folder.source == Source::HuggingFace);
        for directory in std::mem::take(&mut walk.directories) {
            for model in in_directory(finder, folder, &directory, &mut found.skipped, give_up)? {
                // The same file under another name, then another copy or
                // revision under the same name.
                if let Ok(file) = Identities.at(&model.path)
                    && !files.insert(file)
                {
                    continue;
                }
                if ids.insert(model.id.clone()) {
                    found.models.push(model);
                }
            }
        }
    }
    if give_up.load(Ordering::Relaxed) {
        return None;
    }
    sort(&mut found.models);
    found.unreadable = walk.unreadable;
    found.partial = walk.left == 0;
    Some(found)
}

/// Has them stand by name.
pub fn sort(models: &mut [Model]) {
    models.sort_by_cached_key(|model| (model.name.to_lowercase(), model.id.clone()));
}

/// The model the file at `path` is, or is a part of, as a folder of the user's
/// with nothing but its own would have it. Of the files beside it only those of
/// that model and its projector count.
pub fn at(finder: &Finder, path: &Path, give_up: &AtomicBool) -> Option<Model> {
    let folder = ModelFolder {
        source: Source::Folder,
        path: path.parent()?.to_owned(),
    };
    let mut walk = Walk {
        left: MAX_ENTRIES,
        directories: Vec::new(),
        unreadable: Vec::new(),
        give_up,
    };
    let directory = Directory {
        prefix: String::new(),
        files: walk.files(&folder.path),
    };
    let models = in_directory(finder, &folder, &directory, &mut Vec::new(), give_up)?;
    let file = Identities.at(path).ok()?;
    models.into_iter().find(|model| {
        let mut files = model.files.iter();
        files.any(|part| Identities.at(part).is_ok_and(|part| part == file))
    })
}

/// The models of one directory. `None` when the look was given up.
fn in_directory(
    finder: &Finder,
    folder: &ModelFolder,
    directory: &Directory,
    skipped: &mut Vec<Skipped>,
    give_up: &AtomicBool,
) -> Option<Vec<Model>> {
    // The files of one model have its stem and its number of parts.
    let mut groups: BTreeMap<(&str, u32), BTreeMap<u32, &Entry>> = BTreeMap::new();
    for entry in &directory.files {
        let lower = entry.file_name.to_ascii_lowercase();
        if DRAFT_HEADS.iter().any(|head| lower.starts_with(head)) {
            continue;
        }
        let (stem, part, total) = split_name(&entry.file_name);
        groups.entry((stem, total)).or_default().insert(part, entry);
    }
    let mut models = Vec::new();
    let mut projectors = Vec::new();
    'groups: for ((stem, total), parts) in groups {
        if !(1..=total).eq(parts.keys().copied()) {
            continue;
        }
        let mut first = None;
        for (&number, &entry) in &parts {
            if give_up.load(Ordering::Relaxed) {
                return None;
            }
            let why = match finder.header(entry, give_up) {
                Ok(header) if in_place(&header, number, total) => {
                    first.get_or_insert(header);
                    continue;
                }
                Ok(_) => "it is not the part its name says".to_owned(),
                Err(Fault::Bad(why)) => why.to_owned(),
                Err(Fault::Io(err)) => format!("it could not be read: {err}"),
                Err(Fault::GaveUp) => return None,
            };
            skipped.push(Skipped {
                path: entry.path.clone(),
                why,
            });
            continue 'groups;
        }
        let Some(header) = first else {
            continue;
        };
        if header.architecture.is_none() {
            skipped.push(Skipped {
                path: parts[&1].path.clone(),
                why: "it does not say what kind of model it is".to_owned(),
            });
            continue;
        }
        let role = role(&header, total);
        let candidate = Candidate {
            stem,
            parts: parts.into_values().collect(),
            header,
        };
        match role {
            Role::Model => models.push(candidate),
            Role::Projector => projectors.push(candidate),
            Role::Other => {}
        }
    }
    let families: BTreeSet<Vec<String>> = models.iter().map(|model| base(model.stem)).collect();
    Some(
        models
            .into_iter()
            .map(|candidate| {
                let projector = projector_of(&candidate, &projectors, families.len() == 1);
                model(folder, directory, candidate, projector)
            })
            .collect(),
    )
}

/// Whether a file that says which part it is agrees with its name.
fn in_place(header: &Header, number: u32, total: u32) -> bool {
    header.split_no.is_none_or(|no| no == u64::from(number - 1))
        && header
            .split_count
            .is_none_or(|count| count == u64::from(total))
}

fn role(header: &Header, parts: u32) -> Role {
    let architecture = header.architecture.as_deref().unwrap_or_default();
    let kind = header.kind.as_deref().unwrap_or("model");
    if kind == "mmproj" || architecture == "clip" {
        return Role::Projector;
    }
    let embeds = header.pooling_type.is_some_and(|pooling| pooling > 0);
    // A vocabulary has no tensors. The first part of a split model may have
    // none either.
    let vocabulary = parts == 1 && header.tensor_count == 0;
    if kind != "model"
        || embeds
        || header.classifies
        || vocabulary
        || NOT_CONVERSING.contains(&architecture)
    {
        return Role::Other;
    }
    Role::Model
}

fn model(
    folder: &ModelFolder,
    directory: &Directory,
    candidate: Candidate<'_>,
    projector: Option<PathBuf>,
) -> Model {
    let header = candidate.header;
    let files: Vec<PathBuf> = candidate
        .parts
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    Model {
        id: id(folder, &format!("{}{}", directory.prefix, candidate.stem)),
        name: header
            .name
            .clone()
            .unwrap_or_else(|| candidate.stem.to_owned()),
        source: folder.source,
        path: files[0].clone(),
        bytes: candidate
            .parts
            .iter()
            .fold(0, |sum, entry| sum.saturating_add(entry.size)),
        files,
        architecture: header.architecture.clone(),
        size_label: header.size_label.clone(),
        quantization: header.file_type.and_then(quantization),
        context_length: header.context_length,
        layers: header.block_count,
        experts: header.expert_count.is_some_and(|experts| experts > 0),
        chat_template: header.chat_template,
        thinking: header.thinking,
        projector,
    }
}

/// A file name's stem, which part it is and of how many, as llama.cpp names
/// the parts of one model: `<stem>-00001-of-00003.gguf`.
fn split_name(file_name: &str) -> (&str, u32, u32) {
    // The walk takes only names ending in `.gguf`, in either case.
    let stem = &file_name[..file_name.len() - ".gguf".len()];
    let numbered = || {
        let (rest, total) = stem.rsplit_once("-of-")?;
        let (name, part) = rest.rsplit_once('-')?;
        let number = |digits: &str| {
            (digits.len() == 5 && digits.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| digits.parse::<u32>().ok())
                .flatten()
        };
        let (part, total) = (number(part)?, number(total)?);
        (1..=total).contains(&part).then_some((name, part, total))
    };
    numbered().unwrap_or((stem, 1, 1))
}

fn words(stem: &str) -> Vec<String> {
    stem.split(['-', '_', '.', ' '])
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// `words` without the quantization or precision that ends them.
fn without_quantization(mut words: Vec<String>) -> Vec<String> {
    let numbered = |word: &str| {
        ["q", "iq", "tq"].iter().any(|prefix| {
            word.strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        })
    };
    while let Some(last) = words.last() {
        let drop = match last.as_str() {
            "k" | "m" | "s" | "l" | "xl" | "xs" | "xxs" | "nl" | "ud" | "imatrix" | "i1"
            | "f16" | "f32" | "bf16" | "fp16" => true,
            // The end of `Q4_0` and `Q4_1`.
            "0" | "1" => words.len() > 1 && numbered(&words[words.len() - 2]),
            word => numbered(word),
        };
        if !drop {
            break;
        }
        words.pop();
    }
    words
}

/// A model's name without its quantization: the same for every quantization
/// of one model.
fn base(stem: &str) -> Vec<String> {
    without_quantization(words(stem))
}

/// How much of a model's name a projector's name shares with it, `None` when
/// the projector is not for it. `alone` is whether the directory's models are
/// all one model.
fn shared(model: &[String], projector: &str, alone: bool) -> Option<usize> {
    let mut before = words(projector);
    let after = match before.iter().position(|word| word == "mmproj") {
        Some(at) => {
            let after = before.split_off(at + 1);
            before.pop();
            without_quantization(after)
        }
        None => without_quantization(std::mem::take(&mut before)),
    };
    let rest = model.strip_prefix(before.as_slice())?;
    // `mmproj-F16.gguf` and `mmproj-model-f16.gguf` name no model.
    if after.is_empty() || after == ["model"] {
        return (!before.is_empty() || alone).then_some(before.len());
    }
    if rest.starts_with(&after) {
        Some(before.len() + after.len())
    } else if !rest.is_empty() && after.starts_with(rest) {
        Some(before.len() + rest.len())
    } else {
        None
    }
}

fn projector_of(
    model: &Candidate<'_>,
    projectors: &[Candidate<'_>],
    alone: bool,
) -> Option<PathBuf> {
    let name = base(model.stem);
    projectors
        .iter()
        .filter_map(|projector| {
            let score = shared(&name, projector.stem, alone)?;
            Some((score, &projector.parts[0].path))
        })
        // The first of the closest.
        .min_by_key(|(score, _)| std::cmp::Reverse(*score))
        .map(|(_, path)| path.clone())
}

/// A model's id: its source, its name there made of safe characters, and a
/// hash that keeps names apart that those characters do not.
fn id(folder: &ModelFolder, name: &str) -> String {
    let tag = match folder.source {
        Source::HuggingFace => "hf",
        Source::LmStudio => "lms",
        Source::LlamaCpp => "llama",
        Source::Folder => "dir",
    };
    // Two folders of the user's may each hold a file of one name.
    let within = match folder.source {
        Source::Folder => folder.path.to_string_lossy(),
        _ => Default::default(),
    };
    let hash = hex_digest(format!("{tag}\0{within}\0{name}").as_bytes());
    let mut readable = String::new();
    for c in name.chars() {
        if readable.len() == ID_NAME {
            break;
        }
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            readable.push(c);
        } else if !readable.ends_with('-') {
            readable.push('-');
        }
    }
    format!("{tag}-{}-{}", readable.trim_matches('-'), &hash[..10])
}

/// The name of a `general.file_type`, as llama.cpp numbers them.
fn quantization(file_type: u64) -> Option<&'static str> {
    Some(match file_type {
        0 => "F32",
        1 => "F16",
        2 => "Q4_0",
        3 => "Q4_1",
        7 => "Q8_0",
        8 => "Q5_0",
        9 => "Q5_1",
        10 => "Q2_K",
        11 => "Q3_K_S",
        12 => "Q3_K_M",
        13 => "Q3_K_L",
        14 => "Q4_K_S",
        15 => "Q4_K_M",
        16 => "Q5_K_S",
        17 => "Q5_K_M",
        18 => "Q6_K",
        19 => "IQ2_XXS",
        20 => "IQ2_XS",
        21 => "Q2_K_S",
        22 => "IQ3_XS",
        23 => "IQ3_XXS",
        24 => "IQ1_S",
        25 => "IQ4_NL",
        26 => "IQ3_S",
        27 => "IQ3_M",
        28 => "IQ2_S",
        29 => "IQ2_M",
        30 => "IQ4_XS",
        31 => "IQ1_M",
        32 => "BF16",
        36 => "TQ1_0",
        37 => "TQ2_0",
        38 => "MXFP4",
        39 => "NVFP4",
        40 => "Q1_0",
        41 => "Q2_0",
        42 => "F8_E4M3",
        _ => return None,
    })
}
