use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Finder, Found, Model, ModelFolder, Source, models};
use crate::platform::folders::UserEnv;
use crate::platform::links::{FolderLinks, Native as Links};
use crate::testkit::TestDirs;

const UINT32: u32 = 4;
const STRING: u32 = 8;
const ARRAY: u32 = 9;

/// A small GGUF file, made entry by entry.
#[derive(Default, Clone)]
struct Gguf {
    entries: Vec<u8>,
    count: u64,
    /// Where each tensor's data starts.
    tensors: Vec<u64>,
}

fn text(value: &str) -> Vec<u8> {
    let mut bytes = (value.len() as u64).to_le_bytes().to_vec();
    bytes.extend_from_slice(value.as_bytes());
    bytes
}

impl Gguf {
    fn entry(mut self, key: &str, kind: u32, value: &[u8]) -> Self {
        self.entries.extend(text(key));
        self.entries.extend(kind.to_le_bytes());
        self.entries.extend_from_slice(value);
        self.count += 1;
        self
    }

    fn string(self, key: &str, value: &str) -> Self {
        self.entry(key, STRING, &text(value))
    }

    fn number(self, key: &str, value: u32) -> Self {
        self.entry(key, UINT32, &value.to_le_bytes())
    }

    fn strings(self, key: &str, values: &[&str]) -> Self {
        let mut bytes = STRING.to_le_bytes().to_vec();
        bytes.extend((values.len() as u64).to_le_bytes());
        for value in values {
            bytes.extend(text(value));
        }
        self.entry(key, ARRAY, &bytes)
    }

    fn tensors(mut self, offsets: &[u64]) -> Self {
        self.tensors = offsets.to_vec();
        self
    }

    fn bytes(&self) -> Vec<u8> {
        let mut bytes = b"GGUF".to_vec();
        bytes.extend(3u32.to_le_bytes());
        bytes.extend((self.tensors.len() as u64).to_le_bytes());
        bytes.extend(self.count.to_le_bytes());
        bytes.extend(&self.entries);
        for (index, offset) in self.tensors.iter().enumerate() {
            bytes.extend(text(&format!("tensor.{index}")));
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(1u64.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(offset.to_le_bytes());
        }
        bytes.resize(bytes.len().next_multiple_of(32), 0);
        let data = self.tensors.iter().max().map_or(0, |last| last + 4);
        bytes.resize(bytes.len() + data as usize, 0);
        bytes
    }
}

/// A model to talk to, with the tokenizer's lists before its template as
/// converters write them.
fn talking(name: &str) -> Gguf {
    Gguf::default()
        .string("general.architecture", "qwen3moe")
        .string("general.type", "model")
        .string("general.name", name)
        .string("general.size_label", "30B-A3B")
        .number("general.file_type", 15)
        .number("qwen3moe.context_length", 40960)
        .number("qwen3moe.block_count", 48)
        .number("qwen3moe.expert_count", 128)
        .strings("tokenizer.ggml.tokens", &["a", "bb", ""])
        .string(
            "tokenizer.chat_template",
            "{{ messages }}{{ enable_thinking }}",
        )
        .tensors(&[0, 64])
}

fn projector() -> Gguf {
    Gguf::default()
        .string("general.architecture", "clip")
        .string("general.type", "mmproj")
        .tensors(&[0])
}

fn write(path: impl AsRef<Path>, gguf: &Gguf) -> PathBuf {
    let path = path.as_ref();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, gguf.bytes()).unwrap();
    path.to_owned()
}

fn env(dirs: &TestDirs, vars: &[(&str, &Path)]) -> UserEnv {
    UserEnv {
        home: Some(dirs.home.clone()),
        vars: vars
            .iter()
            .map(|(name, path)| ((*name).into(), path.as_os_str().to_owned()))
            .collect(),
    }
}

fn look_with(finder: &Finder, env: &UserEnv, own: &[PathBuf]) -> Found {
    finder.look(env, own, &AtomicBool::new(false)).unwrap()
}

/// A look in one folder of the user's, on a computer with nothing else.
fn look_in(dirs: &TestDirs, folder: &Path) -> Found {
    look_with(&Finder::default(), &env(dirs, &[]), &[folder.to_owned()])
}

fn names(found: &Found) -> Vec<&str> {
    found
        .models
        .iter()
        .map(|model| model.name.as_str())
        .collect()
}

fn named<'a>(found: &'a Found, name: &str) -> &'a Model {
    found
        .models
        .iter()
        .find(|model| model.name == name)
        .unwrap_or_else(|| panic!("{name} is not in {:?}", names(found)))
}

