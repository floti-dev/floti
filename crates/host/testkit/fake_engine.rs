//! `floti-fake-engine`: the speech engine the voice typing tests' host runs,
//! which speaks as `crates/speech-engine` says and has no model.
//!
//! It hears words where a real one hears sound: the text it answers is the
//! bytes it was sent, read as UTF-8. Of a sound that says `crash` it dies,
//! once it was all said. Where the `model` in its folder says `broken`, it
//! cannot load it.

use std::io::{BufReader, stdin, stdout};
use std::path::PathBuf;

use floti_speech_engine::{Form, FromEngine, ToEngine};

fn main() {
    let folder = PathBuf::from(std::env::args_os().nth(1).expect("the model's folder"));
    let say = |frame: FromEngine| frame.write(&mut stdout().lock()).expect("the host reads");
    let model = std::fs::read_to_string(folder.join("model")).expect("read the model");
    if model == "broken" {
        say(FromEngine::Failed("The model could not be read.".into()));
        return;
    }
    say(FromEngine::Loaded);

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
        }
    }
}
