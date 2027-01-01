//! The file llama.cpp's router reads its models from, a section for each.
//!
//! Only what llama.cpp cannot work out by itself is in it: it fits a model to
//! the card on its own, leaving a gigabyte free, and what the user set goes
//! before anything of ours.

use std::hash::{DefaultHasher, Hash, Hasher};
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
    /// What a preset file of the user's sets, which their options go before.
    pub file: FromFile,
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
        file.push_str(&section_of(entry, hardware, settings));
    }
    file
}

/// The section of one model, as [`write`] has it.
pub fn section_of(entry: &Entry, hardware: &Hardware, settings: &HostSettings) -> String {
    let mut text = String::new();
    section(&mut text, &entry.id, &lines(entry, hardware, settings));
    text
}

fn section(file: &mut String, name: &str, lines: &[Line]) {
    file.push_str(&format!("\n[{name}]\n"));
    for (key, value) in lines {
        file.push_str(&format!("{key} = {value}\n"));
    }
}

/// What Floti works out, then what the user's preset file says, then what the
/// user set, for the model or the computer, each in place of what is before it.
fn lines(entry: &Entry, hardware: &Hardware, settings: &HostSettings) -> Vec<Line> {
    let options = entry.options.clone().unwrap_or_default();
    let mut lines: Vec<Line> = vec![("model".into(), entry.path.to_string_lossy().into_owned())];
    if let Some(projector) = &entry.projector {
        lines.push(("mmproj".into(), projector.to_string_lossy().into_owned()));
    }
    let context_size = options.context_size.or(entry.file.context_size);
    let context_max = entry.context_max.and_then(|max| u32::try_from(max).ok());
    match (context_size, context_max) {
        (Some(size), _) => lines.push(("ctx-size".into(), size.to_string())),
        // One that knows less than the floor is given all it knows.
        (None, Some(max)) if max < CONTEXT_FLOOR => {
            lines.push(("fit-ctx".into(), max.to_string()));
        }
        _ => {}
    }
    let limit = options.memory_limit.or(settings.local_model_memory_limit);
    let room = limit.or(hardware.memory.map(computer::memory_by_itself));
    // What stays in memory is read over and over, unlike what goes to the card.
    let on_card = computer::fit(entry.bytes, entry.options.as_ref(), hardware, settings)
        == LocalModelFit::Card;
    if entry.on_hard_disk && !on_card && room.is_some_and(|room| entry.bytes <= room) {
        lines.push(("load-mode".into(), "none".into()));
    }

    // The card is the user's to choose for every model.
    let has_card = settings.local_model_card != LOCAL_MODEL_CARD_AUTOMATIC;
    for line in &entry.file.lines {
        if !(has_card && option_of(&line.0) == Some(DEVICE)) {
            put(&mut lines, line.clone());
        }
    }

    let card = computer::chosen(hardware.cards(), &settings.local_model_card)
        .and_then(|at| hardware.cards()[at].memory);
    if let (Some(limit), Some(card)) = (options.card_limit, card) {
        let left = card.saturating_sub(limit).max(computer::CARD_ROOM);
        put(&mut lines, ("fit-target".into(), (left / MIB).to_string()));
    }
    if let Some(limit) = limit {
        // Half of what the model leaves of it, at most.
        let cache = (limit.saturating_sub(entry.bytes) / 2 / MIB).min(CACHE_BY_ITSELF);
        put(&mut lines, ("cache-ram".into(), cache.to_string()));
    }
    // Checked when they were set; a file somebody wrote by hand was not.
    let own = extra(options.extra.as_deref().unwrap_or_default()).unwrap_or_default();
    for line in own {
        put(&mut lines, line);
    }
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

/// The options with a field of their own, which the rest of Floti goes by, such
/// as the context programs are told of. Written as [`TUNING`] is.
const CONTEXT: &str = "c ctx-size LLAMA_ARG_CTX_SIZE";
const FIT_CONTEXT: &str = "fitc fit-ctx LLAMA_ARG_FIT_CTX";
const FIT_TARGET: &str = "fitt fit-target LLAMA_ARG_FIT_TARGET";
const CACHE_MEMORY: &str = "cram cache-ram LLAMA_ARG_CACHE_RAM";
const SLEEP: &str = "sleep-idle-seconds";
const DEVICE: &str = "dev device LLAMA_ARG_DEVICE";

/// What a user sets each of them under.
const FIELDS: [(&str, &str); 6] = [
    (CONTEXT, "Context size"),
    (FIT_CONTEXT, "Context size"),
    (FIT_TARGET, "Graphics card limit"),
    (CACHE_MEMORY, "Memory limit"),
    (SLEEP, "Keep loaded"),
    (DEVICE, "Graphics card"),
];

/// The option `key` names, as the lists here have it, so that two names of one
/// are known for that. `None` for one that is in neither.
fn option_of(key: &str) -> Option<&'static str> {
    let fields = FIELDS.iter().map(|(option, _)| *option);
    fields.chain(TUNING).find(|option| {
        let mut names = option.split(' ');
        names.any(|name| name.trim_start_matches('!') == key)
    })
}

