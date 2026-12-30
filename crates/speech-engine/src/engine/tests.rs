use std::io::{PipeReader, PipeWriter, pipe};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use floti_speech_engine::Encoding;

use super::*;

/// How long a test waits for what is sure to come.
const PATIENCE: Duration = Duration::from_secs(60);

/// Hears nothing but how long a sound is and its first sample, and only when
/// it is told to go on.
struct Counts {
    begun: Sender<usize>,
    go_on: Receiver<()>,
}

impl Model for Counts {
    fn hear(&mut self, sound: &[f32]) -> Option<String> {
        let _ = self.begun.send(sound.len());
        // A test that lets it run on is gone from the other end.
        let _ = self.go_on.recv();
        let first = (sound[0] * 32_768.0).round();
        assert!(first != 666.0, "a model that panics");
        (first != 999.0).then(|| format!("{} from {first}.", sound.len()))
    }
}

struct Program {
    to: Option<Sender<Vec<u8>>>,
    written: Receiver<()>,
    from: Receiver<Option<FromEngine>>,
    ended: Receiver<io::Result<()>>,
    begun: Receiver<usize>,
    go_on: Option<Sender<()>>,
}

impl Program {
    fn start(load: impl FnOnce() -> Result<(), String> + Send + 'static) -> Self {
        let (input, writes) = pipe().unwrap();
        let (reads, output) = pipe().unwrap();
        let (tell, begun) = channel();
        let (go_on, told) = channel();
        let model = move || {
            load().map(|()| Counts {
                begun: tell,
                go_on: told,
            })
        };
        let (tell_end, ended) = channel();
        std::thread::spawn(move || tell_end.send(run(input, output, model)));
        let (to, written) = writer(writes);
        Self {
            to: Some(to),
            written,
            from: reader(reads),
            ended,
            begun,
            go_on: Some(go_on),
        }
    }

    /// One that is loaded, and hears without being told to.
    fn ready() -> Self {
        let mut program = Self::start(|| Ok(()));
        program.go_on = None;
        assert_eq!(program.says(), Some(FromEngine::Loaded));
        program
    }

    fn send(&mut self, frame: ToEngine) {
        let mut bytes = Vec::new();
        frame.write(&mut bytes).unwrap();
        self.write(bytes);
    }

    /// Comes back once it is written, or the program has ended.
    fn write(&self, bytes: Vec<u8>) {
        let _ = self.to.as_ref().unwrap().send(bytes);
        let written = self.written.recv_timeout(PATIENCE);
        assert_ne!(written, Err(RecvTimeoutError::Timeout));
    }

    fn sound(&mut self, samples: usize, sample: i16) {
        for part in vec![sample; samples].chunks(100_000) {
            let bytes = part.iter().flat_map(|sample| sample.to_le_bytes());
            self.send(ToEngine::Sound(bytes.collect()));
        }
    }

    fn says(&mut self) -> Option<FromEngine> {
        self.from.recv_timeout(PATIENCE).unwrap()
    }

    fn text(&mut self) -> String {
        match self.says() {
            Some(FromEngine::Text(text)) => text,
            other => panic!("no text but {other:?}"),
        }
    }

    fn end(mut self) -> io::Result<()> {
        self.to = None;
        self.ended()
    }

    fn ended(&self) -> io::Result<()> {
        self.ended.recv_timeout(PATIENCE).unwrap()
    }

    /// Waits until the model is at a piece, and says how long that is.
    fn begins(&self) -> usize {
        self.begun.recv_timeout(PATIENCE).unwrap()
    }
}

/// Writes in a thread of its own, so a program that reads nothing holds no
/// test up. One that has ended is written to no more.
fn writer(mut pipe: PipeWriter) -> (Sender<Vec<u8>>, Receiver<()>) {
    let (to, frames) = channel::<Vec<u8>>();
    let (tell, written) = channel();
    std::thread::spawn(move || {
        for frame in frames {
            if pipe.write_all(&frame).is_err() || tell.send(()).is_err() {
                return;
            }
        }
    });
    (to, written)
}

fn reader(mut pipe: PipeReader) -> Receiver<Option<FromEngine>> {
    let (tell, from) = channel();
    std::thread::spawn(move || {
        while let Ok(frame) = FromEngine::read(&mut pipe) {
            let last = frame.is_none();
            if tell.send(frame).is_err() || last {
                return;
            }
        }
    });
    from
}

#[test]
fn a_text_is_answered_and_then_the_next() {
    let mut program = Program::ready();
    for first in [1_000, 2_000] {
        program.send(ToEngine::Begin(Form::SPEECH));
        program.sound(3, first);
        program.sound(2, first);
        program.send(ToEngine::Finish);
        assert_eq!(program.text(), format!("5 from {first}."));
    }
    program.end().unwrap();
}

#[test]
fn a_sound_may_be_cut_inside_a_sample() {
    let mut program = Program::ready();
    program.send(ToEngine::Begin(Form::SPEECH));
    let bytes = [1_000_i16.to_le_bytes(), 1_001_i16.to_le_bytes()].concat();
    for part in [&bytes[..1], &[], &bytes[1..2], &bytes[2..3], &bytes[3..]] {
        program.send(ToEngine::Sound(part.to_vec()));
    }
    // Half a sample at the end is none.
    program.send(ToEngine::Sound(vec![9]));
    program.send(ToEngine::Finish);
    assert_eq!(program.text(), "2 from 1000.");
}