#[test]
fn a_model_is_found_in_each_usual_folder_and_in_one_of_the_users() {
    let dirs = TestDirs::new();
    let home = &dirs.home;
    let hub = home.join(".cache/huggingface/hub/models--org--repo");
    write(hub.join("snapshots/abc/sub/h.gguf"), &talking("Hugging"));
    write(
        home.join(".lmstudio/models/pub/repo/s.gguf"),
        &talking("Studio"),
    );
    write(
        home.join(".cache/lm-studio/models/pub/repo/o.gguf"),
        &talking("Old Studio"),
    );
    let llama = dirs.root().join("llama cache");
    write(llama.join("org_repo_l.gguf"), &talking("Llama"));
    // As llama.cpp now keeps what it downloads, under `LLAMA_CACHE`.
    write(
        llama.join("models--a--b/snapshots/r1/n.gguf"),
        &talking("Llama new"),
    );
    let own = dirs.root().join("own models");
    write(own.join("deep/er/u.gguf"), &talking("Own"));

    let env = env(&dirs, &[("LLAMA_CACHE", &llama)]);
    let found = look_with(&Finder::default(), &env, std::slice::from_ref(&own));

    assert_eq!(
        names(&found),
        [
            "Hugging",
            "Llama",
            "Llama new",
            "Old Studio",
            "Own",
            "Studio"
        ]
    );
    let sources: Vec<Source> = found.models.iter().map(|model| model.source).collect();
    assert_eq!(
        sources,
        [
            Source::HuggingFace,
            Source::LlamaCpp,
            Source::LlamaCpp,
            Source::LmStudio,
            Source::Folder,
            Source::LmStudio,
        ]
    );
    assert!(found.skipped.is_empty() && found.unreadable.is_empty() && !found.partial);

    let model = named(&found, "Own");
    assert_eq!(model.path, own.join("deep").join("er").join("u.gguf"));
    assert_eq!(model.files, std::slice::from_ref(&model.path));
    assert_eq!(model.bytes, fs::metadata(&model.path).unwrap().len());
    assert_eq!(model.architecture.as_deref(), Some("qwen3moe"));
    assert_eq!(model.size_label.as_deref(), Some("30B-A3B"));
    assert_eq!(model.quantization, Some("Q4_K_M"));
    assert_eq!(model.context_length, Some(40960));
    assert_eq!(model.layers, Some(48));
    assert!(model.experts && model.chat_template);
    assert!(model.thinking.switch && !model.thinking.levels);
    assert_eq!(model.projector, None);
}

#[test]
fn a_file_that_says_little_is_named_by_its_file() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    let plain = Gguf::default()
        .string("general.architecture", "llama")
        .tensors(&[0]);
    write(own.join("Plain-7B.GGUF"), &plain);
    let found = look_in(&dirs, &own);
    let model = named(&found, "Plain-7B");
    assert_eq!(model.quantization, None);
    assert_eq!(model.context_length, None);
    assert!(!model.experts && !model.chat_template);
}

#[test]
fn the_variables_move_each_programs_folder() {
    let dirs = TestDirs::new();
    let home = &dirs.home;
    let at = |name: &str| dirs.root().join(name);
    let hub_of = |env: &UserEnv| super::folders(env, &[])[0].path.clone();
    let (hub, legacy, hf, xdg) = (at("hub"), at("legacy"), at("hf"), at("xdg"));
    let mut vars: Vec<(&str, &Path)> = vec![
        ("HF_HUB_CACHE", &hub),
        ("HUGGINGFACE_HUB_CACHE", &legacy),
        ("HF_HOME", &hf),
        ("XDG_CACHE_HOME", &xdg),
    ];
    for expected in [
        hub.clone(),
        legacy.clone(),
        hf.join("hub"),
        xdg.join("huggingface/hub"),
    ] {
        assert_eq!(hub_of(&env(&dirs, &vars)), expected);
        vars.remove(0);
    }
    assert_eq!(
        hub_of(&env(&dirs, &vars)),
        home.join(".cache/huggingface/hub")
    );
    assert_eq!(
        hub_of(&env(&dirs, &[("HF_HOME", Path::new("~/elsewhere"))])),
        home.join("elsewhere/hub")
    );
}