/// Whether `key` turns `option` off.
fn is_negated(option: &str, key: &str) -> bool {
    let mut names = option.split(' ');
    names.any(|name| name.strip_prefix('!') == Some(key))
}

/// The longest name of `option` that sets it.
fn name_of(option: &'static str) -> &'static str {
    let names = option.split(' ');
    // A variable is in capitals, and so are some of the short names.
    let mut names = names.filter(|name| !name.starts_with('!') && !name.contains('_'));
    names.next_back().unwrap_or(option)
}

/// Has `lines` set what `line` does as `line` has it.
fn put(lines: &mut Vec<Line>, line: Line) {
    let option = option_of(&line.0);
    lines.retain(|(key, _)| *key != line.0 && (option.is_none() || option_of(key) != option));
    lines.push(line);
}

/// What a preset file of the user's sets of one model.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FromFile {
    pub context_size: Option<u32>,
    pub keep_loaded_minutes: Option<u32>,
    lines: Vec<Line>,
}

/// One option as a preset file sets it, by its name in the lists here.
pub type Set = (&'static str, String);

/// What `key` sets, in a preset file of the user's in `folder`. `Ok(None)` for
/// an option that is not the file's to set here.
///
/// # Errors
///
/// What it takes, where that is not `value`: the end of a sentence.
pub fn of_file(key: &str, value: &str, folder: &Path) -> Result<Option<Set>, String> {
    // llama.cpp takes a `_` for a `-` on its command line.
    let dashed = key.replace('_', "-");
    let Some(option) = option_of(key).or_else(|| option_of(&dashed)) else {
        return Ok(None);
    };
    if value.chars().any(char::is_control) {
        return Err(format!("{key} has a control character in it"));
    }
    if [CONTEXT, SLEEP].contains(&option) && value.parse::<i32>().is_err() {
        return Err(format!("{key} takes a whole number"));
    }
    if FILES.contains(&name_of(option)) {
        return Ok(path_in(folder, value).map(|path| (option, path)));
    }
    let value = if is_negated(option, &dashed) {
        let is_on = ["on", "enabled", "true", "1"].contains(&value);
        (if is_on { "false" } else { "true" }).to_owned()
    } else {
        value.to_owned()
    };
    Ok(Some((option, value)))
}

/// The full path of the file `value` names in a preset file in `folder`, or
/// `None` for one Floti's own file cannot have. Every path of a preset file is
/// checked here, as it is once the folder is before it.
pub fn path_in(folder: &Path, value: &str) -> Option<String> {
    let path = folder.join(value).into_os_string().into_string().ok()?;
    let fits = !path.contains(COMMENT) && !path.chars().any(char::is_control);
    (!value.is_empty() && is_here(&path) && fits).then_some(path)
}

/// Tells the options a section has from others.
pub fn mark(section: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    section.hash(&mut hasher);
    hasher.finish()
}

impl FromFile {
    /// Of what was `set`, for a model trained with `context_max`.
    pub fn new(set: impl IntoIterator<Item = Set>, context_max: Option<u64>) -> Self {
        let mut from = Self::default();
        for (option, value) in set {
            let number = value.parse::<i32>().ok();
            match option {
                // 0 is all it was trained with.
                CONTEXT => {
                    let set = number.and_then(|size| u32::try_from(size).ok());
                    let all = context_max.and_then(|max| u32::try_from(max).ok());
                    from.context_size = set.filter(|size| *size > 0).or(all);
                }
                // Below 0 is never, which it is by itself.
                SLEEP => {
                    let seconds = number.and_then(|seconds| u32::try_from(seconds).ok());
                    from.keep_loaded_minutes = seconds.map(|seconds| seconds.div_ceil(60));
                }
                _ => from.lines.push((name_of(option).to_owned(), value)),
            }
        }
        from
    }

    /// As clients are told of it, `None` where it sets nothing. What a memory
    /// limit of the user's goes before is left out where there `is_limited` one.
    pub fn told(&self, is_limited: bool) -> Option<LocalModelOptions> {
        let lines = self.lines.iter();
        let lines = lines.filter(|(key, _)| !(is_limited && option_of(key) == Some(CACHE_MEMORY)));
        let words = lines.flat_map(|(key, value)| {
            let value = (value != "true").then(|| value.clone());
            std::iter::once(format!("--{key}")).chain(value)
        });
        let words: Vec<String> = words.collect();
        let options = LocalModelOptions {
            context_size: self.context_size,
            keep_loaded_minutes: self.keep_loaded_minutes,
            extra: (!words.is_empty()).then_some(words),
            ..LocalModelOptions::default()
        };
        (!options.is_automatic()).then_some(options)
    }
}

/// The options a user can set: those that tune how the model runs, as build
/// 13368 of llama.cpp has them. Any other is refused, so one a newer build adds
/// is until it is looked at. None that fetches something, writes a file, runs a
/// program or opens an address belongs here, nor one that is Floti's to give.
///
/// Each is all the names one option has, a `!` before one that turns it off, and
/// its variable, which a preset file can name it by.
#[rustfmt::skip]
const TUNING: [&str; 150] = [
    // The context, batches and the threads that work on them.
    "b batch-size LLAMA_ARG_BATCH",
    "C cpu-mask",
    "cache-prompt !no-cache-prompt LLAMA_ARG_CACHE_PROMPT",
    "cache-reuse LLAMA_ARG_CACHE_REUSE",
    "Cb cpu-mask-batch",
    "cb cont-batching !nocb !no-cont-batching LLAMA_ARG_CONT_BATCHING",
    "cms checkpoint-min-step LLAMA_ARG_CHECKPOINT_MIN_SPACING_NT",
    "context-shift !no-context-shift LLAMA_ARG_CONTEXT_SHIFT",
    "Cr cpu-range",
    "Crb cpu-range-batch",
    "cpu-strict",
    "cpu-strict-batch",
    "ctxcp ctx-checkpoints swa-checkpoints LLAMA_ARG_CTX_CHECKPOINTS",
    "image-max-tokens LLAMA_ARG_IMAGE_MAX_TOKENS",
    "image-min-tokens LLAMA_ARG_IMAGE_MIN_TOKENS",
    "keep",
    "kvu kv-unified !no-kvu !no-kv-unified LLAMA_ARG_KV_UNIFIED",
    "kv-unified-per-slot LLAMA_ARG_KV_UNIFIED_PER_SLOT",
    "mtmd-batch-max-tokens LLAMA_ARG_MTMD_BATCH_MAX_TOKENS",
    "np parallel LLAMA_ARG_N_PARALLEL",
    "numa LLAMA_ARG_NUMA",
    "poll",
    "poll-batch",
    "prio",
    "prio-batch",
    "sps slot-prompt-similarity",
    "swa-full LLAMA_ARG_SWA_FULL",
    "t threads LLAMA_ARG_THREADS",
    "tb threads-batch",
    "ub ubatch-size LLAMA_ARG_UBATCH",
    // What goes to the card, and what stays in memory and how.
    "cache-idle-slots !no-cache-idle-slots LLAMA_ARG_CACHE_IDLE_SLOTS",
    "ctk cache-type-k LLAMA_ARG_CACHE_TYPE_K",
    "ctv cache-type-v LLAMA_ARG_CACHE_TYPE_V",
    "cmoe cpu-moe LLAMA_ARG_CPU_MOE",
    "fa flash-attn LLAMA_ARG_FLASH_ATTN",
    "fit LLAMA_ARG_FIT",
    "ngl gpu-layers n-gpu-layers LLAMA_ARG_N_GPU_LAYERS",
    "kvo kv-offload !nkvo !no-kv-offload LLAMA_ARG_KV_OFFLOAD",
    "lzm lazy-mode LLAMA_ARG_LAZY_MODE",
    "lm load-mode LLAMA_ARG_LOAD_MODE",
    "mg main-gpu LLAMA_ARG_MAIN_GPU",
    "mmdev mmproj-device MTMD_BACKEND_DEVICE",
    "mmproj-offload !no-mmproj-offload LLAMA_ARG_MMPROJ_OFFLOAD",
    "moe-cache-cpu-share LLAMA_ARG_MOE_CACHE_CPU_SHARE",
    "moe-cache-mib LLAMA_ARG_MOE_CACHE_MIB",
    "ncffn n-cpu-ffn LLAMA_ARG_N_CPU_FFN",
    "ncmoe n-cpu-moe LLAMA_ARG_N_CPU_MOE",
    "no-host LLAMA_ARG_NO_HOST",
    "op-offload !no-op-offload",
    "repack !nr !no-repack LLAMA_ARG_REPACK",
    "ot override-tensor LLAMA_ARG_OVERRIDE_TENSOR",
    "sm split-mode LLAMA_ARG_SPLIT_MODE",
    "ts tensor-split LLAMA_ARG_TENSOR_SPLIT",
    // Positions beyond the context it was trained for.
    "rope-freq-base LLAMA_ARG_ROPE_FREQ_BASE",
    "rope-freq-scale LLAMA_ARG_ROPE_FREQ_SCALE",
    "rope-scale LLAMA_ARG_ROPE_SCALE",
    "rope-scaling LLAMA_ARG_ROPE_SCALING_TYPE",
    "yarn-attn-factor LLAMA_ARG_YARN_ATTN_FACTOR",
    "yarn-beta-fast LLAMA_ARG_YARN_BETA_FAST",
    "yarn-beta-slow LLAMA_ARG_YARN_BETA_SLOW",
    "yarn-ext-factor LLAMA_ARG_YARN_EXT_FACTOR",
    "yarn-orig-ctx LLAMA_ARG_YARN_ORIG_CTX",
    // Speculative decoding.
    "spec-draft-type-k ctkd cache-type-k-draft LLAMA_ARG_SPEC_DRAFT_CACHE_TYPE_K",
    "spec-draft-type-v ctvd cache-type-v-draft LLAMA_ARG_SPEC_DRAFT_CACHE_TYPE_V",
    "spec-draft-cpu-mask-batch Cbd cpu-mask-batch-draft",
    "spec-draft-cpu-mask Cd cpu-mask-draft",
    "spec-draft-cpu-moe cmoed cpu-moe-draft LLAMA_ARG_SPEC_DRAFT_CPU_MOE",
    "spec-draft-cpu-range Crd cpu-range-draft",
    "spec-draft-cpu-strict-batch cpu-strict-batch-draft",
    "spec-draft-cpu-strict cpu-strict-draft",
    "spec-draft-device devd device-draft",
    "draft draft-n draft-max LLAMA_ARG_DRAFT_MAX",
    "draft-min draft-n-min LLAMA_ARG_DRAFT_MIN",
    "spec-draft-p-min draft-p-min LLAMA_ARG_SPEC_DRAFT_P_MIN",
    "spec-draft-p-split draft-p-split LLAMA_ARG_SPEC_DRAFT_P_SPLIT",
    "spec-draft-ngl ngld gpu-layers-draft n-gpu-layers-draft LLAMA_ARG_N_GPU_LAYERS_DRAFT",
    "lcs lookup-cache-static",
    "spec-draft-model md model-draft LLAMA_ARG_SPEC_DRAFT_MODEL",
    "spec-draft-n-cpu-moe spec-draft-ncmoe ncmoed n-cpu-moe-draft LLAMA_ARG_SPEC_DRAFT_N_CPU_MOE",
    "spec-draft-backend-sampling !no-spec-draft-backend-sampling LLAMA_ARG_SPEC_DRAFT_BACKEND_SAMPLING",
    "spec-draft-override-tensor otd override-tensor-draft",
    "spec-draft-poll-batch poll-batch-draft",
    "spec-draft-poll poll-draft",
    "spec-draft-prio-batch prio-batch-draft",
    "spec-draft-prio prio-draft",
    "spec-draft-n-max LLAMA_ARG_SPEC_DRAFT_N_MAX",
    "spec-draft-n-min LLAMA_ARG_SPEC_DRAFT_N_MIN",
    "spec-draft-n-ubatch LLAMA_ARG_SPEC_DRAFT_N_UBATCH",
    "spec-draft-sampling LLAMA_ARG_SPEC_DRAFT_SAMPLING",
    "spec-draft-threads td threads-draft",
    "spec-draft-threads-batch tbd threads-batch-draft",
    "spec-ngram-map-k-min-hits",
    "spec-ngram-map-k-size-m",
    "spec-ngram-map-k-size-n",
    "spec-ngram-map-k4v-min-hits",
    "spec-ngram-map-k4v-size-m",
    "spec-ngram-map-k4v-size-n",
    "spec-ngram-min-hits",
    "spec-ngram-mod-n-match",
    "spec-ngram-mod-n-max",
    "spec-ngram-mod-n-min",
    "spec-ngram-simple-min-hits",
    "spec-ngram-simple-size-m",
    "spec-ngram-simple-size-n",
    "spec-ngram-size-m",
    "spec-ngram-size-n",
    "spec-type LLAMA_ARG_SPEC_TYPE",
    // How words are chosen, where the program does not say.
    "adaptive-decay",
    "adaptive-target",
    "bs backend-sampling LLAMA_ARG_BACKEND_SAMPLING",
    "dry-allowed-length",
    "dry-base",
    "dry-multiplier",
    "dry-penalty-last-n",
    "dry-sequence-breaker",
    "dynatemp-exp",
    "dynatemp-range",
    "frequency-penalty LLAMA_ARG_FREQUENCY_PENALTY",
    "ignore-eos",
    "l logit-bias",
    "min-p LLAMA_ARG_MIN_P",
    "mirostat",
    "mirostat-ent",
    "mirostat-lr",
    "n predict n-predict LLAMA_ARG_N_PREDICT",
    "presence-penalty LLAMA_ARG_PRESENCE_PENALTY",
    "repeat-last-n",
    "repeat-penalty LLAMA_ARG_REPEAT_PENALTY",
    "s seed",
    "sampler-seq sampling-seq",
    "samplers",
    "temp temperature LLAMA_ARG_TEMPERATURE",
    "top-k LLAMA_ARG_TOP_K",
    "top-nsigma top-n-sigma",
    "top-p LLAMA_ARG_TOP_P",
    "typical typical-p",
    "xtc-probability",
    "xtc-threshold",
    // Templates and reasoning.
    "chat-template LLAMA_ARG_CHAT_TEMPLATE",
    "chat-template-file LLAMA_ARG_CHAT_TEMPLATE_FILE",
    "chat-template-kwargs LLAMA_ARG_CHAT_TEMPLATE_KWARGS",
    "jinja !no-jinja LLAMA_ARG_JINJA",
    "prefill-assistant !no-prefill-assistant LLAMA_ARG_PREFILL_ASSISTANT",
    "reasoning-preserve !no-reasoning-preserve LLAMA_ARG_REASONING_PRESERVE",
    "skip-chat-parsing !no-skip-chat-parsing LLAMA_ARG_SKIP_CHAT_PARSING",
    "rea reasoning LLAMA_ARG_REASONING",
    "reasoning-budget LLAMA_ARG_THINK_BUDGET",
    "reasoning-budget-message LLAMA_ARG_THINK_BUDGET_MESSAGE",
    "reasoning-effort LLAMA_ARG_REASONING_EFFORT",
    "reasoning-format LLAMA_ARG_THINK",
];

/// Those of them that name a file, by [`name_of`].
const FILES: [&str; 3] = ["chat-template-file", "lookup-cache-static", "model-draft"];

/// Whether `value` is the full path of a file on this computer: a network path
/// has llama.cpp open an address.
pub fn is_here(value: &str) -> bool {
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
        let Some(known) = option_of(&key) else {
            return Err(format!("{option} can't be set here."));
        };
        if let Some((_, field)) = FIELDS.iter().find(|(field, _)| *field == known) {
            return Err(format!("Set it under {field}."));
        }
        if FILES.contains(&name_of(known)) && !value.is_some_and(is_here) {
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
            file: FromFile::default(),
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

    /// What a file sets with these lines, for a model trained with 131072.
    fn from_file(lines: &[(&str, &str)]) -> FromFile {
        let folder = std::env::temp_dir();
        let set = lines.iter().filter_map(|(key, value)| {
            of_file(key, value, &folder).unwrap_or_else(|why| panic!("{why}"))
        });
        FromFile::new(set, Some(131_072))
    }

    #[test]
    fn a_file_goes_before_what_floti_works_out_and_after_what_the_user_set() {
        let limited = HostSettings {
            local_model_memory_limit: Some(6 * GB),
            ..defaults()
        };
        let mut one = entry(LocalModelOptions::default());
        one.file = from_file(&[
            ("LLAMA_ARG_CTX_SIZE", "8192"),
            ("cram", "100"),
            ("temperature", "0.5"),
            ("n_gpu_layers", "20"),
            ("no_jinja", "true"),
            ("dev", "CUDA1"),
        ]);
        let section = own(&one, &limited);
        assert_eq!(
            section,
            [
                "model = /models/one.gguf",
                "ctx-size = 8192",
                "temperature = 0.5",
                "n-gpu-layers = 20",
                "jinja = false",
                "device = CUDA1",
                // The limit the user set for the computer.
                "cache-ram = 1024",
            ]
        );
        assert!(own(&one, &defaults()).contains(&"cache-ram = 100".to_owned()));
        one.options = Some(LocalModelOptions {
            context_size: Some(16384),
            memory_limit: Some(6 * GB),
            extra: Some(words(&["--temp", "1", "--jinja"])),
            ..LocalModelOptions::default()
        });
        let processor = HostSettings {
            local_model_card: LOCAL_MODEL_CARD_NONE.to_owned(),
            ..defaults()
        };
        assert_eq!(
            own(&one, &processor),
            [
                "model = /models/one.gguf",
                "ctx-size = 16384",
                "n-gpu-layers = 20",
                "cache-ram = 1024",
                "temp = 1",
                "jinja = true",
            ]
        );
    }

    #[test]
    fn a_file_sets_only_what_a_user_could() {
        for key in [
            "host",
            "LLAMA_ARG_HOST",
            "port",
            "api-key",
            "LLAMA_API_KEY",
            "log-file",
            "models-dir",
            "alias",
            "hf-repo",
            "rpc",
            "tools",
            "load-on-startup",
            "of-a-newer-build",
        ] {
            assert_eq!(of_file(key, "1", Path::new("/")), Ok(None), "{key}");
        }
        let folder = std::env::temp_dir();
        let file = |value: &str| of_file("model-draft", value, &folder).unwrap();
        let beside = folder.join("a draft.gguf");
        let (_, path) = file("a draft.gguf").unwrap();
        assert_eq!(Path::new(&path), beside);
        assert!(file(&beside.to_string_lossy()).is_some());
        assert_eq!(file("//server/share/draft.gguf"), None);
        assert_eq!(file(""), None);
        for folder in ["a\nhost = 0.0.0.0", "a;b", "a#b"] {
            let folder = std::env::temp_dir().join(folder);
            for key in ["model-draft", "chat-template-file", "lookup-cache-static"] {
                assert_eq!(of_file(key, "a.gguf", &folder), Ok(None), "{key}");
            }
            assert_eq!(path_in(&folder, "a.gguf"), None);
        }
        assert!(of_file("temp", "1\rhost = 0.0.0.0", &folder).is_err());
        assert!(of_file("ctx-size", "much", &folder).is_err());
    }

    #[test]
    fn a_file_is_told_as_the_options_it_stands_for() {
        let told = from_file(&[
            ("ctx-size", "0"),
            ("sleep-idle-seconds", "90"),
            ("jinja", "on"),
            ("no-kv-offload", "1"),
        ]);
        let told = told.told(false).unwrap();
        assert_eq!(told.context_size, Some(131_072));
        assert_eq!(told.keep_loaded_minutes, Some(2));
        let extra = told.extra.unwrap();
        assert_eq!(extra, ["--jinja", "on", "--kv-offload", "false"]);
        // They can be set word for word.
        assert!(super::extra(&extra).is_ok());
        let never = from_file(&[("sleep-idle-seconds", "-1")]);
        assert_eq!(never.told(false), None);
        let cache = from_file(&[("cram", "100")]);
        let extra = cache.told(false).unwrap().extra.unwrap();
        assert_eq!(extra, ["--cache-ram", "100"]);
        assert_eq!(cache.told(true), None);
    }

    #[test]
    fn no_name_is_of_two_options() {
        let mut names = std::collections::BTreeSet::new();
        for option in FIELDS.iter().map(|(option, _)| *option).chain(TUNING) {
            assert_eq!(option_of(name_of(option)), Some(option));
            for name in option.split(' ') {
                assert!(names.insert(name.trim_start_matches('!')), "{name}");
            }
        }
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
