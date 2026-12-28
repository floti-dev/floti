//! Pi's models and their thinking levels.
//!
//! `pi --offline --list-models` prints the models of every provider that is
//! set up, as a table: `provider`, `model`, `context`, `max-out`, `thinking`
//! and `images`. A launch names one as `provider/model`. It says only whether
//! a model thinks; which levels it takes is in two files of Pi's own folder,
//! read and never written: `models-store.json`, the catalogs Pi fetched, and
//! `models.json`, the user's own. A model that thinks and is in neither is
//! offered every level, and Pi takes the nearest one it has.
//!
//! The models the user picked to switch between (`enabledModels` in
//! `settings.json`) are their favorites. The packages they installed
//! (`packages`) are in the same file, and read with it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use floti_protocol::channels::sessions::EffortLevel;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::agent::catalogs::{Listing, merged_levels};
use crate::agent::rules::glob_match;
use crate::agent_config::normalize;

/// Pi's thinking levels, lowest first.
pub const LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

/// The levels a model has only where its map names them.
const OPT_IN: [&str; 2] = ["xhigh", "max"];

/// The files of Pi's folder its list of models depends on. `auth.json` holds
/// credentials: only its time is looked at.
const LIST_DEPENDS_ON: [&str; 4] = [
    "models.json",
    "models-store.json",
    "auth.json",
    "settings.json",
];

/// Every level, for a model nothing is known of.
pub fn every_level() -> Vec<EffortLevel> {
    LEVELS.into_iter().map(EffortLevel::new).collect()
}

/// When each file the list depends on last changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp([Option<SystemTime>; 4]);

impl Stamp {
    pub fn of(agent_dir: &Path) -> Self {
        Self(LIST_DEPENDS_ON.map(|name| {
            std::fs::metadata(agent_dir.join(name))
                .and_then(|file| file.modified())
                .ok()
        }))
    }
}

/// One model of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// What `--model` takes: `provider/model`.
    pub name: String,
    pub thinks: bool,
}

/// The list, in Pi's order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub models: Vec<Model>,
}

impl Listing for Catalog {
    const ARGS: &'static [&'static str] = &["--offline", "--list-models"];

    /// Nothing for output that is neither the table nor Pi saying that it has
    /// no models.
    fn parse(output: &str) -> Option<Self> {
        let mut lines = output.lines().map(str::trim);
        let mut none = false;
        let table = lines.by_ref().any(|line| {
            none |= line.starts_with("No models available");
            line.split_whitespace().take(2).eq(["provider", "model"])
        });
        if !table {
            return none.then(Self::default);
        }
        let models = lines
            .filter_map(|line| {
                let cells: Vec<&str> = line.split_whitespace().collect();
                let [provider, model, _context, _output, thinks, _images] = cells[..] else {
                    return None;
                };
                Some(Model {
                    name: format!("{provider}/{model}"),
                    thinks: thinks == "yes",
                })
            })
            .collect();
        Some(Self { models })
    }
}

/// What Pi's files say of its models.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Files {
    /// The levels of each model they describe, by its name.
    levels: BTreeMap<String, Vec<EffortLevel>>,
    /// `enabledModels`, as written.
    enabled: Vec<String>,
    /// `packages`, each as `-e` takes it from any folder.
    packages: Vec<String>,
}

