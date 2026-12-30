//! Parakeet TDT 0.6B v3, run by sherpa-onnx.

use std::collections::HashSet;
use std::path::Path;

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig};

use crate::cores;
use crate::engine::{self, Model, tokens};

/// The fewest samples it is given, a tenth of a second. sherpa-onnx ends the
/// program over a sound too short for a single step of the model.
const FEWEST: usize = 1_600;

const NOT_LOADED: &str = "The speech model could not be loaded. One of its files may be damaged.";

const ENCODER: &str = "encoder.int8.onnx";
const DECODER: &str = "decoder.int8.onnx";
const JOINER: &str = "joiner.int8.onnx";
const TOKENS: &str = "tokens.txt";

pub struct Parakeet {
    recognizer: OfflineRecognizer,
    /// The words among its tokens.
    words: HashSet<String>,
}

impl Parakeet {
    /// Loads it from the files in `folder`.
    ///
    /// # Errors
    ///
    /// A sentence for the user when a file is missing or damaged.
    pub fn load(folder: &Path) -> Result<Self, String> {
        // sherpa-onnx is given names without a folder: on Windows it cannot
        // open every path.
        std::env::set_current_dir(folder)
            .map_err(|_| "The folder of the speech model is missing.".to_owned())?;
        for name in [ENCODER, DECODER, JOINER, TOKENS] {
            if !Path::new(name).is_file() {
                return Err(format!("The speech model’s file {name} is missing."));
            }
        }
        let words = std::fs::read_to_string(TOKENS)
            .ok()
            .and_then(|list| tokens::words(&list))
            .ok_or(NOT_LOADED)?;

        let mut config = OfflineRecognizerConfig::default();
        let model = &mut config.model_config;
        model.transducer.encoder = Some(ENCODER.into());
        model.transducer.decoder = Some(DECODER.into());
        model.transducer.joiner = Some(JOINER.into());
        model.tokens = Some(TOKENS.into());
        model.model_type = Some("nemo_transducer".into());
        let cores = cores::all();
        let allowed = std::thread::available_parallelism().map_or(1, usize::from);
        model.num_threads = engine::threads(cores, cores::fast().unwrap_or(cores), allowed) as i32;
        Ok(Self {
            recognizer: OfflineRecognizer::create(&config).ok_or(NOT_LOADED)?,
            words,
        })
    }
}

impl Model for Parakeet {
    fn hear(&mut self, sound: &[f32]) -> Option<String> {
        let stream = self.recognizer.create_stream();
        if sound.len() < FEWEST {
            let mut longer = sound.to_vec();
            longer.resize(FEWEST, 0.0);
            stream.accept_waveform(16_000, &longer);
        } else {
            stream.accept_waveform(16_000, sound);
        }
        self.recognizer.decode(&stream);
        Some(stream.get_result()?.text)
    }

    /// Its tokens know the most common words of every language, and Floti's list
    /// the English ones.
    fn common(&self, word: &str) -> bool {
        self.words.contains(word) || floti_speech_text::is_ordinary(word)
    }
}
