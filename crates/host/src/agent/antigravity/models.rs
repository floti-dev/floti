//! Antigravity's models and their effort levels, from its own catalog:
//! `agy models` lists one id a line, each `<model>-<effort>` (as 1.6.0
//! lists `gemini-4-neon-low` … `gemini-4-neon-xhigh`), or a bare `<model>`
//! for one that takes no effort (`gemini-pro-orchestrator`).
//!
//! Floti offers base models, each with its own levels, in the order agy
//! lists them, and launches `--model <base> --effort <level>`. An id whose
//! last word is not an effort agy takes is a model of its own. agy's Claude
//! models are in its list too, and stay this backend's: a model choice never
//! crosses backends.
//!
//! agy asks Google for the list: online it answers in 2.4 to 3 s, and
//! offline it fails after 10.3 s, so it is read off the start path
//! ([`crate::agent::catalogs`]) and a read that failed keeps no catalog.

use floti_protocol::channels::sessions::EffortLevel;

use crate::agent::catalogs::{self, Listing};

/// The effort words agy's `--effort` takes (1.6.0's help: `none`, `low`,
/// `medium`, `high`, `xhigh`, `max`), lowest first: the last word of an id
/// that is one of these names its level.
pub const EFFORT_WORDS: [&str; 6] = ["none", "low", "medium", "high", "xhigh", "max"];

/// The levels offered with no catalog to read, for agy to decide: the five
/// every Floti client knows.
pub fn without_catalog() -> Vec<EffortLevel> {
    EffortLevel::ladder()
}

/// One base model of the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// What `--model` takes.
    pub name: String,
    /// The levels it takes, in agy's order, lowest first; none for a model
    /// listed without an effort.
    pub efforts: Vec<EffortLevel>,
}

/// The catalog, in agy's own order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub models: Vec<Model>,
}

/// `agy models`, read by [`Catalog::parse`].
impl Listing for Catalog {
    const ARGS: &'static [&'static str] = &["models"];

    fn parse(output: &str) -> Option<Self> {
        Catalog::parse(output)
    }
}

/// The id a line of `agy models` names: its first word, after a list
/// bullet, when that word is spelled as an id is (lowercase letters, digits,
/// `.`, `_` and `-`, starting with a letter or digit). A line such as
/// `Fetching available models...` names none.
fn id_on(line: &str) -> Option<&str> {
    let line = line.trim();
    let line = ["- ", "* ", "• "]
        .iter()
        .find_map(|bullet| line.strip_prefix(bullet))
        .unwrap_or(line)
        .trim_start();
    let word = line.split_whitespace().next()?;
    let first = word.chars().next()?;
    let spelled = (first.is_ascii_lowercase() || first.is_ascii_digit())
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    spelled.then_some(word)
}

/// `id` as its base model and its level: the last `-` word when it is one
/// of [`EFFORT_WORDS`], else the whole id with none.
fn split(id: &str) -> (&str, Option<&str>) {
    match id.rsplit_once('-') {
        Some((base, effort)) if !base.is_empty() && EFFORT_WORDS.contains(&effort) => {
            (base, Some(effort))
        }
        _ => (id, None),
    }
}

impl Catalog {
    /// The catalog `agy models` printed, or `None` for output that names no
    /// model (agy offline prints only an error). Each base model comes once,
    /// where agy first lists it, with its levels in the order agy lists
    /// them.
    pub fn parse(output: &str) -> Option<Self> {
        let mut models: Vec<Model> = Vec::new();
        for id in output.lines().filter_map(id_on) {
            let (base, effort) = split(id);
            let at = match models.iter().position(|model| model.name == base) {
                Some(at) => at,
                None => {
                    models.push(Model {
                        name: base.to_owned(),
                        efforts: Vec::new(),
                    });
                    models.len() - 1
                }
            };
            if let Some(level) = effort.and_then(EffortLevel::parse)
                && !models[at].efforts.contains(&level)
            {
                models[at].efforts.push(level);
            }
        }
        (!models.is_empty()).then_some(Self { models })
    }

    /// The base models, in agy's order.
    pub fn names(&self) -> Vec<String> {
        self.models.iter().map(|model| model.name.clone()).collect()
    }

    /// Every level some model takes, lowest first.
    pub fn efforts(&self) -> Vec<EffortLevel> {
        catalogs::merged_levels(self.models.iter().map(|model| model.efforts.as_slice()))
    }

    /// Each model's own levels, in agy's order.
    pub fn model_efforts(&self) -> Vec<(String, Vec<EffortLevel>)> {
        self.models
            .iter()
            .map(|model| (model.name.clone(), model.efforts.clone()))
            .collect()
    }

