//! The file llama.cpp's router reads its models from, a section for each.
//!
//! Only what llama.cpp cannot work out by itself is in it: it fits a model to
//! the card on its own, leaving a gigabyte free, and what the user set goes
//! before anything of ours.

use std::collections::BTreeSet;
use std::path::PathBuf;

use floti_protocol::channels::local_models::{LocalModelFit, LocalModelOptions};
use floti_protocol::channels::workspace::{
    HostSettings, LOCAL_MODEL_CARD_AUTOMATIC, LOCAL_MODEL_CARD_NONE,
};

use crate::local_models::computer::{self, Hardware};
use crate::platform::cores::Cores;

const MIB: u64 = 1 << 20;

/// The smallest context an agent's first message and tools leave room in,
/// which llama.cpp goes below for a faster fit otherwise.
const CONTEXT_FLOOR: u32 = 32 * 1024;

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
        "c" => "ctx-size",
        "fitc" => "fit-ctx",
        "fitt" => "fit-target",
        "cram" => "cache-ram",
        "t" => "threads",
        "dev" => "device",
        "lm" | "mmap" | "no-mmap" | "mlock" => "load-mode",
        _ => key,
    }
}

/// Options that are Floti's to give, and those that would open the server to
/// others, have it reach out, fetch a model, run another program or write a
/// file.
fn is_reserved(key: &str) -> bool {
    const NAMES: [&str; 38] = [
        "a",
        "alias",
        "api-key",
        "api-key-file",
        "api-prefix",
        "cache-list",
        "cl",
        "completion-bash",
        "config",
        "connect",
        "connect-code",
        "docker-repo",
        "dr",
        "h",
        "help",
        "host",
        "lcd",
        "license",
        "list-devices",
        "load-on-startup",
        "log-file",
        "lookup-cache-dynamic",
        "m",
        "mm",
        "mmproj",
        "mmproj-url",
        "mmu",
        "model",
        "model-url",
        "mu",
        "no-models-autoload",
        "path",
        "port",
        "reuse-port",
        "rpc",
        "usage",
        "version",
        "video-ffmpeg-dir",
    ];
    const BEGINNINGS: [&str; 24] = [
        "ag",
        "allow-",
        "cors-",
        "embd-gemma",
        "fim-",
        "gpt-oss-",
        "hf",
        "llama-",
        "log-prompts",
        "mcp",
        "media-",
        "models-",
        "no-ag",
        "no-cors-",
        "no-ui",
        "no-webui",
        "service-",
        "slot-save-path",
        "spec-draft-hf",
        "ssl-",
        "tools",
        "ui",
        "vision-",
        "webui",
    ];
    // llama.cpp takes a `_` for a `-`, and the names of its variables too.
    let key = key.to_ascii_lowercase().replace('_', "-");
    NAMES.contains(&key.as_str()) || BEGINNINGS.iter().any(|start| key.starts_with(start))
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
        if is_reserved(key) {
            let option = word.split('=').next().unwrap_or(word);
            return Err(format!("{option} can't be set here."));
        }
        lines.push((key.to_owned(), value.unwrap_or("true").to_owned()));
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
            context_size: Some(16384),
            extra: Some(words(&["-c", "4096", "-lm", "mmap"])),
            ..LocalModelOptions::default()
        });
        set.on_hard_disk = true;
        set.bytes = 16 * GB;
        assert_eq!(
            own(&set, &defaults()),
            ["model = /models/one.gguf", "c = 4096", "lm = mmap"]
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
    fn options_that_are_flotis_or_reach_out_are_refused() {
        for word in [
            "--host",
            "--port=1",
            "--api-key",
            "--api-key-file=k",
            "-m",
            "--model=x",
            "--path",
            "--cors-origins",
            "--no-cors-credentials",
            "--models-dir",
            "--models-preset=x",
            "--tools",
            "--no-ui",
            "--webui-mcp-proxy",
            "--hf-repo",
            "--hf_repo",
            "--SSL-key-file",
            "--LLAMA_ARG_HOST",
            "--connect",
            "--connect-code",
            "--rpc",
            "--gpt-oss-20b-default",
            "--fim-qwen-7b-spec",
            "--log-file",
            "--log-prompts-dir",
            "-lcd",
            "--video-ffmpeg-dir",
            "--slot-save-path",
            "--media-path",
        ] {
            let refused = extra(&words(&[word, "x"])).unwrap_err();
            assert!(refused.ends_with(" can't be set here."), "{refused}");
        }
        for word in ["top-k", "[x]", "--", "--a]b", ""] {
            assert!(extra(&words(&[word])).is_err(), "{word}");
        }
        // Near to one of them, and no more than that.
        for word in [
            "--no-host",
            "--no-mmproj",
            "--mtmd-batch-max-tokens",
            "--spec-default",
        ] {
            assert!(extra(&words(&[word])).is_ok(), "{word}");
        }
        let mask = extra(&words(&["-C", "0xff"])).unwrap();
        assert_eq!(mask, [("C".to_owned(), "0xff".to_owned())]);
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