#[test]
fn what_comes_while_the_model_loads_is_heard_once_it_is_there() {
    let (loaded, wait) = channel::<()>();
    let mut program = Program::start(move || {
        let _ = wait.recv();
        Ok(())
    });
    program.go_on = None;
    program.send(ToEngine::Begin(Form::SPEECH));
    program.sound(4, 1_000);
    program.send(ToEngine::Finish);
    loaded.send(()).unwrap();
    assert_eq!(program.says(), Some(FromEngine::Loaded));
    assert_eq!(program.text(), "4 from 1000.");
}

#[test]
fn a_long_sound_is_heard_in_pieces_while_more_comes_in() {
    let mut program = Program::start(|| Ok(()));
    assert_eq!(program.says(), Some(FromEngine::Loaded));
    program.send(ToEngine::Begin(Form::SPEECH));
    program.sound(sound::PIECE + 1, 1_000);
    let first = program.begins();
    assert!(first <= sound::PIECE);
    // The user talks on while that is written down.
    program.sound(5, 1_000);
    program.send(ToEngine::Finish);
    program.go_on = None;
    let rest = sound::PIECE + 6 - first;
    assert_eq!(
        program.text(),
        format!("{first} from 1000. {rest} from 1000.")
    );
}

#[test]
fn a_cancelled_text_is_dropped_and_never_answered() {
    let mut program = Program::start(|| Ok(()));
    assert_eq!(program.says(), Some(FromEngine::Loaded));
    program.send(ToEngine::Begin(Form::SPEECH));
    program.sound(3 * sound::PIECE, 1_000);
    program.begins();
    program.send(ToEngine::Cancel);
    program.send(ToEngine::Begin(Form::SPEECH));
    // More than a pipe holds: once it is written, the cancel has been read.
    program.sound(100_000, 2_000);
    program.send(ToEngine::Finish);
    program.go_on = None;
    assert_eq!(program.text(), "100000 from 2000.");
    // None of the two pieces that waited was heard.
    assert_eq!(program.begun.try_iter().collect::<Vec<_>>(), [100_000]);
}

#[test]
fn a_text_with_no_sound_or_a_silent_one_is_empty() {
    let mut program = Program::ready();
    for samples in [0, 16_000] {
        program.send(ToEngine::Begin(Form::SPEECH));
        program.sound(samples, 0);
        program.send(ToEngine::Finish);
        assert_eq!(program.text(), "");
    }
}

#[test]
fn another_form_and_a_piece_the_model_fails_at_lose_their_text_only() {
    let mut program = Program::ready();
    let stereo = Form {
        channels: 2,
        ..Form::SPEECH
    };
    let fast = Form {
        encoding: Encoding::Pcm16,
        rate: 48_000,
        channels: 1,
    };
    for (form, sample, why) in [
        (stereo, 1_000, WRONG_FORM),
        (fast, 1_000, WRONG_FORM),
        (Form::SPEECH, 999, NOT_HEARD),
    ] {
        program.send(ToEngine::Begin(form));
        program.sound(sound::PIECE + 10, sample);
        program.send(ToEngine::Finish);
        assert_eq!(program.says(), Some(FromEngine::Failed(why.into())));
    }
    program.send(ToEngine::Begin(Form::SPEECH));
    program.sound(3, 1_000);
    program.send(ToEngine::Finish);
    assert_eq!(program.text(), "3 from 1000.");
}

#[test]
fn a_model_that_cannot_be_loaded_is_told_and_ends_the_program() {
    let mut program = Program::start(|| Err("It is not there.".into()));
    assert_eq!(
        program.says(),
        Some(FromEngine::Failed("It is not there.".into()))
    );
    assert_eq!(program.says(), None);
    assert!(program.ended().is_err());
}

#[test]
fn the_end_of_the_input_ends_it_while_it_loads_and_while_it_hears() {
    let (_never, wait) = channel::<()>();
    Program::start(move || {
        let _ = wait.recv();
        Ok(())
    })
    .end()
    .unwrap();

    let mut program = Program::start(|| Ok(()));
    program.send(ToEngine::Begin(Form::SPEECH));
    program.sound(3, 1_000);
    program.send(ToEngine::Finish);
    program.begins();
    program.end().unwrap();
}

#[test]
fn a_panic_a_broken_frame_and_one_out_of_its_order_end_it() {
    let mut program = Program::ready();
    program.send(ToEngine::Begin(Form::SPEECH));
    program.sound(3, 666);
    program.send(ToEngine::Finish);
    assert!(program.ended().is_err());

    let program = Program::ready();
    program.write(vec![0; 5]);
    assert!(program.ended().is_err());

    for frames in [
        vec![ToEngine::Finish],
        vec![ToEngine::Begin(Form::SPEECH), ToEngine::Begin(Form::SPEECH)],
    ] {
        let mut program = Program::ready();
        for frame in frames {
            program.send(frame);
        }
        assert!(program.ended().is_err());
    }
}

#[test]
fn a_model_gets_a_thread_for_each_fast_core_and_eight_at_most() {
    assert_eq!(threads(6, 6, 12), 6);
    assert_eq!(threads(16, 16, 32), 8);
    assert_eq!(threads(8, 4, 8), 4);
    // Too few fast ones, and too few of any.
    assert_eq!(threads(10, 2, 12), 4);
    assert_eq!(threads(2, 2, 4), 2);
    // A container that may use less than the computer has.
    assert_eq!(threads(16, 16, 2), 2);
    assert_eq!(threads(0, 0, 0), 1);
}
