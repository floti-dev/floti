//! The file llama.cpp's router reads its models from, a section for each.
//!
//! Only what llama.cpp cannot work out by itself is in it: it fits a model to
//! the card on its own, leaving a gigabyte free, and what the user set goes
//! before anything of ours.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use floti_protocol::channels::local_models::{LocalModelFit, LocalModelOptions};
use floti_protocol::channels::workspace::{
    HostSettings, LOCAL_MODEL_CARD_AUTOMATIC, LOCAL_MODEL_CARD_NONE,
};

use crate::local_models::computer::{self, Hardware};
use crate::platform::cores::Cores;

const MIB: u64 = 1 << 20;

/// The smallest context an agent's first message and tools leave room in,
/// which llama.cpp goes below for a faster fit otherwise.
pub const CONTEXT_FLOOR: u32 = 32 * 1024;

/// What llama.cpp keeps of conversations in memory by itself, in MiB.
const CACHE_BY_ITSELF: u64 = 8192;

/// A model as the router is told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub path: PathBuf,
    pub projector: Option<PathBuf>,
    pub bytes: u64,
    pub context_max: Option<u64>,
    /// Whether it is on a hard disk, where reading it as it is needed takes
    /// many times as long as reading it whole.
    pub on_hard_disk: bool,
    pub options: Option<LocalModelOptions>,
}

/// Why llama.cpp cannot be told of the model called `name` in these files, a
/// sentence. Its file takes a value to the end of the line or to the first `;`
/// or `#`, and has no way to write one of those in it.
pub fn problem(name: &str, path: &Path, projector: Option<&Path>) -> Option<&'static str> {
    if name.chars().any(char::is_control) {
        return Some(CONTROL);
    }
    let paths = std::iter::once(path).chain(projector);
    let mut problems = paths.filter_map(|path| match path.to_str() {
        None => Some("llama.cpp can't open it: its path is no text."),
        Some(path) if path.chars().any(char::is_control) => Some(CONTROL),
        Some(path) if path.contains(COMMENT) => {
            Some("llama.cpp can't open it: its path has a ; or # in it.")
        }
        Some(_) => None,
    });
    problems.next()
}

/// What is said of a model whose path or name has one.
pub const CONTROL: &str = "Its path or name has a line break or another control character in it.";

/// What begins a comment in the preset file, wherever it is.
const COMMENT: [char; 2] = [';', '#'];

/// One line of a section.
type Line = (String, String);

/// The preset file for `entries`. `device` is what llama.cpp calls the card
/// the user chose, or `None` to leave the choice to it.
pub fn write(
    entries: &[Entry],
    hardware: &Hardware,
    settings: &HostSettings,
    device: Option<&str>,
) -> String {
    let mut all: Vec<Line> = vec![("fit-ctx".into(), CONTEXT_FLOOR.to_string())];
    if settings.local_model_card == LOCAL_MODEL_CARD_NONE {
        all.push(("device".into(), "none".into()));
    } else if let Some(device) = device {
        all.push(("device".into(), device.into()));
    }
    if let Some(threads) = hardware.cores.as_ref().and_then(threads) {
        all.push(("threads".into(), threads.to_string()));
    }
    let mut file = "version = 1\n".to_owned();
    section(&mut file, "*", &all);
    for entry in entries {
        section(&mut file, &entry.id, &lines(entry, hardware, settings));
    }
    file
}

fn section(file: &mut String, name: &str, lines: &[Line]) {
    file.push_str(&format!("\n[{name}]\n"));
    for (key, value) in lines {
        file.push_str(&format!("{key} = {value}\n"));
    }
}

