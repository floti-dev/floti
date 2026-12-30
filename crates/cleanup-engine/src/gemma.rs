//! Gemma, through llama.cpp, on the processor. It takes the most likely token
//! each time.

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use floti_cleanup_engine::{MOST_KEPT, Request};
use floti_speech_engine::cores;
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::token::LlamaToken;
use llama_cpp_2::vocab::LlamaVocab;

use crate::engine::read::Read;
use crate::engine::{Model, STOPPED, draft};

/// How many tokens a beginning has at the most.
const MOST_BEGINNING: usize = 2560;
/// And what follows it, with what is written: some eight minutes of speech.
const MOST_WRITING: usize = 5120;
/// How many tokens it has in mind.
const ROOM: usize = MOST_KEPT * MOST_BEGINNING + MOST_WRITING;
/// How many it reads at once.
const AT_ONCE: usize = 512;
/// The sequence a prompt is gone on with. Those above it are the beginnings.
const WRITING: i32 = 0;

const DAMAGED: &str = "The language model could not be loaded. Its file may be damaged.";
const TOO_LONG: &str = "the prompt is too long";
const NO_END: &str = "it came to no end";
const BROKE_OFF: &str = "llama.cpp could not go on";

pub struct Gemma {
    context: LlamaContext<'static>,
    vocabulary: LlamaVocab<'static>,
    batch: LlamaBatch<'static>,
    /// The beginnings it has read, the one used last at the end.
    kept: Vec<Kept>,
    /// Those it has read at any time, on the disk.
    read: Option<Read>,
}

struct Kept {
    begins: String,
    sequence: i32,
    length: usize,
}

impl Gemma {
    pub fn load(file: &Path, read: Option<PathBuf>) -> Result<Self, String> {
        if !file.is_file() {
            return Err("The language model is not there.".into());
        }
        let damaged = |_| DAMAGED.to_owned();
        let mut backend = LlamaBackend::init().map_err(damaged)?;
        // Its log would be all there is on the standard error.
        backend.void_logs();
        // They last as long as the program does.
        let backend: &'static LlamaBackend = Box::leak(Box::new(backend));
        // Read into memory, not mapped: the weights are laid out anew for the
        // processor, and would be there twice.
        let how = LlamaModelParams::default()
            .with_n_gpu_layers(0)
            .with_use_mmap(false);
        let model = LlamaModel::load_from_file(backend, file, &how).map_err(|_| DAMAGED)?;
        let model: &'static LlamaModel = Box::leak(Box::new(model));
        let threads = cores::threads() as i32;
        let how = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(ROOM as u32))
            .with_n_batch(AT_ONCE as u32)
            .with_n_ubatch(AT_ONCE as u32)
            .with_n_threads(threads)
            .with_n_threads_batch(threads)
            // Sequences share what they have in common, and the room.
            .with_n_seq_max(1 + MOST_KEPT as u32)
            .with_kv_unified(true)
            .with_flash_attention_policy(llama_cpp_sys_2::LLAMA_FLASH_ATTN_TYPE_DISABLED);
        Ok(Self {
            context: model.new_context(backend, how).map_err(|_| DAMAGED)?,
            vocabulary: model.vocab(),
            batch: LlamaBatch::new(AT_ONCE, 1),
            kept: Vec::new(),
            read: read.map(Read::new),
        })
    }

    /// Reads `tokens` into `sequence`, whose next place is `place`. The model
    /// then says what follows the last one, or, with `every`, each of them.
    fn read(
        &mut self,
        sequence: i32,
        place: usize,
        tokens: &[LlamaToken],
        every: bool,
        is_stopped: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let mut place = place as i32;
        for part in tokens.chunks(AT_ONCE) {
            if is_stopped() {
                return Err(STOPPED.into());
            }
            self.batch.clear();
            for (at, token) in part.iter().enumerate() {
                let says = every || at + 1 == part.len();
                self.batch
                    .add(*token, place, &[sequence], says)
                    .map_err(|_| BROKE_OFF)?;
                place += 1;
            }
            self.context
                .decode(&mut self.batch)
                .map_err(|_| BROKE_OFF)?;
        }
        Ok(())
    }

    /// Forgets `sequence` from `place` on.
    fn forget(&mut self, sequence: i32, place: usize) -> Result<(), String> {
        let place = Some(place as u32);
        let forgotten = self.context.kv_cache_seq_rm(sequence, place, None);
        forgotten.map_err(|_| BROKE_OFF.into())
    }

    /// Whether `sequence` is now the beginning, as it was read before.
    fn is_on_disk(&mut self, sequence: i32, begins: &str, tokens: &[LlamaToken]) -> bool {
        let Some(read) = &self.read else {
            return false;
        };
        let file = read.file(begins);
        file.is_file()
            && self
                .context
                .state_seq_load_file(file, sequence, MOST_BEGINNING)
                .is_ok_and(|(found, _)| found == tokens)
    }

    /// Saves reading it the next time. A disk that takes nothing costs only that.
    fn put_on_disk(&self, sequence: i32, begins: &str, tokens: &[LlamaToken]) {
        if let Some(read) = &self.read {
            let kept = self.kept.iter().map(|kept| kept.begins.as_str());
            read.keep(begins, kept, |file| {
                self.context
                    .state_seq_save_file(file, sequence, tokens)
                    .is_ok()
            });
        }
    }

    /// Has a beginning at hand, read before or now, as the last of `kept`.
    fn begin(&mut self, begins: &str, is_stopped: &dyn Fn() -> bool) -> Result<(), String> {
        if let Some(at) = self.kept.iter().position(|kept| kept.begins == begins) {
            let kept = self.kept.remove(at);
            self.kept.push(kept);
            return Ok(());
        }
        let tokens = self.vocabulary.tokenize(begins.as_bytes(), true, true);
        if tokens.is_empty() || tokens.len() > MOST_BEGINNING {
            return Err(TOO_LONG.into());
        }
        let sequence = if self.kept.len() == MOST_KEPT {
            self.kept.remove(0).sequence
        } else {
            1 + self.kept.len() as i32
        };
        self.forget(sequence, 0)?;
        let read = if self.is_on_disk(sequence, begins, &tokens) {
            Ok(())
        } else {
            self.forget(sequence, 0)?;
            self.read(sequence, 0, &tokens, false, is_stopped)
        };
        if read.is_ok() {
            self.put_on_disk(sequence, begins, &tokens);
        }
        // One read in part is no beginning, but its sequence is taken again.
        self.kept.push(Kept {
            begins: if read.is_ok() {
                begins.to_owned()
            } else {
                String::new()
            },
            sequence,
            length: tokens.len(),
        });
        read
    }

    /// The most likely token after the one at `at` of what was last read.
    fn likeliest(&self, at: usize) -> LlamaToken {
        let logits = self.context.get_logits_ith(at as i32);
        let mut best = 0;
        for (at, logit) in logits.iter().enumerate() {
            if *logit > logits[best] {
                best = at;
            }
        }
        LlamaToken::new(best as i32)
    }
}

