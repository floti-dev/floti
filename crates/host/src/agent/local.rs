//! The models of this computer, as a launch on one or beside them is given
//! them: what a backend tells its program of each ([`LocalModelGiven`]), and
//! which model a conversation reopens on ([`Reopened`]).
//!
//! The way to them is [`Composition::local_models`](super::Composition), and
//! the one a launch runs on [`Composition::local_model`](super::Composition):
//! that, and never how a model is spelled, says it is one of Floti's, as an
//! agent can have a provider of its own called `local`.

use floti_protocol::channels::local_models::{LOCAL_MODEL_PREFIX, local_model_id};
use floti_protocol::channels::sessions::EffortLevel;
use serde_json::{Value, json};

/// The variable that holds the token of the local models' address, read by
/// the agent's program.
pub const LOCAL_KEY_ENV: &str = "FLOTI_LOCAL_KEY";

/// What stands before a local model's id in what a backend reads of its agent's
/// records ([`ModelUse`](floti_protocol::channels::sessions::ModelUse)), and
/// the provider Pi knows them by: no agent has one of that name.
pub const RECORDED_PREFIX: &str = "floti-local/";

/// The tokens a model's context holds at the least where nothing is known of it.
pub const CONTEXT_UNKNOWN: u64 = 32 * 1024;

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
    /// Whether it answers OpenAI's responses beside its chat completions. Only
    /// a server of the user's may not.
    pub responses: bool,
}

impl LocalModelGiven {
    /// One that is on this computer no more, for a conversation that was on it:
    /// what it asks is answered with that ([`gone_from_session`]).
    pub fn gone(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: id.to_owned(),
            context: CONTEXT_UNKNOWN,
            pictures: false,
            thinking: Thinking::default(),
            responses: true,
        }
    }

    /// As programs of Floti's read it, in a launch and in the list of models.
    pub fn told(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "context": self.context,
            "pictures": self.pictures,
            "thinking": {
                "switch": self.thinking.switch,
                "levels": self.thinking.levels,
                "byEffort": self.thinking.by_effort,
            },
        })
    }
}

/// What of a model's thinking a request sets, as its chat template reads it, or
/// the server of the user's that runs it.
/// A model that thinks whatever is asked has neither.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Thinking {
    /// It can be turned off.
    pub switch: bool,
    /// It takes low, medium and high.
    pub levels: bool,
    /// It is turned off by the level `none` too, and not by a word of its
    /// template's: so it is in a server of the user's.
    pub by_effort: bool,
}

impl Thinking {
    /// What the chat template `template` reads.
    pub fn read_by(template: &[u8]) -> Self {
        let has = |word: &[u8]| template.windows(word.len()).any(|at| at == word);
        Self {
            switch: has(b"enable_thinking"),
            levels: has(b"reasoning_effort"),
            by_effort: false,
        }
    }

    /// Itself, for a program that says one of the two to a model: on and off
    /// where a template takes that, and otherwise its levels. One that is turned
    /// off by a level has both.
    pub fn one_of_two(self) -> Self {
        Self {
            levels: self.levels && (self.by_effort || !self.switch),
            ..self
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
    /// One of the agent's own, which it goes on with by itself.
    Own,
    /// One of the agent's own, which it has to be given again.
    OwnNamed(String),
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
            Some(_) if self.asked && is_local && !self.crosses => Err(format!(
                "This {} conversation cannot move to a local model. Start a new session on it.",
                self.agent
            )),
            Some(_) if self.asked && given.is_some() => Ok(given),
            Some(RecordedModel::Own) => Ok(None),
            Some(RecordedModel::OwnNamed(model)) => Ok(Some(model.clone())),
        }
    }
}

/// Why a launch on local model `id` cannot be: it is on this computer no more.
pub fn gone(id: &str) -> String {
    format!("The local model {id} is not on this computer any more.")
}

/// [`gone`], for the person in a session that was on it.
pub fn gone_from_session(id: &str) -> String {
    format!("{} Choose another with /model.", gone(id))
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
        let named = RecordedModel::OwnNamed("mine".into());
        let (local, own) = (Some(&had), Some(&RecordedModel::Own));
        // What a profile gives a new session changes nothing.
        for given in [None, Some("local/two"), Some("gpt")] {
            assert_eq!(model(local, given, false, false), is("local/one"));
        }
        for given in [None, Some("local/two"), Some("gpt")] {
            assert_eq!(model(own, given, false, true), Ok(None));
            assert_eq!(model(Some(&named), given, false, false), is("mine"));
        }
        assert_eq!(model(own, Some("gpt"), true, false), is("gpt"));
        assert_eq!(model(Some(&named), None, true, false), is("mine"));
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