fn lines(entry: &Entry, hardware: &Hardware, settings: &HostSettings) -> Vec<Line> {
    let options = entry.options.clone().unwrap_or_default();
    let mut lines: Vec<Line> = vec![("model".into(), entry.path.to_string_lossy().into_owned())];
    if let Some(projector) = &entry.projector {
        lines.push(("mmproj".into(), projector.to_string_lossy().into_owned()));
    }
    let context_max = entry.context_max.and_then(|max| u32::try_from(max).ok());
    match options.context_size {
        Some(size) => lines.push(("ctx-size".into(), size.to_string())),
        // One that knows less than the floor is given all it knows.
        None => {
            if let Some(max) = context_max.filter(|max| *max < CONTEXT_FLOOR) {
                lines.push(("fit-ctx".into(), max.to_string()));
            }
        }
    }
    let card = computer::chosen(hardware.cards(), &settings.local_model_card)
        .and_then(|at| hardware.cards()[at].memory);
    if let (Some(limit), Some(card)) = (options.card_limit, card) {
        let left = card.saturating_sub(limit).max(computer::CARD_ROOM);
        lines.push(("fit-target".into(), (left / MIB).to_string()));
    }
    let limit = options.memory_limit.or(settings.local_model_memory_limit);
    if let Some(limit) = limit {
        // Half of what the model leaves of it, at most.
        let cache = (limit.saturating_sub(entry.bytes) / 2 / MIB).min(CACHE_BY_ITSELF);
        lines.push(("cache-ram".into(), cache.to_string()));
    }
    let room = limit.or(hardware.memory.map(computer::memory_by_itself));
    // What stays in memory is read over and over, unlike what goes to the card.
    let on_card = computer::fit(entry.bytes, entry.options.as_ref(), hardware, settings)
        == LocalModelFit::Card;
    if entry.on_hard_disk && !on_card && room.is_some_and(|room| entry.bytes <= room) {
        lines.push(("load-mode".into(), "none".into()));
    }
    // Checked when they were set; a file somebody wrote by hand was not.
    let own = extra(options.extra.as_deref().unwrap_or_default()).unwrap_or_default();
    let set: BTreeSet<&str> = own.iter().map(|(key, _)| meaning(key)).collect();
    lines.retain(|(key, _)| !set.contains(meaning(key)));
    lines.extend(own);
    lines
}

/// The threads to work with, where the processor has cores that are slower or
/// farther from one another than llama.cpp, which counts all, allows for: the
/// fast ones of the group that has the most of them.
fn threads(cores: &Cores) -> Option<u32> {
    let groups = cores.groups.as_deref().unwrap_or_default();
    let in_group = groups.iter().map(|one| one.fast.unwrap_or(one.cores)).max();
    let most = in_group.or(cores.fast)?;
    (most > 0 && most < cores.physical).then_some(most)
}

/// What a key is another word for, for those Floti writes itself.
fn meaning(key: &str) -> &str {
    match key {
        "t" => "threads",
        "lm" => "load-mode",
        _ => key,
    }
}

/// What a user sets a key under instead: it has a field of its own, which the
/// rest of Floti goes by, such as the context programs are told of.
fn field_of(key: &str) -> Option<&'static str> {
    Some(match key {
        "c" | "ctx-size" | "fitc" | "fit-ctx" => "Context size",
        "fitt" | "fit-target" => "Graphics card limit",
        "cram" | "cache-ram" => "Memory limit",
        "sleep-idle-seconds" => "Keep loaded",
        "dev" | "device" => "Graphics card",
        _ => return None,
    })
}