type LevelMap = BTreeMap<String, Option<serde_json::Value>>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawModel {
    id: Option<String>,
    thinking_level_map: Option<LevelMap>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawProvider {
    models: Vec<RawModel>,
    model_overrides: BTreeMap<String, RawModel>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawModels {
    providers: BTreeMap<String, RawProvider>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawSettings {
    enabled_models: Option<Vec<String>>,
    packages: Option<serde_json::Value>,
}

/// The sources in `packages`, each a source alone or an object that says what
/// of it is loaded. An entry of another shape says nothing.
fn sources(packages: &serde_json::Value) -> impl Iterator<Item = &str> {
    let entries = packages.as_array().into_iter().flatten();
    entries.filter_map(|entry| entry.as_str().or_else(|| entry["source"].as_str()))
}

impl Files {
    /// Reads them in Pi's folder `agent_dir`. One that is missing or cannot be
    /// read says nothing.
    pub fn read(agent_dir: &Path) -> Self {
        let file = |name: &str| -> PathBuf { agent_dir.join(name) };
        let mut maps: BTreeMap<String, LevelMap> = BTreeMap::new();
        // The user's own come second: a model there replaces Pi's.
        let fetched: BTreeMap<String, RawProvider> = read(&file("models-store.json"));
        let own: RawModels = read(&file("models.json"));
        for (provider, given) in fetched.into_iter().chain(own.providers) {
            for model in given.models {
                if let Some(id) = model.id {
                    maps.insert(
                        format!("{provider}/{id}"),
                        model.thinking_level_map.unwrap_or_default(),
                    );
                }
            }
            for (id, changed) in given.model_overrides {
                if let Some(map) = changed.thinking_level_map {
                    maps.entry(format!("{provider}/{id}"))
                        .or_default()
                        .extend(map);
                }
            }
        }
        let settings: RawSettings = read(&file("settings.json"));
        Self {
            levels: maps
                .into_iter()
                .map(|(name, map)| (name, levels_in(&map)))
                .collect(),
            enabled: settings.enabled_models.unwrap_or_default(),
            packages: settings
                .packages
                .iter()
                .flat_map(sources)
                .map(|source| from_anywhere(source, agent_dir))
                .collect(),
        }
    }

    /// The packages the user installed, in the order Pi keeps them.
    pub fn packages(&self) -> Vec<String> {
        self.packages.clone()
    }
}

/// A package's `source` as `-e` takes it whatever the working folder: Pi keeps
/// a local one relative to its own folder.
fn from_anywhere(source: &str, agent_dir: &Path) -> String {
    let elsewhere = source.starts_with("npm:") || source.starts_with("git:");
    if elsewhere || source.contains("://") || source.starts_with('~') {
        return source.to_owned();
    }
    normalize(&agent_dir.join(source))
        .to_string_lossy()
        .into_owned()
}

/// The levels a model with `map` takes: `null` takes one away, and the
/// highest two are there only where they are named.
fn levels_in(map: &LevelMap) -> Vec<EffortLevel> {
    LEVELS
        .into_iter()
        .filter(|level| match map.get(*level) {
            Some(given) => given.is_some(),
            None => !OPT_IN.contains(level),
        })
        .map(EffortLevel::new)
        .collect()
}

/// `file` as JSON with the line comments and trailing commas Pi allows in it,
/// or the default where there is none of that shape.
fn read<T: DeserializeOwned + Default>(file: &Path) -> T {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| {
            serde_json::from_str(&plain_json(text.trim_start_matches('\u{feff}'))).ok()
        })
        .unwrap_or_default()
}

/// `text` without its `//` comments and the commas before a closing bracket.
fn plain_json(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    // Where the last comma was written, while only blanks follow it.
    let mut comma = None;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                comma = None;
                plain.push(c);
                while let Some(c) = chars.next() {
                    plain.push(c);
                    match c {
                        '\\' => plain.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
                continue;
            }
            '/' if chars.peek() == Some(&'/') => {
                while chars.next_if(|c| *c != '\n').is_some() {}
                continue;
            }
            ',' => comma = Some(plain.len()),
            ']' | '}' => {
                if let Some(at) = comma.take() {
                    plain.remove(at);
                }
            }
            c if c.is_whitespace() => {}
            _ => comma = None,
        }
        plain.push(c);
    }
    plain
}

/// What a launcher offers: the list, with what Pi's files say of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// Each model with the levels it takes: none for one that does not think.
    models: Vec<(String, Vec<EffortLevel>)>,
    favorites: Vec<String>,
}

