//! The two models of the program: their files, how they are loaded, and how
//! they are laid out for this computer.

use std::io;
use std::path::Path;

use floti_speech_cleanup::Tag;
use floti_speech_engine::cores;

use crate::cpus;
use crate::engine::{Model, Stop, layout};
use crate::pages::{Pages, Seen};
use crate::processor;
use crate::runtime::{self, Runtime};
use crate::speech::{self, Speech};
use crate::tagger::{self, Tagger};

const NOT_LOADED: &str = "The speech model could not be loaded. One of its files may be damaged.";
const NO_FOLDER: &str = "The folder of the speech model is missing.";

pub struct Models {
    speech: Speech,
    /// A model may come without one.
    tagger: Option<Tagger>,
    tagger_pages: Pages,
}

/// Which files a model has.
struct Files {
    /// The parts of the encoder, in their order.
    encoder: Vec<String>,
    has_tagger: bool,
}

impl Files {
    /// # Errors
    ///
    /// A sentence for the user when one is missing.
    fn of(folder: &Path) -> Result<Self, String> {
        if !folder.is_dir() {
            return Err(NO_FOLDER.into());
        }
        let has = |name: &str| folder.join(name).is_file();
        let names = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let encoder = encoder(names.filter_map(|file| file.file_name().into_string().ok()));
        if encoder.is_empty() {
            return Err(missing("encoder"));
        }
        let has_tagger = [tagger::GRAPH, tagger::RULES, tagger::TABLE]
            .into_iter()
            .any(has);
        let files = Self {
            encoder,
            has_tagger,
        };
        let beside = if has_tagger {
            &[tagger::RULES, tagger::TABLE][..]
        } else {
            &[]
        };
        let wanted = files
            .graphs()
            .into_iter()
            .chain([speech::TOKENS])
            .chain(beside.iter().copied());
        if let Some(name) = wanted.into_iter().find(|name| !has(name)) {
            return Err(missing(name));
        }
        Ok(files)
    }

    fn graphs(&self) -> Vec<&str> {
        let tagger = self.has_tagger.then_some(tagger::GRAPH);
        let speech = [speech::FRONTEND, speech::DECODER, speech::JOINER];
        let encoder = self.encoder.iter().map(String::as_str);
        speech.into_iter().chain(encoder).chain(tagger).collect()
    }

    /// The graphs and the files of weights beside them.
    fn sources(&self, folder: &Path) -> Vec<String> {
        let graphs = self.graphs();
        let weights = graphs.iter().map(|graph| weights_of(graph));
        let weights = weights.filter(|name| folder.join(name).is_file());
        graphs
            .iter()
            .map(|&graph| graph.to_owned())
            .chain(weights)
            .collect()
    }
}

fn missing(name: &str) -> String {
    format!("The speech model’s file {name} is missing.")
}

/// The graphs of the encoder among the `names` of a model's files: its parts,
/// `encoder-0.int8.onnx`, `encoder-1.int8.onnx` and so on, or a whole one, as
/// `encoder.int8.onnx`. None when a part between two others is not there.
fn encoder(names: impl Iterator<Item = String>) -> Vec<String> {
    let (mut parts, mut whole) = (Vec::new(), Vec::new());
    for name in names {
        let Some(rest) = name
            .strip_prefix("encoder")
            .and_then(|rest| rest.strip_suffix(".onnx"))
        else {
            continue;
        };
        if let Some(part) = rest.strip_prefix('-') {
            let number = part.split('.').next().and_then(|part| part.parse().ok());
            parts.extend(number.map(|number: usize| (number, name)));
        } else {
            whole.push(name);
        }
    }
    parts.sort();
    if parts.is_empty() {
        whole.truncate(1);
        return whole;
    }
    let in_order = parts.iter().enumerate().all(|(at, part)| part.0 == at);
    let names = parts.into_iter().map(|(_, name)| name);
    names.filter(|_| in_order).collect()
}

/// The file a graph's weights are in, where they are not in the graph.
fn weights_of(graph: &str) -> String {
    format!("{}.weights", graph.trim_end_matches(".onnx"))
}

