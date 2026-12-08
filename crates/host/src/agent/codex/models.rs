//! Codex's models and their effort levels, from its own catalog:
//! `codex debug models` prints it as JSON, one object per model with its
//! `slug` (what `-m` takes), its `visibility` (`list` for a model Codex's
//! own picker offers, `hide` for one it does not), its `priority` (the
//! picker's order) and `supported_reasoning_levels[].effort` (what
//! `-c model_reasoning_effort` takes for it).
//!
//! Floti offers the listed models, in Codex's order, and the levels on its
//! own ladder; a level Codex has that the ladder does not (such as a hidden
//! model's `ultra`) is not offered. A hidden model is still known, so a
//! launch naming one is held to its own levels.

use floti_protocol::channels::sessions::EffortLevel;
use serde::Deserialize;

/// Every level on Floti's ladder, lowest first: what a launch can name.
pub const LADDER: [EffortLevel; 5] = [
    EffortLevel::Low,
    EffortLevel::Medium,
    EffortLevel::High,
    EffortLevel::Xhigh,
    EffortLevel::Max,
];

/// One model of the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// What `-m` takes.
    pub slug: String,
    /// Whether Codex's own picker offers it.
    pub listed: bool,
    /// The levels on Floti's ladder it takes, lowest first.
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
    /// without one after the rest in the order printed.
    pub fn parse(output: &str) -> Option<Self> {
        let raw: Raw = serde_json::from_str(output.trim()).ok()?;
        let mut models: Vec<(Option<i64>, Model)> = raw
            .models
            .into_iter()
            .filter(|model| !model.slug.trim().is_empty())
            .map(|model| {
                let named: Vec<EffortLevel> = model
                    .supported_reasoning_levels
                    .iter()
                    .filter_map(|level| level_named(&level.effort))
                    .collect();
                (
                    model.priority,
                    Model {
                        slug: model.slug,
                        listed: model.visibility.as_deref() == Some("list"),
                        efforts: LADDER
                            .into_iter()
                            .filter(|level| named.contains(level))
                            .collect(),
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

    /// Every level some listed model takes, lowest first.
    pub fn efforts(&self) -> Vec<EffortLevel> {
        LADDER
            .into_iter()
            .filter(|level| {
                self.models
                    .iter()
                    .any(|model| model.listed && model.efforts.contains(level))
            })
            .collect()
    }

    /// The model `slug` names, listed or hidden.
    pub fn model(&self, slug: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.slug == slug.trim())
    }
}

/// The level on Floti's ladder Codex's `word` is, or `None` for one the
/// ladder does not have.
pub fn level_named(word: &str) -> Option<EffortLevel> {
    LADDER.into_iter().find(|level| word_of(*level) == word)
}

/// `level` as Codex spells it in `model_reasoning_effort`, which is Floti's
/// own word for it.
pub fn word_of(level: EffortLevel) -> &'static str {
    match level {
        EffortLevel::Low => "low",
        EffortLevel::Medium => "medium",
        EffortLevel::High => "high",
        EffortLevel::Xhigh => "xhigh",
        EffortLevel::Max => "max",
    }
}

/// Why a launch of `model` (or of Codex's own default model, for `None`)
/// cannot be given `effort`, when the model's levels `takes` lack it: a
/// sentence naming both, and what the model does take.
pub fn refusal(model: Option<&str>, effort: EffortLevel, takes: &[EffortLevel]) -> Option<String> {
    if takes.contains(&effort) {
        return None;
    }
    let levels = if takes.is_empty() {
        "none".to_owned()
    } else {
        takes
            .iter()
            .map(|level| word_of(*level))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let word = word_of(effort);
    Some(match model {
        Some(model) => format!(
            "Codex's model {model} has no effort level {word}: it takes {levels}. Choose one of those, or another model."
        ),
        None => format!(
            "Codex has no effort level {word} on any model it lists: they take {levels}. Choose one of those."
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

    #[test]
    fn the_listed_models_in_codexs_order_and_every_level_they_take() {
        let catalog = Catalog::parse(PRINTED).expect("a catalog");
        assert_eq!(catalog.listed(), ["gpt-6-luna", "gpt-5.6-luna"]);
        assert_eq!(catalog.efforts(), LADDER);
    }

    #[test]
    fn a_hidden_model_is_known_by_its_own_levels_and_a_level_off_the_ladder_is_left_out() {
        let catalog = Catalog::parse(PRINTED).unwrap();
        assert_eq!(catalog.model("gpt-5.6-terra").unwrap().efforts, LADDER);
        assert_eq!(
            catalog.model("codex-auto-review").unwrap().efforts,
            [EffortLevel::Low, EffortLevel::Medium]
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
        let narrow = [EffortLevel::Low, EffortLevel::Medium];
        assert_eq!(refusal(Some("m"), EffortLevel::Low, &narrow), None);
        assert_eq!(
            refusal(Some("codex-auto-review"), EffortLevel::Max, &narrow).as_deref(),
            Some(
                "Codex's model codex-auto-review has no effort level max: it takes low, medium. Choose one of those, or another model."
            )
        );
        let refused = refusal(None, EffortLevel::Xhigh, &[]).unwrap();
        assert!(
            refused.contains("xhigh") && refused.contains("none"),
            "{refused}"
        );
    }

    #[test]
    fn each_level_is_codexs_word_for_it_both_ways() {
        for level in LADDER {
            assert_eq!(level_named(word_of(level)), Some(level));
        }
        assert_eq!(level_named("ultra"), None);
        assert_eq!(level_named("minimal"), None);
    }
}