#[test]
fn lm_studios_moved_home_and_models_folder_are_followed() {
    let dirs = TestDirs::new();
    let moved_home = dirs.root().join("studio home");
    let downloads = dirs.root().join("studio downloads");
    write(
        moved_home.join("models/p/r/a.gguf"),
        &talking("In the home"),
    );
    write(downloads.join("p/r/b.gguf"), &talking("Downloaded"));
    fs::write(
        dirs.home.join(".lmstudio-home-pointer"),
        format!("{}\n", moved_home.display()),
    )
    .unwrap();
    fs::write(
        moved_home.join("settings.json"),
        serde_json::json!({ "downloadsFolder": downloads }).to_string(),
    )
    .unwrap();
    let found = look_with(&Finder::default(), &env(&dirs, &[]), &[]);
    assert_eq!(names(&found), ["Downloaded", "In the home"]);
}

#[test]
fn a_model_in_several_files_is_one_and_is_left_out_while_a_part_is_missing() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    let part = |no: u32| {
        Gguf::default()
            .number("split.no", no)
            .number("split.count", 3)
    };
    let first = talking("Big")
        .number("split.no", 0)
        .number("split.count", 3);
    let files = [
        write(own.join("big-00001-of-00003.gguf"), &first),
        write(own.join("big-00002-of-00003.gguf"), &part(1).tensors(&[0])),
        write(own.join("big-00003-of-00003.gguf"), &part(2).tensors(&[0])),
    ];
    write(own.join("half-00001-of-00003.gguf"), &first);
    write(own.join("half-00003-of-00003.gguf"), &part(2).tensors(&[0]));

    let found = look_in(&dirs, &own);
    assert_eq!(names(&found), ["Big"]);
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    let model = &found.models[0];
    assert_eq!(model.files, files);
    assert_eq!(model.path, files[0]);
    let together: u64 = files.iter().map(|f| fs::metadata(f).unwrap().len()).sum();
    assert_eq!(model.bytes, together);

    // A part that is some other part's file.
    write(&files[1], &part(2).tensors(&[0]));
    let found = look_in(&dirs, &own);
    assert!(found.models.is_empty());
    assert_eq!(found.skipped[0].path, files[1]);
}

#[test]
fn what_is_no_model_to_talk_to_is_not_listed() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    let arch = |name: &str| {
        Gguf::default()
            .string("general.architecture", name)
            .tensors(&[0])
    };
    write(own.join("embed-old.gguf"), &arch("nomic-bert"));
    write(
        own.join("embed.gguf"),
        &arch("qwen3").number("qwen3.pooling_type", 3),
    );
    write(
        own.join("rerank.gguf"),
        &arch("qwen3").strings("qwen3.classifier.output_labels", &["yes", "no"]),
    );
    write(
        own.join("lora.gguf"),
        &arch("llama").string("general.type", "adapter"),
    );
    write(
        own.join("ggml-vocab-llama.gguf"),
        &Gguf::default().string("general.architecture", "llama"),
    );
    write(own.join("mmproj-F16.gguf"), &projector());
    write(own.join("mtp-model.gguf"), &arch("llama"));
    write(own.join("MTP-Other.gguf"), &arch("llama"));
    for unfinished in [
        "a.gguf.downloadInProgress",
        "downloading_b.gguf.part",
        "c.gguf.incomplete",
    ] {
        write(own.join(unfinished), &talking("Unfinished"));
    }
    let found = look_in(&dirs, &own);
    assert!(found.models.is_empty(), "{:?}", names(&found));
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
}

#[test]
fn a_complete_model_with_a_draft_heads_mark_inside_its_name_is_listed() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    write(own.join("Some-Model-MTP-Q4_K_M.gguf"), &talking("Built in"));
    write(own.join("mtp-model.gguf"), &talking("Head"));
    assert_eq!(names(&look_in(&dirs, &own)), ["Built in"]);
}