impl Choices {
    pub fn new(catalog: Catalog, files: &Files) -> Self {
        let models: Vec<(String, Vec<EffortLevel>)> = catalog
            .models
            .into_iter()
            .map(|model| {
                let levels = match files.levels.get(&model.name) {
                    _ if !model.thinks => Vec::new(),
                    Some(levels) => levels.clone(),
                    None => every_level(),
                };
                (model.name, levels)
            })
            .collect();
        let mut favorites: Vec<String> = Vec::new();
        for pattern in &files.enabled {
            for (name, _) in &models {
                if picks(pattern, name) && !favorites.contains(name) {
                    favorites.push(name.clone());
                }
            }
        }
        Self { models, favorites }
    }

    /// Every model, in Pi's order.
    pub fn names(&self) -> Vec<String> {
        self.models.iter().map(|(name, _)| name.clone()).collect()
    }

    /// The user's favorites among them, in the user's order.
    pub fn favorites(&self) -> Vec<String> {
        self.favorites.clone()
    }

    /// The levels some model takes, lowest first.
    pub fn efforts(&self) -> Vec<EffortLevel> {
        merged_levels(self.models.iter().map(|(_, levels)| levels.as_slice()))
    }

    /// The levels of each model that takes others than [`Self::efforts`].
    pub fn model_efforts(&self) -> Vec<(String, Vec<EffortLevel>)> {
        let every = self.efforts();
        self.models
            .iter()
            .filter(|(_, levels)| *levels != every)
            .cloned()
            .collect()
    }

    /// The levels `model` takes, or `None` for one that is not listed.
    pub fn efforts_of(&self, model: &str) -> Option<Vec<EffortLevel>> {
        self.models
            .iter()
            .find(|(name, _)| name == model)
            .map(|(_, levels)| levels.clone())
    }
}

