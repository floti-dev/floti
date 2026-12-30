//! Writes down WAV files with a local speech model, and says what it cost.
//!
//! `speech-spike speech <model folder> [--threads N] [--runtime <library>] [--expect <json>] <wav>...`
//! `speech-spike cleanup <gguf> [--threads N] <text>`

use std::path::PathBuf;
use std::time::Instant;

use serde_json::{Map, Value, json};

type Error = Box<dyn std::error::Error>;

#[cfg(feature = "llama")]
mod llama;
mod memory;
#[cfg(feature = "onnx")]
mod onnx;
#[cfg(feature = "sherpa")]
mod sherpa;
mod wav;

/// A loaded speech model.
trait Speech {
    fn hear(&mut self, rate: u32, samples: &[f32]) -> Result<String, Error>;
}

struct Options {
    threads: usize,
    /// ONNX Runtime's library, where it is loaded and not linked.
    runtime: Option<PathBuf>,
    /// The texts each file may give, by the file's name without its ending.
    expect: Option<Map<String, Value>>,
    rest: Vec<String>,
}

fn options(mut given: impl Iterator<Item = String>) -> Result<Options, Error> {
    // One for each core of a processor with two threads a core, as in the trial.
    let threads = std::thread::available_parallelism()?.get().div_ceil(2);
    let mut options = Options { threads, runtime: None, expect: None, rest: Vec::new() };
    while let Some(word) = given.next() {
        let mut value = || given.next().ok_or(format!("{word} needs a value"));
        match word.as_str() {
            "--threads" => options.threads = value()?.parse()?,
            "--runtime" => options.runtime = Some(value()?.into()),
            "--expect" => {
                options.expect = Some(serde_json::from_str(&std::fs::read_to_string(value()?)?)?);
            }
            _ => options.rest.push(word),
        }
    }
    Ok(options)
}

fn main() -> Result<(), Error> {
    #[cfg(feature = "v8")]
    println!("{}", json!({ "v8": six_times_seven()? }));

    let mut given = std::env::args().skip(1);
    let what = given.next();
    let options = options(given)?;
    match what.as_deref() {
        Some("speech") => speech(&options),
        #[cfg(feature = "llama")]
        Some("cleanup") => llama::run(&options),
        _ => Err("speech or cleanup, and what it needs".into()),
    }
}

#[cfg(not(any(feature = "sherpa", feature = "onnx")))]
fn load(_: &std::path::Path, _: &Options) -> Result<Box<dyn Speech>, Error> {
    Err("built without a speech runtime".into())
}

#[cfg(feature = "onnx")]
fn load(model: &std::path::Path, options: &Options) -> Result<Box<dyn Speech>, Error> {
    let runtime = options.runtime.as_deref().ok_or("--runtime names ONNX Runtime's library")?;
    Ok(Box::new(onnx::Parakeet::load(runtime, model, options.threads)?))
}

#[cfg(all(feature = "sherpa", not(feature = "onnx")))]
fn load(model: &std::path::Path, options: &Options) -> Result<Box<dyn Speech>, Error> {
    Ok(Box::new(sherpa::Parakeet::load(model, options.threads)?))
}

fn speech(options: &Options) -> Result<(), Error> {
    let [model, files @ ..] = options.rest.as_slice() else {
        return Err("the model's folder comes first".into());
    };
    let started = Instant::now();
    let mut parakeet = load(model.as_ref(), options)?;
    println!(
        "{}",
        json!({ "load_ms": started.elapsed().as_millis(), "threads": options.threads, "peak_mb": memory::peak_mb() })
    );

    let mut different = 0;
    for file in files {
        let (rate, samples) = wav::read(file.as_ref())?;
        let name = PathBuf::from(file).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let mut times = Vec::new();
        let mut text = String::new();
        // The first makes the buffers for this length; the middle one of the rest counts.
        for round in 0..4 {
            let started = Instant::now();
            text = parakeet.hear(rate, &samples)?;
            if round > 0 {
                times.push(started.elapsed().as_millis());
            }
        }
        times.sort_unstable();
        let same = options.expect.as_ref().and_then(|all| all.get(&name)).map(|texts| texts.as_array().is_some_and(|texts| texts.contains(&json!(text))));
        different += usize::from(same == Some(false));
        println!(
            "{}",
            json!({ "file": name, "seconds": samples.len() as f64 / f64::from(rate), "ms": times[1],
                "peak_mb": memory::peak_mb(), "same": same, "text": text })
        );
    }
    if different > 0 {
        return Err(format!("{different} texts are not the expected ones").into());
    }
    Ok(())
}

/// Runs a script in V8, so that the linker keeps it.
#[cfg(feature = "v8")]
fn six_times_seven() -> Result<i64, Error> {
    use deno_core::{JsRuntime, RuntimeOptions, scope, v8};
    let mut runtime = JsRuntime::new(RuntimeOptions::default());
    let answer = runtime.execute_script("<spike>", "6 * 7")?;
    scope!(scope, &mut runtime);
    let answer = v8::Local::new(scope, answer);
    answer.integer_value(scope).ok_or_else(|| "V8 gave no number".into())
}
