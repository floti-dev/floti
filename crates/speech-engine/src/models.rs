//! The two models of the program: their files, how they are loaded, and how
//! they are laid out for this computer.

use std::io;
use std::path::Path;

use floti_speech_cleanup::Tag;
use floti_speech_engine::cores;

use crate::cpus;
use crate::engine::{Model, Stop, layout};
use crate::pages::Pages;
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
    speech_pages: Pages,
    tagger_pages: Pages,
}

/// Which files a model has.
struct Files {
    encoder: &'static str,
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
        let [eight, _] = speech::ENCODERS;
        let encoder = speech::ENCODERS
            .into_iter()
            .find(|name| has(name))
            .unwrap_or(eight);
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
        match wanted.into_iter().find(|name| !has(name)) {
            Some(name) => Err(format!("The speech model’s file {name} is missing.")),
            None => Ok(files),
        }
    }

    fn graphs(&self) -> Vec<&'static str> {
        let tagger = self.has_tagger.then_some(tagger::GRAPH);
        let speech = [
            speech::FRONTEND,
            self.encoder,
            speech::DECODER,
            speech::JOINER,
        ];
        speech.into_iter().chain(tagger).collect()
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
    // The small one first, so that it can let go before the large one comes.
    let tagger = if files.has_tagger {
        Some(Tagger::load(runtime, graphs, tagger::read(folder)?).ok()?)
    } else {
        None
    };
    let tagger_pages = Pages::mapped(&Pages::default());
    tagger_pages.let_go();
    let tokens = speech::tokens(folder)?;
    let speech = Speech::load(runtime, graphs, files.encoder, tokens, cores::threads()).ok()?;
    let speech_pages = Pages::mapped(&tagger_pages);
    speech_pages.let_go();
    Some(Models {
        speech,
        tagger,
        speech_pages,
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
        self.speech_pages.let_go();
        self.tagger_pages.let_go();
    }
}