#[test]
fn a_projector_goes_to_the_model_it_lies_beside_and_belongs_to() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    let projector_of = |folder: &str, model: &str| {
        let found = look_in(&dirs, &own.join(folder));
        named(&found, model)
            .projector
            .as_ref()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
    };

    // One repository's folder: any quantization, a projector naming no model.
    write(own.join("repo/Seer-7B-Q4_K_M.gguf"), &talking("four"));
    write(own.join("repo/Seer-7B-Q8_0.gguf"), &talking("eight"));
    write(own.join("repo/mmproj-model-f16.gguf"), &projector());
    for model in ["four", "eight"] {
        assert_eq!(
            projector_of("repo", model).as_deref(),
            Some("mmproj-model-f16.gguf")
        );
    }

    // A flat folder of different models: by name only.
    write(own.join("flat/Seer-7B-Q4_0.gguf"), &talking("seer"));
    write(own.join("flat/Other-3B-Q4_0.gguf"), &talking("other"));
    write(own.join("flat/mmproj-Seer-7B-F16.gguf"), &projector());
    write(own.join("flat/mmproj-F16.gguf"), &projector());
    assert_eq!(
        projector_of("flat", "seer").as_deref(),
        Some("mmproj-Seer-7B-F16.gguf")
    );
    assert_eq!(projector_of("flat", "other"), None);

    // llama.cpp's flat cache puts the repository before each file's name.
    write(
        own.join("cache/o_Seer-GGUF_Seer-Q4_K_M.gguf"),
        &talking("seer"),
    );
    write(own.join("cache/o_Else-GGUF_Else.gguf"), &talking("else"));
    write(
        own.join("cache/o_Seer-GGUF_mmproj-model-f16.gguf"),
        &projector(),
    );
    assert_eq!(
        projector_of("cache", "seer").as_deref(),
        Some("o_Seer-GGUF_mmproj-model-f16.gguf")
    );
    assert_eq!(projector_of("cache", "else"), None);
}

#[test]
fn a_file_found_two_ways_is_listed_once() {
    let dirs = TestDirs::new();
    let hub = dirs.home.join(".cache/huggingface/hub/models--o--r");
    let blob = write(hub.join("blobs/0123"), &talking("Once"));
    let snapshot = hub.join("snapshots/main1");
    fs::create_dir_all(&snapshot).unwrap();
    fs::hard_link(&blob, snapshot.join("once.gguf")).unwrap();
    // An older revision of the same file, under the same name.
    write(hub.join("snapshots/older/once.gguf"), &talking("Older"));
    fs::create_dir_all(hub.join("refs")).unwrap();
    fs::write(hub.join("refs/main"), "main1").unwrap();
    // The same file again, from a folder of the user's.
    let own = dirs.root().join("own");
    fs::create_dir_all(&own).unwrap();
    fs::hard_link(&blob, own.join("again.gguf")).unwrap();

    let found = look_with(&Finder::default(), &env(&dirs, &[]), &[own]);
    assert_eq!(names(&found), ["Once"]);
    assert_eq!(found.models[0].source, Source::HuggingFace);
}

#[test]
fn a_link_to_a_folder_is_not_followed() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    let elsewhere = dirs.root().join("elsewhere");
    write(elsewhere.join("m.gguf"), &talking("Linked"));
    fs::create_dir_all(&own).unwrap();
    Links.link_folder(&elsewhere, &own.join("link")).unwrap();
    assert!(look_in(&dirs, &own).models.is_empty());
}

#[test]
fn a_damaged_or_cut_off_file_is_skipped_and_named() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    write(own.join("good.gguf"), &talking("Good"));
    let whole = talking("Damaged").tensors(&[0, 4096]).bytes();
    // Cut in its metadata, in its tensor data, and in its magic.
    fs::write(own.join("cut-header.gguf"), &whole[..100]).unwrap();
    fs::write(own.join("cut-data.gguf"), &whole[..whole.len() - 4000]).unwrap();
    fs::write(own.join("empty.gguf"), b"").unwrap();
    fs::write(own.join("text.gguf"), b"not a model at all").unwrap();
    let mut old = whole.clone();
    old[4] = 1;
    fs::write(own.join("old.gguf"), old).unwrap();
    write(
        own.join("no-architecture.gguf"),
        &Gguf::default().tensors(&[0]),
    );

    let found = look_in(&dirs, &own);
    assert_eq!(names(&found), ["Good"]);
    let skipped: Vec<String> = found
        .skipped
        .iter()
        .map(|skipped| {
            skipped
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        skipped,
        [
            "cut-data.gguf",
            "cut-header.gguf",
            "empty.gguf",
            "no-architecture.gguf",
            "old.gguf",
            "text.gguf",
        ]
    );
}

