//! Gemma through llama.cpp: one text cleaned up, the most likely token each time.

use std::num::NonZeroU32;
use std::time::Instant;

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use serde_json::json;

use crate::{Error, Options, memory};

const TASK: &str = "Write what the speaker meant to say. Apply corrections, drop fillers. Answer with the text alone.";
const LONGEST: usize = 256;

pub fn run(options: &Options) -> Result<(), Error> {
    let [model, text] = options.rest.as_slice() else {
        return Err("a model and a text".into());
    };
    let started = Instant::now();
    let mut backend = LlamaBackend::init()?;
    backend.void_logs();
    let model = LlamaModel::load_from_file(&backend, model, &LlamaModelParams::default().with_n_gpu_layers(0))?;
    let threads = i32::try_from(options.threads)?;
    let params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(2048))
        .with_n_threads(threads)
        .with_n_threads_batch(threads);
    let mut context = model.new_context(&backend, params)?;
    let load_ms = started.elapsed().as_millis();

    let started = Instant::now();
    let talk = format!("<|turn>system\n{TASK}<turn|>\n<|turn>user\n{text}<turn|>\n<|turn>model\n");
    let vocabulary = model.vocab();
    let tokens = vocabulary.tokenize(talk.as_bytes(), true, true);
    let mut batch = LlamaBatch::new(tokens.len().max(1), 1);
    batch.add_sequence(&tokens, 0, false)?;
    context.decode(&mut batch)?;
    let read_ms = started.elapsed().as_millis();

    let started = Instant::now();
    let mut bytes = Vec::new();
    let mut written = 0;
    while written < LONGEST {
        let logits = context.get_logits_ith(batch.n_tokens() - 1);
        let best = (0..logits.len()).fold(0, |best, at| if logits[at] > logits[best] { at } else { best });
        let token = llama_cpp_2::token::LlamaToken::new(i32::try_from(best)?);
        if vocabulary.is_eog(token) {
            break;
        }
        bytes.extend(vocabulary.token_to_piece(token, false, None));
        batch.clear();
        batch.add(token, i32::try_from(tokens.len() + written)?, &[0], true)?;
        context.decode(&mut batch)?;
        written += 1;
    }
    println!(
        "{}",
        json!({ "load_ms": load_ms, "read_tokens": tokens.len(), "read_ms": read_ms, "written_tokens": written,
            "write_ms": started.elapsed().as_millis(), "threads": options.threads, "peak_mb": memory::peak_mb(),
            "text": String::from_utf8_lossy(&bytes) })
    );
    Ok(())
}