/// Loads the models in `folder`, from the files in `packed` where those are for
/// this computer and for this model.
///
/// # Errors
///
/// A sentence for the user when a file is missing or damaged.
pub fn load(folder: &Path, packed: Option<&Path>) -> Result<Models, String> {
    let files = Files::of(folder)?;
    cpus::ask_for(cores::threads());
    let runtime = Runtime::new().map_err(|_| NOT_LOADED)?;
    let fitting = packed.filter(|packed| {
        let (runtime, processor) = (runtime::version(), processor::name());
        let made_for = layout::For {
            runtime: &runtime,
            processor: &processor,
        };
        layout::fits(&made_for, folder, &files.sources(folder), packed)
    });
    // Should those not load after all, the model is still there as it came.
    let found = fitting.and_then(|packed| load_from(&runtime, folder, packed, &files));
    found
        .or_else(|| load_from(&runtime, folder, folder, &files))
        .ok_or_else(|| NOT_LOADED.into())
}

fn load_from(runtime: &Runtime, folder: &Path, graphs: &Path, files: &Files) -> Option<Models> {
    let mut seen = Seen::default();
    // The small one first, so that it can let go before the large one comes.
    let tagger = if files.has_tagger {
        Some(Tagger::load(runtime, graphs, tagger::read(folder)?).ok()?)
    } else {
        None
    };
    let tagger_pages = seen.new_ones();
    let tokens = speech::tokens(folder)?;
    let threads = cores::threads();
    let speech = Speech::load(runtime, graphs, &files.encoder, tokens, threads, &mut seen).ok()?;
    Some(Models {
        speech,
        tagger,
        tagger_pages,
    })
}

/// Writes the models in `folder` into `packed`, laid out for this computer.
///
/// # Errors
///
/// Why there is no such folder then.
pub fn pack(folder: &Path, packed: &Path) -> Result<(), String> {
    let files = Files::of(folder)?;
    let runtime = Runtime::new().map_err(|_| NOT_LOADED)?;
    let (version, processor) = (runtime::version(), processor::name());
    let made_for = layout::For {
        runtime: &version,
        processor: &processor,
    };
    layout::write(
        &made_for,
        folder,
        &files.sources(folder),
        packed,
        |target| {
            for graph in files.graphs() {
                runtime
                    .lay_out(&folder.join(graph), &target.join(graph), &weights_of(graph))
                    .map_err(io::Error::other)?;
            }
            Ok(())
        },
    )
    .map_err(|err| format!("The speech model could not be laid out for this computer: {err}"))
}

impl Model for Models {
    fn hear(&mut self, sound: &[f32], stop: &Stop) -> Option<String> {
        self.speech.hear(sound, stop)
    }

    fn mark(&mut self, text: &str) -> Option<Vec<Tag>> {
        self.tagger.as_mut()?.mark(text)
    }

    fn rest(&mut self) {
        self.speech.rest();
        self.tagger_pages.let_go();
    }
}

#[cfg(test)]
mod tests {
    use super::encoder;

    fn of(names: &[&str]) -> Vec<String> {
        encoder(names.iter().map(|name| (*name).to_owned()))
    }

    #[test]
    fn the_models_encoder_is_its_parts_in_order_or_a_whole_one() {
        let others = ["encoder-0.int8.weights", "decoder.int8.onnx", "tokens.txt"];
        let parts: Vec<String> = (0..11)
            .map(|at| format!("encoder-{at}.int8.onnx"))
            .collect();
        let mut names: Vec<&str> = parts.iter().map(String::as_str).chain(others).collect();
        names.reverse();
        assert_eq!(of(&names), parts);
        assert_eq!(
            of(&["encoder.int8.weights", "encoder.int8.onnx"]),
            ["encoder.int8.onnx"]
        );
        assert!(of(&others).is_empty());
        assert!(of(&["encoder-0.onnx", "encoder-2.onnx"]).is_empty());
        assert!(of(&["encoder-1.onnx"]).is_empty());
    }
}
