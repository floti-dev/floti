//! Codex's models and their effort levels, from its own catalog:
//! `codex debug models` prints it as JSON, one object per model with its
//! `slug` (what `-m` takes), its `visibility` (`list` for a model Codex's
//! own picker offers, `hide` for one it does not), its `priority` (the
//! picker's order) and `supported_reasoning_levels[].effort` (what
//! `-c model_reasoning_effort` takes for it).
//!
//! Floti offers the listed models, in Codex's order, and each model's own
//! levels, Codex's words as it prints them (`ultra`, `persistent` and any
//! other). A hidden model is still known, so a launch naming one is held to
//! its own levels.

use floti_protocol::channels::sessions::EffortLevel;
use serde::Deserialize;

/// The levels offered with no catalog to read, for Codex to decide: the
/// five every Floti client knows.
pub fn without_catalog() -> Vec<EffortLevel> {
    EffortLevel::ladder()
}

/// One model of the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// What `-m` takes.
    pub slug: String,
    /// Whether Codex's own picker offers it.
    pub listed: bool,
    /// The levels it takes, in Codex's order, lowest first.
    pub efforts: Vec<EffortLevel>,
}

/// The catalog, in Codex's own order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub models: Vec<Model>,
}

#[derive(Deserialize)]
struct Raw {
    models: Vec<RawModel>,
}

#[derive(Deserialize)]
struct RawModel {
    slug: String,
    #[serde(default)]
    visibility: Option<String>,
    #[serde(default)]
    priority: Option<i64>,
    #[serde(default)]
    supported_reasoning_levels: Vec<RawLevel>,
}

#[derive(Deserialize)]
struct RawLevel {
    effort: String,
}

impl Catalog {
    /// The catalog `codex debug models` printed, or `None` for output that
    /// is not one. Models are ordered by their priority, lowest first, those
    /// without one after the rest in the order printed. A level that is not
    /// one word is left out.
    pub fn parse(output: &str) -> Option<Self> {
        let raw: Raw = serde_json::from_str(output.trim()).ok()?;
        let mut models: Vec<(Option<i64>, Model)> = raw
            .models
            .into_iter()
            .filter(|model| !model.slug.trim().is_empty())
            .map(|model| {
                let mut efforts: Vec<EffortLevel> = Vec::new();
                for level in &model.supported_reasoning_levels {
                    if let Some(level) = EffortLevel::parse(&level.effort)
                        && !efforts.contains(&level)
                    {
                        efforts.push(level);
                    }
                }
                (
                    model.priority,
                    Model {
                        slug: model.slug,
                        listed: model.visibility.as_deref() == Some("list"),
                        efforts,
                    },
                )
            })
            .collect();
        models.sort_by_key(|(priority, _)| priority.map_or((1, 0), |at| (0, at)));
        Some(Self {
            models: models.into_iter().map(|(_, model)| model).collect(),
        })
    }

    /// The slugs Codex's picker lists, in its order.
    pub fn listed(&self) -> Vec<String> {
        self.models
            .iter()
            .filter(|model| model.listed)
            .map(|model| model.slug.clone())
            .collect()
    }

    /// Every level some listed model takes, lowest first: each listed
    /// model's levels in its order, a level one model has that an earlier
    /// one lacks placed after the level it follows there.
    pub fn efforts(&self) -> Vec<EffortLevel> {
        let mut merged: Vec<EffortLevel> = Vec::new();
        for model in self.models.iter().filter(|model| model.listed) {
            let mut at = 0;
            for level in &model.efforts {
                match merged.iter().position(|kept| kept == level) {
                    Some(found) => at = found + 1,
                    None => {
                        merged.insert(at, level.clone());
                        at += 1;
                    }
                }
            }
        }
        merged
    }

    /// Each listed model's own levels, in the picker's order.
    pub fn model_efforts(&self) -> Vec<(String, Vec<EffortLevel>)> {
        self.models
            .iter()
            .filter(|model| model.listed)
            .map(|model| (model.slug.clone(), model.efforts.clone()))
            .collect()
    }

    /// The model `slug` names, listed or hidden.
    pub fn model(&self, slug: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.slug == slug.trim())
    }
}

