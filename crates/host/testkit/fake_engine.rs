//! `floti-fake-engine`: both engines the voice typing tests' host runs, which
//! have no model. Given a folder it speaks as `crates/speech-engine` says, and
//! given a file as `crates/cleanup-engine` does.
//!
//! It hears words where a real one hears sound: the text it answers is the
//! bytes it was sent, read as UTF-8. Of a sound that says `crash` it dies,
//! once it was all said. Where the `model` in its folder says `broken`, it
//! cannot load it.
//!
//! The cleanup's writes the text it is asked about without "basically".

use std::io::{BufReader, stdin, stdout};
use std::path::{Path, PathBuf};

use floti_cleanup_engine as cleanup;
use floti_speech_engine::{Form, FromEngine, ToEngine};

fn main() {
    let folder = PathBuf::from(std::env::args_os().nth(1).expect("where the model is"));
    if folder.is_file() {
        return clean_up(&folder);
    }
    let say = |frame: FromEngine| frame.write(&mut stdout().lock()).expect("the host reads");
    let model = std::fs::read_to_string(folder.join("model")).expect("read the model");
    if model == "broken" {
        say(FromEngine::Failed("The model could not be read.".into()));
        return;
    }
    say(FromEngine::Loaded("0.2.0".into()));

    let mut input = BufReader::new(stdin().lock());
    let mut sound = Vec::new();
    while let Some(frame) = ToEngine::read(&mut input).expect("the host's frames") {
        match frame {
            ToEngine::Begin(form) => {
                assert_eq!(form, Form::SPEECH);
                sound.clear();
            }
            ToEngine::Sound(piece) => sound.extend(piece),
            ToEngine::Finish if sound == b"crash" => std::process::exit(3),
            ToEngine::Finish => {
                let text = String::from_utf8(std::mem::take(&mut sound));
                say(FromEngine::Text(text.expect("words for a sound")));
            }
            ToEngine::Cancel => sound.clear(),
            ToEngine::Mark(_) => say(FromEngine::Tags(None)),
        }
    }
}

fn clean_up(model: &Path) {
    let say =
        |frame: cleanup::FromEngine| frame.write(&mut stdout().lock()).expect("the host reads");
    let model = std::fs::read_to_string(model).expect("read the model");
    if model == "broken" {
        say(cleanup::FromEngine::NotLoaded(
            "The model could not be read.".into(),
        ));
        return;
    }
    say(cleanup::FromEngine::Loaded);
    let mut input = BufReader::new(stdin().lock());
    while let Some(frame) = cleanup::ToEngine::read(&mut input).expect("the host's frames") {
        if let cleanup::ToEngine::Write(asked) = frame {
            let text = asked.text.replace("basically ", "");
            say(cleanup::FromEngine::Text { id: asked.id, text });
        }
    }
}
