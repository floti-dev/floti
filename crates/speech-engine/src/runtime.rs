//! ONNX Runtime, which runs the models: how each is loaded, and what it is told.

use std::path::Path;
use std::sync::Arc;

use ort::environment::Environment;
use ort::session::builder::SessionBuilder;
use ort::session::{RunOptions, Session};

/// The runtime as it was built, which weights laid out for it depend on.
pub fn version() -> String {
    // SAFETY: the library is linked in, and both give a text that is never freed.
    let version = unsafe {
        let base = &*ort::sys::OrtGetApiBase();
        std::ffi::CStr::from_ptr((base.GetVersionString)())
    };
    format!("{} ({})", version.to_string_lossy(), ort::info())
}

pub struct Runtime(Environment);

/// How a model is run.
#[derive(Clone, Copy)]
pub enum For {
    /// A large one whose sounds differ in length, and with that what it works with.
    Speech,
    Tagger,
}

impl Runtime {
    /// The only one there can be. It says nothing about the models on the
    /// standard error, nor to Windows.
    pub fn new() -> ort::Result<Self> {
        ort::init()
            .with_telemetry(false)
            .with_logger(Arc::new(|_, _: &str, _: &str, _: &str, _: &str| {}))
            .build()
            .map(Self)
    }

    fn builder(&self, threads: usize) -> ort::Result<SessionBuilder> {
        // Waiting threads that spin would take a core each between two sounds.
        Ok(Session::builder(&self.0)?
            .with_intra_threads(threads)?
            .with_inter_threads(1)?
            .with_intra_op_spinning(false)?)
    }

    /// Loads the graph in `file`, whose weights may be in a file beside it.
    pub fn load(&self, file: &Path, threads: usize, what: For) -> ort::Result<Session> {
        self.builder(threads)?
            .with_memory_pattern(matches!(what, For::Tagger))?
            .commit_from_file(file)
    }

    /// Writes the graph in `file` to `target` as it is run on this processor,
    /// its weights beside it in `weights`, laid out as they are multiplied.
    pub fn lay_out(&self, file: &Path, target: &Path, weights: &str) -> ort::Result<()> {
        // Smaller ones stay in the graph.
        const LEAST: &str = "1024";
        self.builder(floti_speech_engine::cores::threads())?
            .with_optimized_model_path(target)?
            .with_config_entry("session.save_external_prepacked_constant_initializers", "1")?
            .with_config_entry(
                "session.optimized_model_external_initializers_file_name",
                weights,
            )?
            .with_config_entry(
                "session.optimized_model_external_initializers_min_size_in_bytes",
                LEAST,
            )?
            .commit_from_file(file)
            .map(drop)
    }
}

/// For a run that gives back the memory it worked in.
pub fn run_and_give_back() -> ort::Result<RunOptions> {
    let mut options = RunOptions::new()?;
    options.set("memory.enable_memory_arena_shrinkage", "cpu:0")?;
    Ok(options)
}

#[cfg(test)]
mod tests;