    /// The model `name` names.
    pub fn model(&self, name: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.name == name.trim())
    }
}

/// Why a launch of `model` (or of agy's own default model, for `None`)
/// cannot be given `effort`, when the model's levels `takes` lack it: a
/// sentence naming both, and what the model does take.
pub fn refusal(model: Option<&str>, effort: &EffortLevel, takes: &[EffortLevel]) -> Option<String> {
    catalogs::refusal("Antigravity", model, effort, takes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `agy models` as 1.6.0 lists it (the proof record's ids).
    const PRINTED: &str = "gemini-4-neon-low
gemini-4-neon-medium
gemini-4-neon-high
gemini-4-neon-xhigh
gemini-4-carbon-low
gemini-4-carbon-medium
gemini-4-carbon-high
gemini-4-hydrogen-low
gemini-4-hydrogen-medium
gemini-4-hydrogen-high
gemini-4-hydrogen-xhigh
gemini-pro-orchestrator
gemini-pro-orchestrator-neon
claude-opus-5-5-low
claude-opus-5-5-medium
claude-opus-5-5-high
claude-sonnet-5-5-low
claude-sonnet-5-5-medium
claude-sonnet-5-5-high
";

    fn levels(words: &[&str]) -> Vec<EffortLevel> {
        words.iter().copied().map(EffortLevel::new).collect()
    }

    #[test]
    fn ids_become_base_models_each_with_its_own_levels_in_agys_order() {
        let catalog = Catalog::parse(PRINTED).expect("a catalog");
        assert_eq!(
            catalog.names(),
            [
                "gemini-4-neon",
                "gemini-4-carbon",
                "gemini-4-hydrogen",
                "gemini-pro-orchestrator",
                "gemini-pro-orchestrator-neon",
                "claude-opus-5-5",
                "claude-sonnet-5-5"
            ]
        );
        assert_eq!(
            catalog.model("gemini-4-carbon").unwrap().efforts,
            levels(&["low", "medium", "high"])
        );
        assert_eq!(
            catalog.model("claude-opus-5-5").unwrap().efforts,
            levels(&["low", "medium", "high"])
        );
        assert_eq!(
            catalog.efforts(),
            levels(&["low", "medium", "high", "xhigh"])
        );
    }

    #[test]
    fn a_model_listed_without_an_effort_takes_none() {
        let catalog = Catalog::parse(PRINTED).unwrap();
        assert!(
            catalog
                .model("gemini-pro-orchestrator")
                .unwrap()
                .efforts
                .is_empty()
        );
        // `neon` is no effort word, so the whole id is a model.
        assert!(
            catalog
                .model("gemini-pro-orchestrator-neon")
                .unwrap()
                .efforts
                .is_empty()
        );
    }

    #[test]
    fn bullets_headers_and_messages_around_the_ids_are_skipped() {
        let catalog = Catalog::parse(
            "Fetching available models...\nAvailable models:\n  - gemini-4-neon-low\n  * gemini-4-neon-max (default)\n\n",
        )
        .unwrap();
        assert_eq!(catalog.names(), ["gemini-4-neon"]);
        assert_eq!(
            catalog.model("gemini-4-neon").unwrap().efforts,
            levels(&["low", "max"])
        );
    }

    #[test]
    fn output_that_names_no_model_is_none() {
        assert_eq!(Catalog::parse(""), None);
        assert_eq!(
            Catalog::parse(
                "Fetching available models... Error: timed out waiting for available models"
            ),
            None
        );
    }

    #[test]
    fn an_effort_the_model_lacks_is_refused_naming_both_and_what_it_takes() {
        let catalog = Catalog::parse(PRINTED).unwrap();
        let carbon = &catalog.model("gemini-4-carbon").unwrap().efforts;
        assert_eq!(
            refusal(Some("gemini-4-carbon"), &EffortLevel::new("xhigh"), carbon).as_deref(),
            Some(
                "Antigravity's model gemini-4-carbon has no effort level xhigh: it takes low, medium, high. Choose one of those, or another model."
            )
        );
        assert_eq!(
            refusal(Some("gemini-4-carbon"), &EffortLevel::new("high"), carbon),
            None
        );
        let orchestrator = refusal(
            Some("gemini-pro-orchestrator"),
            &EffortLevel::new("low"),
            &[],
        )
        .expect("refused");
        assert!(orchestrator.contains("takes none"), "{orchestrator}");
    }
}