/// Whether `pattern`, one of `enabledModels`, picks the model `name`: its name
/// or its id without the provider, whatever the case, with `*` and `?`, and
/// with or without a level after a colon.
fn picks(pattern: &str, name: &str) -> bool {
    let lower = pattern.trim().to_lowercase();
    let name = name.to_lowercase();
    let id = name.split_once('/').map_or("", |(_, id)| id);
    let without_level = lower
        .rsplit_once(':')
        .filter(|(_, level)| LEVELS.contains(level))
        .map(|(base, _)| base);
    [Some(lower.as_str()), without_level]
        .into_iter()
        .flatten()
        .any(|pattern| glob_match(pattern, &name, true) || glob_match(pattern, id, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    /// As 1.12.0 prints it: two spaces between columns, padded at the end too.
    const LISTED: &str = "\
provider      model            context  max-out  thinking  images
ollama        demo-model:7b    128K     16.4K    no        no    \n\
openai-codex  gpt-6-luna       272K     128K     yes       yes   \n\
openai-codex  gpt-6.3-astra    272K     128K     yes       yes   \n";

    fn levels(names: &[&str]) -> Vec<EffortLevel> {
        names.iter().copied().map(EffortLevel::new).collect()
    }

    fn choices(dirs: &TestDirs) -> Choices {
        Choices::new(Catalog::parse(LISTED).unwrap(), &Files::read(&dirs.home))
    }

    #[test]
    fn the_table_is_read_with_each_model_named_as_a_launch_names_it() {
        let catalog = Catalog::parse(&format!("Warning: something\n{LISTED}")).unwrap();
        let read: Vec<(&str, bool)> = catalog
            .models
            .iter()
            .map(|model| (model.name.as_str(), model.thinks))
            .collect();
        assert_eq!(
            read,
            [
                ("ollama/demo-model:7b", false),
                ("openai-codex/gpt-6-luna", true),
                ("openai-codex/gpt-6.3-astra", true),
            ]
        );
        // No models is an answer; anything else is none.
        let empty = "No models available. Use /login to log into a provider.\n";
        assert_eq!(Catalog::parse(empty), Some(Catalog::default()));
        assert_eq!(Catalog::parse("Error: something"), None);
        assert_eq!(Catalog::parse(""), None);
    }

    #[test]
    fn a_model_that_thinks_takes_every_level_until_pis_files_say_otherwise() {
        let dirs = TestDirs::new();
        let offered = choices(&dirs);
        assert_eq!(offered.efforts(), levels(&LEVELS));
        assert_eq!(offered.efforts_of("ollama/demo-model:7b"), Some(Vec::new()));
        assert_eq!(offered.efforts_of("openai/not-listed"), None);

        std::fs::write(
            dirs.home.join("models-store.json"),
            r#"{ "openai-codex": { "models": [
                { "id": "gpt-6-luna", "thinkingLevelMap": { "off": null, "minimal": "low", "xhigh": "xhigh" } },
                { "id": "gpt-6.3-astra" }
            ], "checkedAt": 1 } }"#,
        )
        .unwrap();
        let offered = choices(&dirs);
        let luna = levels(&["minimal", "low", "medium", "high", "xhigh"]);
        let astra = levels(&["off", "minimal", "low", "medium", "high"]);
        assert_eq!(
            offered.efforts_of("openai-codex/gpt-6-luna"),
            Some(luna.clone())
        );
        assert_eq!(
            offered.efforts_of("openai-codex/gpt-6.3-astra"),
            Some(astra)
        );

        // The user's own file changes a level of one, with the comments, the
        // trailing commas and the byte order mark Pi lets it have.
        std::fs::write(
            dirs.home.join("models.json"),
            "\u{feff}{ // mine\n  \"providers\": { \"openai-codex\": {\n    \"baseUrl\": \"https://example.com/a,]\", // \"kept\"\n    \"modelOverrides\": { \"gpt-6-luna\": { \"thinkingLevelMap\": { \"max\": \"max\", \"xhigh\": null, }, }, },\n  }, },\n}\n",
        )
        .unwrap();
        assert_eq!(
            choices(&dirs).efforts_of("openai-codex/gpt-6-luna"),
            Some(levels(&["minimal", "low", "medium", "high", "max"]))
        );

        // One nobody can read says nothing, and the other still holds.
        std::fs::write(dirs.home.join("models.json"), "{ not json").unwrap();
        assert_eq!(
            choices(&dirs).efforts_of("openai-codex/gpt-6-luna"),
            Some(luna)
        );
    }

    #[test]
    fn the_users_packages_are_read_as_an_extension_flag_takes_them_from_any_folder() {
        let dirs = TestDirs::new();
        let packages = || Files::read(&dirs.home).packages();
        assert_eq!(packages(), Vec::<String>::new());
        std::fs::write(
            dirs.home.join("settings.json"),
            r#"{ "packages": [
                "npm:pi-notes@1.2.0",
                { "source": "git:github.com/example/review", "skills": [] },
                "https://example.com/tools.git",
                7,
                "../my tools"
            ] }"#,
        )
        .unwrap();
        let local = dirs.home.parent().unwrap().join("my tools");
        assert_eq!(
            packages(),
            [
                "npm:pi-notes@1.2.0",
                "git:github.com/example/review",
                "https://example.com/tools.git",
                &local.to_string_lossy(),
            ]
        );
    }

    #[test]
    fn the_models_the_user_switches_between_are_the_favorites_in_their_order() {
        let dirs = TestDirs::new();
        assert_eq!(choices(&dirs).favorites(), Vec::<String>::new());
        for (enabled, picked) in [
            (
                r#"["openai-codex/gpt-6.3-astra:high", "demo-model:7b"]"#,
                &["openai-codex/gpt-6.3-astra", "ollama/demo-model:7b"][..],
            ),
            (
                r#"["GPT-6.3*", "openai-codex/*", "gone/model"]"#,
                &["openai-codex/gpt-6.3-astra", "openai-codex/gpt-6-luna"][..],
            ),
            ("null", &[][..]),
        ] {
            let settings = format!(r#"{{ "theme": "dark", "enabledModels": {enabled} }}"#);
            std::fs::write(dirs.home.join("settings.json"), settings).unwrap();
            assert_eq!(choices(&dirs).favorites(), picked, "{enabled}");
        }
    }
}
