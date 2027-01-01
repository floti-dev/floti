//! The speech engine: a program that has the dictation models in it. It writes
//! down what the Floti host sends it, and marks the words of a text. The
//! library beside it says how the two talk; [`engine`] is all of it but the
//! models.
//!
//! It is a program of its own, so the models' memory goes with it and a crash
//! takes nothing else along. It opens no connection, and what it prints on its
//! standard error never says what was said. It writes no file but for `pack`,
//! which lays the models out for this computer.

mod cpus;
mod engine;
mod models;
mod pages;
mod processor;
mod runtime;
mod speech;
mod tagger;

use std::ffi::OsString;
use std::path::PathBuf;

const USAGE: &str =
    "usage: floti-speech-engine <the folder of the model's files> [<the folder pack wrote>]
       floti-speech-engine pack <the folder of the model's files> <a folder to write>";

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // A panic's own message may quote the text it was at.
    std::panic::set_hook(Box::new(|panic| {
        if let Some(place) = panic.location() {
            eprintln!("floti-speech-engine: a panic at {place}");
        }
    }));
    let ended = match args.as_slice() {
        [pack, model, packed] if pack == "pack" => models::pack(model.as_ref(), packed.as_ref()),
        [model, packed @ ..] if model != "pack" && packed.len() <= 1 => {
            let (model, packed) = (PathBuf::from(model), packed.first().map(PathBuf::from));
            engine::run(std::io::stdin(), std::io::stdout(), move || {
                models::load(&model, packed.as_deref())
            })
            .map_err(|err| err.to_string())
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(why) = &ended {
        eprintln!("floti-speech-engine: {why}");
    }
    // Rust's own exit would first take the C++ side down under a thread that may
    // still be using it.
    // SAFETY: it takes any number and does not come back.
    unsafe { libc::_exit(i32::from(ended.is_err())) }
}