/// The options a user can set: those that tune how the model runs, as build
/// 13368 of llama.cpp has them. Any other is refused, so one a newer build adds
/// is until it is looked at. None that fetches something, writes a file, runs a
/// program or opens an address belongs here, nor one that is Floti's to give.
#[rustfmt::skip]
const TUNING: [&str; 249] = [
    // The context, batches and the threads that work on them.
    "b", "batch-size", "C", "cache-prompt", "cache-reuse", "Cb", "cb",
    "checkpoint-min-step", "cms", "cont-batching", "context-shift", "cpu-mask",
    "cpu-mask-batch", "cpu-range", "cpu-range-batch", "cpu-strict", "cpu-strict-batch", "Cr",
    "Crb", "ctx-checkpoints", "ctxcp", "image-max-tokens", "image-min-tokens",
    "keep", "kv-unified", "kv-unified-per-slot", "kvu", "mtmd-batch-max-tokens",
    "no-cache-prompt", "no-cont-batching", "no-context-shift", "no-kv-unified", "no-kvu",
    "nocb", "np", "numa", "parallel", "poll", "poll-batch", "prio", "prio-batch",
    "slot-prompt-similarity", "sps", "swa-checkpoints", "swa-full", "t", "tb", "threads",
    "threads-batch", "ub", "ubatch-size",
    // What goes to the card, and what stays in memory and how.
    "cache-idle-slots", "cache-type-k", "cache-type-v", "cmoe", "cpu-moe", "ctk", "ctv", "fa",
    "fit", "flash-attn", "gpu-layers", "kv-offload", "kvo", "lazy-mode", "lm", "load-mode", "lzm",
    "main-gpu", "mg", "mmdev", "mmproj-device", "mmproj-offload", "moe-cache-cpu-share",
    "moe-cache-mib", "n-cpu-ffn", "n-cpu-moe", "n-gpu-layers", "ncffn", "ncmoe", "ngl", "nkvo",
    "no-cache-idle-slots", "no-host", "no-kv-offload", "no-mmproj-offload", "no-op-offload",
    "no-repack", "nr", "op-offload", "ot", "override-tensor", "repack", "sm", "split-mode",
    "tensor-split", "ts",
    // Positions beyond the context it was trained for.
    "rope-freq-base", "rope-freq-scale", "rope-scale", "rope-scaling", "yarn-attn-factor",
    "yarn-beta-fast", "yarn-beta-slow", "yarn-ext-factor", "yarn-orig-ctx",
    // Speculative decoding.
    "cache-type-k-draft", "cache-type-v-draft", "Cbd", "Cd", "cmoed", "cpu-mask-batch-draft",
    "cpu-mask-draft", "cpu-moe-draft", "cpu-range-draft", "cpu-strict-batch-draft",
    "cpu-strict-draft", "Crd", "ctkd", "ctvd", "devd", "device-draft", "draft", "draft-max",
    "draft-min", "draft-n", "draft-n-min", "draft-p-min", "draft-p-split", "gpu-layers-draft",
    "lcs", "lookup-cache-static", "md", "model-draft", "n-cpu-moe-draft", "n-gpu-layers-draft",
    "ncmoed", "ngld", "no-spec-draft-backend-sampling", "otd", "override-tensor-draft",
    "poll-batch-draft", "poll-draft", "prio-batch-draft", "prio-draft",
    "spec-draft-backend-sampling", "spec-draft-cpu-mask", "spec-draft-cpu-mask-batch",
    "spec-draft-cpu-moe", "spec-draft-cpu-range", "spec-draft-cpu-strict",
    "spec-draft-cpu-strict-batch", "spec-draft-device", "spec-draft-model",
    "spec-draft-n-cpu-moe", "spec-draft-n-max", "spec-draft-n-min", "spec-draft-n-ubatch",
    "spec-draft-ncmoe", "spec-draft-ngl", "spec-draft-override-tensor", "spec-draft-p-min",
    "spec-draft-p-split", "spec-draft-poll", "spec-draft-poll-batch", "spec-draft-prio",
    "spec-draft-prio-batch", "spec-draft-sampling", "spec-draft-threads",
    "spec-draft-threads-batch", "spec-draft-type-k", "spec-draft-type-v",
    "spec-ngram-map-k-min-hits", "spec-ngram-map-k-size-m", "spec-ngram-map-k-size-n",
    "spec-ngram-map-k4v-min-hits", "spec-ngram-map-k4v-size-m", "spec-ngram-map-k4v-size-n",
    "spec-ngram-min-hits", "spec-ngram-mod-n-match", "spec-ngram-mod-n-max",
    "spec-ngram-mod-n-min", "spec-ngram-simple-min-hits", "spec-ngram-simple-size-m",
    "spec-ngram-simple-size-n", "spec-ngram-size-m", "spec-ngram-size-n", "spec-type", "tbd",
    "td", "threads-batch-draft", "threads-draft",
    // How words are chosen, where the program does not say.
    "adaptive-decay", "adaptive-target", "backend-sampling", "bs", "dry-allowed-length",
    "dry-base", "dry-multiplier", "dry-penalty-last-n", "dry-sequence-breaker", "dynatemp-exp",
    "dynatemp-range", "frequency-penalty", "ignore-eos", "l", "logit-bias", "min-p", "mirostat",
    "mirostat-ent", "mirostat-lr", "n", "n-predict", "predict", "presence-penalty",
    "repeat-last-n", "repeat-penalty", "s", "sampler-seq", "samplers", "sampling-seq", "seed",
    "temp", "temperature", "top-k", "top-n-sigma", "top-nsigma", "top-p", "typical",
    "typical-p", "xtc-probability", "xtc-threshold",
    // Templates and reasoning.
    "chat-template", "chat-template-file", "chat-template-kwargs", "jinja", "no-jinja",
    "no-prefill-assistant", "no-reasoning-preserve", "no-skip-chat-parsing",
    "prefill-assistant", "rea", "reasoning", "reasoning-budget", "reasoning-budget-message",
    "reasoning-effort", "reasoning-format", "reasoning-preserve", "skip-chat-parsing",
];

