//! The models of this computer, as a launch on one or beside them is given
//! them: what a backend tells its program of each ([`LocalModelGiven`]), and
//! which model a conversation reopens on ([`Reopened`]).
//!
//! The way to them is [`Composition::local_models`](super::Composition), and
//! the list [`Composition::local_model_list`](super::Composition).

use floti_protocol::channels::local_models::{LOCAL_MODEL_PREFIX, local_model_id};
use floti_protocol::channels::sessions::EffortLevel;

/// The variable that holds the token of the local models' address, read by
/// the agent's program.
pub const LOCAL_KEY_ENV: &str = "FLOTI_LOCAL_KEY";

/// One local model as a launch is told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalModelGiven {
    /// Its id alone, as a request names it.
    pub id: String,
    pub name: String,
    /// The tokens its context holds at the least, however little room the
    /// computer has when it is loaded.
    pub context: u64,
    /// Whether it reads pictures.
    pub pictures: bool,
    pub thinking: Thinking,
}

/// What of a model's thinking a request sets, as its chat template reads it.
/// A model that thinks whatever is asked has neither.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Thinking {
    /// It can be turned off.
    pub switch: bool,
    /// It takes low, medium and high.
    pub levels: bool,
}

impl Thinking {
    /// What the chat template `template` reads.
    pub fn read_by(template: &[u8]) -> Self {
        let has = |word: &[u8]| template.windows(word.len()).any(|at| at == word);
        Self {
            switch: has(b"enable_thinking"),
            levels: has(b"reasoning_effort"),
        }
    }

    /// The levels a request may name, lowest first, `off` being the program's
    /// word for none.
    pub fn efforts(self, off: &'static str) -> Vec<&'static str> {
        let mut efforts = Vec::new();
        if self.switch {
            efforts.push(off);
        }
        if self.levels {
            efforts.extend(["low", "medium", "high"]);
        } else if self.switch {
            efforts.push("medium");
        }
        efforts
    }

    /// The level nearest to `asked`, or `None` for a model that takes none: a
    /// profile's level is meant for any model.
    pub fn nearest(self, asked: &EffortLevel, off: &'static str) -> Option<EffortLevel> {
        let wanted = match asked.as_str() {
            "off" | "none" if self.switch => off,
            "off" | "none" | "minimal" | "low" if self.levels => "low",
            "medium" => "medium",
            _ if self.levels => "high",
            _ => "medium",
        };
        let takes = self.efforts(off);
        takes.contains(&wanted).then(|| EffortLevel::new(wanted))
    }
}

/// The model a conversation was on last, as its own record has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedModel {
    /// A local one, by its id.
    Local(String),
    /// One of the agent's own.
    Own,
}

/// A conversation about to be reopened, and what is known of its model.
#[derive(Debug, Clone, Copy)]
pub struct Reopened<'a> {
    /// The agent's name.
    pub agent: &'a str,
    pub recorded: Option<&'a RecordedModel>,
    /// What the launch gives.
    pub given: Option<&'a str>,
    /// Whether that was asked for this conversation, and is not only what its
    /// profile or role gives a new one.
    pub asked: bool,
    /// Whether a conversation can go from a local model to one of the agent's
    /// own and back.
    pub crosses: bool,
}

impl Reopened<'_> {
    /// The model to reopen it on, or `None` to leave it to the agent.
    ///
    /// # Errors
    ///
    /// A sentence, where the model asked for is one it cannot go on with.
    pub fn model(self) -> Result<Option<String>, String> {
        let given = self.given.map(str::to_owned);
        let is_local = self
            .given
            .is_some_and(|model| local_model_id(model).is_some());
        match self.recorded {
            None => Ok(given),
            Some(RecordedModel::Local(id)) => match given {
                Some(given) if self.asked && (is_local || self.crosses) => Ok(Some(given)),
                Some(_) if self.asked => Err(format!(
                    "This {} conversation runs on local models only. Choose a local model, or start a new session.",
                    self.agent
                )),
                _ => Ok(Some(format!("{LOCAL_MODEL_PREFIX}{id}"))),
            },
            Some(RecordedModel::Own) if is_local => {
                if !self.asked {
                    Ok(None)
                } else if self.crosses {
                    Ok(given)
                } else {
                    Err(format!(
                        "This {} conversation cannot move to a local model. Start a new session on it.",
                        self.agent
                    ))
                }
            }
            Some(RecordedModel::Own) => Ok(given),
        }
    }
}

/// Why a launch on local model `id` cannot be: it is on this computer no more.
pub fn gone(id: &str) -> String {
    format!("The local model {id} is not on this computer any more.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_the_nearest_one_the_models_template_reads() {
        let switch = Thinking::read_by(b"{% if enable_thinking %}<think>{% endif %}");
        let levels = Thinking::read_by(b"Reasoning: {{ reasoning_effort }}");
        let none = Thinking::read_by(b"{{ messages }}");
        let nearest = |thinking: Thinking| {
            ["none", "low", "medium", "max"].map(|asked| {
                let level = thinking.nearest(&EffortLevel::new(asked), "off");
                level.map(|level| level.as_str().to_owned())
            })
        };
        let words = |all: [&str; 4]| all.map(|word| Some(word.to_owned()));
        assert_eq!(
            nearest(switch),
            words(["off", "medium", "medium", "medium"])
        );
        assert_eq!(nearest(levels), words(["low", "low", "medium", "high"]));
        assert_eq!(nearest(none), [None, None, None, None]);
        assert_eq!(switch.efforts("none"), ["none", "medium"]);
        assert_eq!(levels.efforts("none"), ["low", "medium", "high"]);
    }

    #[test]
    fn a_conversation_reopens_on_the_model_it_had_unless_another_is_asked_for() {
        let had = RecordedModel::Local("one".into());
        let model = |recorded, given, asked, crosses| {
            Reopened {
                agent: "Codex",
                recorded,
                given,
                asked,
                crosses,
            }
            .model()
        };
        let is = |model: &str| Ok(Some(model.to_owned()));
        let (local, own) = (Some(&had), Some(&RecordedModel::Own));
        // What a profile gives a new session changes nothing.
        for given in [None, Some("local/two"), Some("gpt")] {
            assert_eq!(model(local, given, false, false), is("local/one"));
        }
        assert_eq!(model(own, Some("local/two"), false, true), Ok(None));
        assert_eq!(model(own, Some("gpt"), false, false), is("gpt"));
        assert_eq!(
            model(None, Some("local/two"), false, false),
            is("local/two")
        );

        assert_eq!(
            model(local, Some("local/two"), true, false),
            is("local/two")
        );
        assert_eq!(model(local, Some("gpt"), true, true), is("gpt"));
        assert_eq!(model(own, Some("local/two"), true, true), is("local/two"));
        assert!(model(local, Some("gpt"), true, false).is_err());
        assert!(model(own, Some("local/two"), true, false).is_err());
    }
}
