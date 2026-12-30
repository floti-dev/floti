//! The cleanup engine: a program that has a language model in it and goes on
//! with the prompts the Floti host sends it. The library beside it says how the
//! two talk; [`engine`] is all of it but the model.
//!
//! It is a program of its own, so the model's memory goes with it and a crash
//! takes nothing else along. It opens no connection, and writes no file but the
//! beginnings of prompts it has read, where it is given a folder for them. What
//! it prints on its standard error never says what was in a prompt.

mod engine;
mod gemma;

use std::path::{Path, PathBuf};

use gemma::Gemma;

/// What else would be asked of `libgcc_s`, which a computer may lack.
#[cfg(target_os = "linux")]
#[link(name = "gcc_eh", kind = "static", modifiers = "+whole-archive")]
unsafe extern "C" {}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let (Some(model), folder, None) = (args.next(), args.next(), args.next()) else {
        eprintln!("usage: floti-cleanup-engine <the model's file> [<a folder for what it read>]");
        std::process::exit(2);
    };
    // A panic's own message may quote the text it was at.
    std::panic::set_hook(Box::new(|panic| {
        if let Some(place) = panic.location() {
            eprintln!("floti-cleanup-engine: a panic at {place}");
        }
    }));
    let ended = engine::run(std::io::stdin(), std::io::stdout(), move || {
        Gemma::load(Path::new(&model), folder.map(PathBuf::from))
    });
    if let Err(why) = &ended {
        eprintln!("floti-cleanup-engine: {why}");
    }
    // Rust's own exit would first take the C++ side down under a thread that may
    // still be using it.
    // SAFETY: it takes any number and does not come back.
    unsafe { libc::_exit(i32::from(ended.is_err())) }
}