/// Those of them that name a file.
const FILES: [&str; 6] = [
    "chat-template-file",
    "lcs",
    "lookup-cache-static",
    "md",
    "model-draft",
    "spec-draft-model",
];

/// Whether `value` is the full path of a file on this computer: a network path
/// has llama.cpp open an address.
fn is_here(value: &str) -> bool {
    let is_slash = |c: char| c == '/' || c == '\\';
    let begins_with_two = value.chars().take(2).filter(|c| is_slash(*c)).count() == 2;
    Path::new(value).is_absolute() && !begins_with_two
}

/// The user's further words, as they would be typed after `llama-server`, as
/// lines of a section. Refused with a sentence.
pub fn extra(words: &[String]) -> Result<Vec<Line>, String> {
    let mut lines: Vec<Line> = Vec::new();
    let mut words = words.iter().map(|word| word.trim()).peekable();
    while let Some(word) = words.next() {
        let name = word.strip_prefix("--").or_else(|| word.strip_prefix('-'));
        let Some(name) = name.filter(|name| is_name(name)) else {
            return Err(format!("“{word}” is not an option of llama.cpp."));
        };
        let (key, value) = match name.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (name, words.next_if(|next| !is_option(next))),
        };
        let option = word.split('=').next().unwrap_or(word);
        // llama.cpp takes a `_` for a `-`.
        let key = key.replace('_', "-");
        if let Some(field) = field_of(&key) {
            return Err(format!("Set it under {field}."));
        }
        if !TUNING.contains(&key.as_str()) {
            return Err(format!("{option} can't be set here."));
        }
        if FILES.contains(&key.as_str()) && !value.is_some_and(is_here) {
            return Err(format!(
                "{option} takes the full path of a file on this computer."
            ));
        }
        let value = value.unwrap_or("true");
        if value.contains(COMMENT) || value.chars().any(char::is_control) {
            return Err(format!(
                "What {option} is set to can't have a ;, a # or a line break in it."
            ));
        }
        lines.push((key, value.to_owned()));
    }
    Ok(lines)
}

/// Whether `word` begins another option, rather than being a number below 0.
fn is_option(word: &str) -> bool {
    let rest = word.trim_start_matches('-');
    rest.len() < word.len() && rest.starts_with(|c: char| c.is_ascii_alphabetic())
}

