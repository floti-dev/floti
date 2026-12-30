//! Parakeet through sherpa-onnx.

use std::path::Path;

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig};

use crate::{Error, Speech};

pub struct Parakeet(OfflineRecognizer);

impl Parakeet {
    pub fn load(model: &Path, threads: usize) -> Result<Self, Error> {
        let file = |name: &str| Some(model.join(name).to_string_lossy().into_owned());
        let mut config = OfflineRecognizerConfig::default();
        let of_model = &mut config.model_config;
        of_model.transducer.encoder = file("encoder.int8.onnx");
        of_model.transducer.decoder = file("decoder.int8.onnx");
        of_model.transducer.joiner = file("joiner.int8.onnx");
        of_model.tokens = file("tokens.txt");
        of_model.model_type = Some("nemo_transducer".into());
        of_model.num_threads = i32::try_from(threads)?;
        OfflineRecognizer::create(&config).map(Self).ok_or_else(|| "the model could not be loaded".into())
    }
}

impl Speech for Parakeet {
    fn hear(&mut self, rate: u32, samples: &[f32]) -> Result<String, Error> {
        let stream = self.0.create_stream();
        stream.accept_waveform(i32::try_from(rate)?, samples);
        self.0.decode(&stream);
        let result = stream.get_result().ok_or("no text came")?;
        Ok(result.text.trim().to_owned())
    }
}