impl Model for Gemma {
    fn keep(&mut self, begins: &str) {
        let _ = self.begin(begins, &|| false);
    }

    fn write(
        &mut self,
        request: &Request,
        is_stopped: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        self.begin(&request.begins, is_stopped)?;
        let (sequence, begun) = match self.kept.last() {
            Some(kept) => (kept.sequence, kept.length),
            None => return Err(BROKE_OFF.into()),
        };
        let source = self
            .vocabulary
            .tokenize(request.text.as_bytes(), false, false);
        let ends = self
            .vocabulary
            .tokenize(request.ends.as_bytes(), false, true);
        let most = request.most as usize;
        let prompt = [source.as_slice(), &ends].concat();
        if prompt.is_empty() || prompt.len() + most + draft::MOST > MOST_WRITING {
            return Err(TOO_LONG.into());
        }
        self.forget(WRITING, 0)?;
        self.context
            .copy_kv_cache_seq(sequence, WRITING, None, None)
            .map_err(|_| BROKE_OFF)?;
        self.read(WRITING, begun, &prompt, false, is_stopped)?;
        let mut place = begun + prompt.len();
        // Where the model says what follows the last token read.
        let mut last = (prompt.len() - 1) % AT_ONCE;

        let mut draft = draft::Draft::new(&source);
        let mut guess: &[LlamaToken] = &[];
        let mut text = Vec::new();
        let mut written = 0;
        loop {
            // Go along the guess as long as the model writes the same.
            let mut right = 0;
            let token = loop {
                let token = self.likeliest(last + right);
                if self.vocabulary.is_eog(token) {
                    return Ok(whole(text));
                }
                written += 1;
                if written > most {
                    return Err(NO_END.into());
                }
                draft.wrote(token);
                text.extend(self.vocabulary.token_to_piece(token, false, None));
                if let Some(end) = request
                    .stops
                    .iter()
                    .filter_map(|stop| find(&text, stop))
                    .min()
                {
                    text.truncate(end);
                    return Ok(whole(text));
                }
                if guess.get(right) != Some(&token) {
                    break token;
                }
                right += 1;
            };
            if right < guess.len() {
                place -= guess.len() - right;
                self.forget(WRITING, place)?;
            }
            guess = draft.next(right == guess.len());
            let next = [&[token], guess].concat();
            self.read(WRITING, place, &next, true, is_stopped)?;
            place += next.len();
            last = 0;
        }
    }
}

/// Where `stop` is in `text`.
fn find(text: &[u8], stop: &str) -> Option<usize> {
    if stop.is_empty() {
        return None;
    }
    text.windows(stop.len())
        .position(|part| part == stop.as_bytes())
}

/// A letter it left half written is none.
fn whole(text: Vec<u8>) -> String {
    String::from_utf8_lossy(&text)
        .trim_end_matches(char::REPLACEMENT_CHARACTER)
        .to_owned()
}