fn is_name(name: &str) -> bool {
    let key = name.split('=').next().unwrap_or_default();
    key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// What llama.cpp calls the card called `name`, from what `--list-devices`
/// printed: a line such as `  CUDA0: NVIDIA GeForce RTX 3060 (12287 MiB, …)`.
/// `None` where the setting leaves the choice to it, or no line is the card's.
pub fn device(listed: &str, hardware: &Hardware, settings: &HostSettings) -> Option<String> {
    let setting = settings.local_model_card.as_str();
    if setting == LOCAL_MODEL_CARD_AUTOMATIC || setting == LOCAL_MODEL_CARD_NONE {
        return None;
    }
    let cards = hardware.cards();
    let at = computer::chosen(cards, setting)?;
    let name = &cards[at].name;
    // The second of two alike is the second listed.
    let before = cards[..at].iter().filter(|card| card.name == *name).count();
    let alike = listed.lines().filter_map(|line| {
        let (device, card) = line.trim().split_once(": ")?;
        let is_device = !device.is_empty() && device.chars().all(|c| c.is_ascii_alphanumeric());
        (is_device && card.starts_with(name.as_str())).then(|| device.to_owned())
    });
    alike.into_iter().nth(before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::cores::Group;
    use crate::platform::graphics::{Card, Cuda, Maker};
    use crate::workspace::settings::defaults;

    const GB: u64 = 1 << 30;

    fn card(name: &str) -> Card {
        Card {
            name: name.to_owned(),
            maker: Maker::Nvidia,
            memory: Some(12 * GB),
            shares_memory: Some(false),
            free: None,
            cuda: Cuda::Unknown,
            vulkan: None,
            metal: None,
        }
    }

    fn hardware() -> Hardware {
        Hardware {
            cards: Some(vec![card("A Card")]),
            memory: Some(32 * GB),
            cores: None,
        }
    }

    fn entry(options: LocalModelOptions) -> Entry {
        Entry {
            id: "one-1".into(),
            path: "/models/one.gguf".into(),
            projector: None,
            bytes: 4 * GB,
            context_max: Some(131_072),
            on_hard_disk: false,
            options: Some(options),
        }
    }

    /// The lines of the model's own section.
    fn own(entry: &Entry, settings: &HostSettings) -> Vec<String> {
        let file = write(std::slice::from_ref(entry), &hardware(), settings, None);
        let (_, section) = file.split_once("[one-1]\n").expect("its section");
        section.lines().map(str::to_owned).collect()
    }

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_model_with_nothing_set_is_left_to_llama_cpp() {
        let file = write(
            &[entry(LocalModelOptions::default())],
            &hardware(),
            &defaults(),
            None,
        );
        assert_eq!(
            file,
            "version = 1\n\n[*]\nfit-ctx = 32768\n\n[one-1]\nmodel = /models/one.gguf\n"
        );
    }

    #[test]
    fn what_the_user_set_is_passed_on() {
        let set = entry(LocalModelOptions {
            context_size: Some(16384),
            card_limit: Some(8 * GB),
            memory_limit: Some(6 * GB),
            keep_loaded_minutes: Some(5),
            extra: Some(words(&[
                "--top-k",
                "20",
                "--jinja",
                "--temp=-1",
                "-ngl",
                "-1",
            ])),
        });
        assert_eq!(
            own(&set, &defaults()),
            [
                "model = /models/one.gguf",
                "ctx-size = 16384",
                "fit-target = 4096",
                "cache-ram = 1024",
                "top-k = 20",
                "jinja = true",
                "temp = -1",
                "ngl = -1",
            ]
        );
    }

    #[test]
    fn a_word_of_the_users_stands_in_for_what_floti_would_write() {
        let mut set = entry(LocalModelOptions {
            extra: Some(words(&["-lm", "mmap"])),
            ..LocalModelOptions::default()
        });
        set.on_hard_disk = true;
        set.bytes = 16 * GB;
        assert_eq!(
            own(&set, &defaults()),
            ["model = /models/one.gguf", "lm = mmap"]
        );
    }

    #[test]
    fn a_model_on_a_hard_disk_that_stays_in_memory_is_read_whole_where_that_allows() {
        let mut one = entry(LocalModelOptions::default());
        one.on_hard_disk = true;
        let whole = "load-mode = none".to_owned();
        assert!(!own(&one, &defaults()).contains(&whole));
        one.bytes = 16 * GB;
        assert!(own(&one, &defaults()).contains(&whole));
        one.bytes = 30 * GB;
        assert!(!own(&one, &defaults()).contains(&whole));
    }

    #[test]
    fn a_model_that_knows_less_than_the_floor_gets_all_it_knows() {
        let mut one = entry(LocalModelOptions::default());
        one.context_max = Some(8192);
        assert!(own(&one, &defaults()).contains(&"fit-ctx = 8192".to_owned()));
    }

    #[test]
    fn an_option_that_does_not_tune_the_model_is_refused_by_its_name() {
        for word in [
            "--host",
            "--port=1",
            "--api-key",
            "-m",
            "--models-dir",
            "--tools",
            "--hf-repo",
            "--hf_repo",
            "--spec-draft-hf",
            "--mmproj-url",
            "--LLAMA_ARG_HOST",
            "--connect",
            "--rpc",
            "--log-file",
            "-lcd",
            "--slot-save-path",
            "--video-ffmpeg-dir",
            // Another option than `-c`, and one nobody has looked at.
            "-CTX-SIZE",
            "--of-a-newer-build",
        ] {
            let option = word.split('=').next().unwrap();
            assert_eq!(
                extra(&words(&[word, "x"])).unwrap_err(),
                format!("{option} can't be set here.")
            );
        }
        for (word, field) in [
            ("-c", "Context size"),
            ("--ctx_size=4096", "Context size"),
            ("--fit-ctx", "Context size"),
            ("-fitt", "Graphics card limit"),
            ("--cache-ram", "Memory limit"),
            ("--sleep-idle-seconds", "Keep loaded"),
            ("--device", "Graphics card"),
        ] {
            let why = extra(&words(&[word, "1"])).unwrap_err();
            assert_eq!(why, format!("Set it under {field}."), "{word}");
        }
        for word in ["top-k", "[x]", "--", "--a]b", ""] {
            assert!(extra(&words(&[word])).is_err(), "{word}");
        }
        let taken = extra(&words(&["-C", "0xff", "--flash_attn", "on"])).unwrap();
        let line = |key: &str, value: &str| (key.to_owned(), value.to_owned());
        assert_eq!(taken, [line("C", "0xff"), line("flash-attn", "on")]);
    }

    #[test]
    fn a_path_that_would_say_more_than_itself_in_the_file_is_told() {
        let of = |path: &str, projector: Option<&str>| {
            problem("A model", Path::new(path), projector.map(Path::new))
        };
        assert_eq!(
            problem("A\nmodel", Path::new("/a.gguf"), None),
            Some(CONTROL)
        );
        assert_eq!(of("/models/a [b] = c.gguf", None), None);
        assert_eq!(of("/models/a\nhost = 0.0.0.0.gguf", None), Some(CONTROL));
        assert_eq!(of("/a.gguf", Some("/models/a\r[b].gguf")), Some(CONTROL));
        for path in ["/models/a;b.gguf", "/c#/a.gguf"] {
            assert!(of(path, None).unwrap().contains("; or #"), "{path}");
        }
        for value in ["1\nhost = 0.0.0.0", "1;2", "#"] {
            let said = extra(&words(&["--temp", value])).unwrap_err();
            assert!(said.starts_with("What --temp is set to"), "{said}");
        }
    }

    #[test]
    fn a_file_has_to_be_on_this_computer() {
        let here = std::env::temp_dir().join("a draft.gguf");
        let here = here.to_string_lossy();
        assert_eq!(
            extra(&words(&["-md", &here])).unwrap(),
            [("md".to_owned(), here.into_owned())]
        );
        for value in [
            r"\\server\share\draft.gguf",
            "//server/share/draft.gguf",
            r"\/server/share/draft.gguf",
            "https://example.com/draft.gguf",
            "draft.gguf",
        ] {
            assert!(extra(&words(&["-md", value])).is_err(), "{value}");
        }
        assert!(extra(&words(&["--chat-template-file"])).is_err());
    }

    #[test]
    fn threads_are_the_fast_cores_of_one_group() {
        let group = |cores, fast| Group { cores, fast };
        let cores = |physical, fast, groups: Option<Vec<Group>>| Cores {
            physical,
            fast,
            groups,
        };
        let two = vec![group(8, None), group(8, None)];
        assert_eq!(threads(&cores(16, None, Some(two))), Some(8));
        let mixed = vec![group(16, Some(8))];
        assert_eq!(threads(&cores(16, Some(8), Some(mixed))), Some(8));
        // All alike and together: llama.cpp counts them itself.
        assert_eq!(threads(&cores(8, None, Some(vec![group(8, None)]))), None);
        assert_eq!(threads(&cores(8, None, None)), None);
    }

    #[test]
    fn the_card_chosen_is_named_as_llama_cpp_names_it() {
        let listed = "Available devices:\n  Vulkan0: Graphics (16 MiB, 8 MiB free)\n  \
                      Vulkan1: A Card (12287 MiB, 11000 MiB free)\n  Vulkan2: A Card (12287 MiB)\n";
        let hardware = Hardware {
            cards: Some(vec![card("A Card"), card("A Card")]),
            ..hardware()
        };
        let named = |setting: &str| {
            let settings = HostSettings {
                local_model_card: setting.to_owned(),
                ..defaults()
            };
            device(listed, &hardware, &settings)
        };
        assert_eq!(named("a-card").as_deref(), Some("Vulkan1"));
        assert_eq!(named("a-card-2").as_deref(), Some("Vulkan2"));
        assert_eq!(named(LOCAL_MODEL_CARD_AUTOMATIC), None);
        assert_eq!(named(LOCAL_MODEL_CARD_NONE), None);
    }
}