/// Why a launch of `model` (or of Codex's own default model, for `None`)
/// cannot be given `effort`, when the model's levels `takes` lack it: a
/// sentence naming both, and what the model does take.
pub fn refusal(model: Option<&str>, effort: &EffortLevel, takes: &[EffortLevel]) -> Option<String> {
    if takes.contains(effort) {
        return None;
    }
    let levels = if takes.is_empty() {
        "none".to_owned()
    } else {
        takes
            .iter()
            .map(EffortLevel::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    };
    Some(match model {
        Some(model) => format!(
            "Codex's model {model} has no effort level {effort}: it takes {levels}. Choose one of those, or another model."
        ),
        None => format!(
            "Codex has no effort level {effort} on any model it lists: they take {levels}. Choose one of those."
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `codex debug models` as 0.174.0 printed it, each model cut to the
    /// fields read here and a few beside them.
    const PRINTED: &str = r#"{"models":[
      {"slug":"gpt-reserve","display_name":"GPT-Reserve","default_reasoning_level":"medium","supported_reasoning_levels":[{"effort":"low","description":"Fast"},{"effort":"medium","description":"Balanced"},{"effort":"high","description":"Deep"},{"effort":"xhigh","description":"Extra"},{"effort":"max","description":"Maximum"}],"visibility":"hide","priority":1},
      {"slug":"gpt-6-luna","display_name":"GPT-6-Luna","default_reasoning_level":"medium","supported_reasoning_levels":[{"effort":"low","description":"Fast"},{"effort":"medium","description":"Balanced"},{"effort":"high","description":"Deep"},{"effort":"xhigh","description":"Extra"},{"effort":"max","description":"Maximum"}],"visibility":"list","priority":2},
      {"slug":"gpt-5.6-terra","display_name":"GPT-5.6-Terra","default_reasoning_level":"medium","supported_reasoning_levels":[{"effort":"low","description":"Fast"},{"effort":"medium","description":"Balanced"},{"effort":"high","description":"Deep"},{"effort":"xhigh","description":"Extra"},{"effort":"max","description":"Maximum"},{"effort":"ultra","description":"Beyond"}],"visibility":"hide","priority":3},
      {"slug":"gpt-5.6-luna","display_name":"GPT-5.6-Luna","default_reasoning_level":"medium","supported_reasoning_levels":[{"effort":"low","description":"Fast"},{"effort":"medium","description":"Balanced"},{"effort":"high","description":"Deep"},{"effort":"xhigh","description":"Extra"},{"effort":"max","description":"Maximum"}],"visibility":"list","priority":4},
      {"slug":"codex-auto-review","display_name":"Codex Auto Review","default_reasoning_level":"medium","supported_reasoning_levels":[{"effort":"low","description":"Fast"},{"effort":"medium","description":"Balanced"}],"visibility":"hide","priority":5}
    ]}"#;

    fn levels(words: &[&str]) -> Vec<EffortLevel> {
        words.iter().copied().map(EffortLevel::new).collect()
    }

    const FIVE: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

    #[test]
    fn the_listed_models_in_codexs_order_and_every_level_they_take() {
        let catalog = Catalog::parse(PRINTED).expect("a catalog");
        assert_eq!(catalog.listed(), ["gpt-6-luna", "gpt-5.6-luna"]);
        assert_eq!(catalog.efforts(), levels(&FIVE));
    }

    #[test]
    fn a_hidden_model_is_known_by_its_own_levels_codexs_words_included() {
        let catalog = Catalog::parse(PRINTED).unwrap();
        assert_eq!(
            catalog.model("gpt-5.6-terra").unwrap().efforts,
            levels(&["low", "medium", "high", "xhigh", "max", "ultra"])
        );
        assert_eq!(
            catalog.model("codex-auto-review").unwrap().efforts,
            levels(&["low", "medium"])
        );
        assert!(catalog.model("gpt-unknown").is_none());
    }

    #[test]
    fn models_are_ordered_by_priority_and_those_without_one_come_last() {
        let catalog = Catalog::parse(
            r#"{"models":[{"slug":"c","visibility":"list"},{"slug":"b","visibility":"list","priority":9},{"slug":"a","visibility":"list","priority":1}]}"#,
        )
        .unwrap();
        assert_eq!(catalog.listed(), ["a", "b", "c"]);
    }

    #[test]
    fn output_that_is_no_catalog_is_none() {
        assert_eq!(Catalog::parse(""), None);
        assert_eq!(Catalog::parse("error: not logged in"), None);
        assert_eq!(Catalog::parse(r#"{"data":[]}"#), None);
    }

    #[test]
    fn an_effort_the_model_lacks_is_refused_naming_both_and_what_it_takes() {
        let narrow = levels(&["low", "medium"]);
        assert_eq!(refusal(Some("m"), &EffortLevel::new("low"), &narrow), None);
        assert_eq!(
            refusal(Some("codex-auto-review"), &EffortLevel::new("max"), &narrow).as_deref(),
            Some(
                "Codex's model codex-auto-review has no effort level max: it takes low, medium. Choose one of those, or another model."
            )
        );
        let refused = refusal(None, &EffortLevel::new("xhigh"), &[]).unwrap();
        assert!(
            refused.contains("xhigh") && refused.contains("none"),
            "{refused}"
        );
    }

    #[test]
    fn listed_models_levels_past_max_are_offered_and_each_model_keeps_its_own() {
        let catalog = Catalog::parse(
            r#"{"models":[
              {"slug":"gpt-6.3","visibility":"list","priority":1,"supported_reasoning_levels":[{"effort":"low"},{"effort":"high"},{"effort":"max"}]},
              {"slug":"gpt-6.3-astra","visibility":"list","priority":2,"supported_reasoning_levels":[{"effort":"low"},{"effort":"medium"},{"effort":"high"},{"effort":"xhigh"},{"effort":"max"},{"effort":"ultra"},{"effort":"persistent"}]},
              {"slug":"gpt-hidden","visibility":"hide","priority":3,"supported_reasoning_levels":[{"effort":"secret"}]},
              {"slug":"gpt-odd","visibility":"list","priority":4,"supported_reasoning_levels":[{"effort":"two words"},{"effort":" Low "}]}
            ]}"#,
        )
        .unwrap();
        assert_eq!(
            catalog.efforts(),
            levels(&[
                "low",
                "medium",
                "high",
                "xhigh",
                "max",
                "ultra",
                "persistent"
            ])
        );
        assert_eq!(
            catalog.model_efforts(),
            [
                ("gpt-6.3".to_owned(), levels(&["low", "high", "max"])),
                (
                    "gpt-6.3-astra".to_owned(),
                    levels(&[
                        "low",
                        "medium",
                        "high",
                        "xhigh",
                        "max",
                        "ultra",
                        "persistent"
                    ])
                ),
                ("gpt-odd".to_owned(), levels(&["low"])),
            ]
        );
    }
}