#[test]
fn a_header_that_lies_about_its_lengths_is_refused_at_once() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    let head = |tensors: u64, entries: u64| {
        let mut bytes = b"GGUF".to_vec();
        bytes.extend(3u32.to_le_bytes());
        bytes.extend(tensors.to_le_bytes());
        bytes.extend(entries.to_le_bytes());
        bytes
    };
    let entry = |kind: u32, value: &[u8]| {
        let mut bytes = head(0, 1);
        bytes.extend(text("k"));
        bytes.extend(kind.to_le_bytes());
        bytes.extend_from_slice(value);
        bytes
    };
    let array = |kind: u32, count: u64| {
        let mut value = kind.to_le_bytes().to_vec();
        value.extend(count.to_le_bytes());
        entry(ARRAY, &value)
    };
    let mut long_key = head(0, 1);
    long_key.extend(u64::MAX.to_le_bytes());
    // Arrays of one array, deeper than any file has them.
    let mut deep = Vec::new();
    for _ in 0..10_000 {
        deep.extend(ARRAY.to_le_bytes());
        deep.extend(1u64.to_le_bytes());
    }
    let lies = [
        head(u64::MAX, 0),
        head(0, u64::MAX),
        long_key,
        entry(STRING, &u64::MAX.to_le_bytes()),
        array(STRING, u64::MAX),
        array(UINT32, u64::MAX / 2),
        array(STRING, 1 << 23),
        entry(ARRAY, &deep),
        entry(99, &[]),
    ];
    fs::create_dir_all(&own).unwrap();
    for (index, bytes) in lies.iter().enumerate() {
        fs::write(own.join(format!("{index}.gguf")), bytes).unwrap();
    }
    let found = look_in(&dirs, &own);
    assert!(found.models.is_empty());
    assert_eq!(found.skipped.len(), lies.len(), "{:?}", found.skipped);
}

#[test]
fn a_second_look_reads_no_unchanged_header_again() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    let file = write(own.join("a.gguf"), &talking("A"));
    fs::write(own.join("bad.gguf"), b"nonsense").unwrap();
    let finder = Finder::default();
    let env = env(&dirs, &[]);
    let own = [own];
    let first = look_with(&finder, &env, &own);
    assert_eq!(finder.reads.load(Ordering::Relaxed), 2);
    assert_eq!(look_with(&finder, &env, &own), first);
    assert_eq!(finder.reads.load(Ordering::Relaxed), 2);

    // Another size, so it is read again.
    write(&file, &talking("A longer name"));
    assert_eq!(names(&look_with(&finder, &env, &own)), ["A longer name"]);
    assert_eq!(finder.reads.load(Ordering::Relaxed), 3);
}

#[test]
fn a_folder_that_cannot_be_read_is_told_from_one_that_is_empty_or_not_there() {
    let dirs = TestDirs::new();
    let empty = dirs.folder("empty");
    let missing = dirs.root().join("missing");
    // Nothing can list a file as a folder.
    let unreadable = dirs.root().join("a file");
    fs::write(&unreadable, "x").unwrap();
    let found = look_with(
        &Finder::default(),
        &env(&dirs, &[]),
        &[empty, missing, unreadable.clone()],
    );
    assert_eq!(found.unreadable, [unreadable]);
    assert!(found.models.is_empty() && found.skipped.is_empty());
}

#[test]
fn an_id_is_stable_safe_and_its_own() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    for name in ["a b,c.gguf", "a-b-c.gguf", "sub dir/x;y=1 (2) [3].gguf"] {
        write(own.join(name), &talking(name));
    }
    let ids = |found: Found| {
        let mut ids: Vec<String> = found.models.into_iter().map(|model| model.id).collect();
        ids.sort();
        ids
    };
    let first = ids(look_in(&dirs, &own));
    assert_eq!(first.len(), 3);
    assert_eq!(ids(look_in(&dirs, &own)), first);
    for id in &first {
        assert!(id.starts_with("dir-"), "{id}");
        assert!(
            id.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)),
            "{id}"
        );
    }
}

#[test]
fn a_look_stops_at_its_limit_and_can_be_given_up() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    for name in ["a", "b", "c"] {
        write(own.join(format!("{name}.gguf")), &talking(name));
    }
    let folders = [ModelFolder {
        source: Source::Folder,
        path: own.clone(),
    }];
    let finder = Finder::default();
    let going = AtomicBool::new(false);
    let found = models::look(&finder, &folders, 2, &going).unwrap();
    assert!(found.partial);
    assert_eq!(found.models.len(), 2);

    let given_up = AtomicBool::new(true);
    assert_eq!(finder.look(&env(&dirs, &[]), &[own], &given_up), None);
}

#[tokio::test]
async fn a_look_runs_off_the_async_threads() {
    let dirs = TestDirs::new();
    let own = dirs.root().join("own");
    write(own.join("a.gguf"), &talking("A"));
    let found = Arc::new(Finder::default())
        .find(env(&dirs, &[]), vec![own])
        .await
        .unwrap();
    assert_eq!(names(&found), ["A"]);
}
