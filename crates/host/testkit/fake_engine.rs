//! `floti-fake-engine`: the speech engine the voice typing tests' host runs,
//! which has no model. It speaks as `crates/speech-engine` says.
//!
//! It hears words where a real one hears sound: the text it answers is the
//! bytes it was sent, read as UTF-8. Of a sound that says `crash` it dies,
//! once it was all said. Where the `model` in its folder says `broken`, it
//! cannot load it.
//!
//! It marks each "basically" as a filler, but in a text that says `unmarked`,
//! for which it has no tags. Run as `pack` it writes the folder it is given,
//! with a file `packed` in it.

use std::ffi::OsString;
use std::io::{BufReader, stdin, stdout};
use std::path::Path;

use floti_speech_cleanup::{Kind, Tag};
use floti_speech_engine::{Form, FromEngine, ToEngine};

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [pack, model, packed] if pack == "pack" => {
            read_model(model.as_ref());
            std::fs::create_dir(packed).expect("make the folder");
            std::fs::write(Path::new(packed).join("packed"), "").expect("write into it");
        }
        [model] | [model, _] => run(model.as_ref()),
        _ => panic!("the folder of the model, and where it is laid out"),
    }
}

fn read_model(folder: &Path) -> String {
    std::fs::read_to_string(folder.join("model")).expect("read the model")
}

fn run(folder: &Path) {
    let say = |frame: FromEngine| frame.write(&mut stdout().lock()).expect("the host reads");
    if read_model(folder) == "broken" {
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
            ToEngine::Mark(text) => say(FromEngine::Tags(tags(&text))),
        }
    }
}

fn tags(text: &str) -> Option<Vec<Tag>> {
    let tag = |word: &str| match word.trim_end_matches(',') {
        "basically" => Tag {
            kind: Kind::Filler,
            sure: 1.0,
            ..Tag::default()
        },
        _ => Tag::default(),
    };
    let is_marked = !text.contains("unmarked");
    is_marked.then(|| text.split_whitespace().map(tag).collect())
}
