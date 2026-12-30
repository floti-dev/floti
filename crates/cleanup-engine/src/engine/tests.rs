use std::io::{PipeReader, PipeWriter, pipe};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use super::*;

/// How long a test waits for what is sure to come.
const PATIENCE: Duration = Duration::from_secs(60);

/// Writes what it was asked, once it is told to go on.
struct Echo {
    begun: Sender<String>,
    go_on: Receiver<()>,
}

impl Model for Echo {
    fn keep(&mut self, begins: &str) {
        let _ = self.begun.send(begins.to_owned());
    }

    fn write(
        &mut self,
        request: &Request,
        is_stopped: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        let _ = self.begun.send(request.text.clone());
        // A test that lets it run on is gone from the other end.
        let _ = self.go_on.recv();
        assert!(request.text != "panic", "a model that panics");
        if is_stopped() {
            return Err(STOPPED.into());
        }
        Ok(format!(
            "{}{}{}",
            request.begins, request.text, request.ends
        ))
    }
}

struct Program {
    to: Option<Sender<Vec<u8>>>,
    written: Receiver<()>,
    from: Receiver<Option<FromEngine>>,
    ended: Receiver<io::Result<()>>,
    begun: Receiver<String>,
    go_on: Option<Sender<()>>,
}

impl Program {
    fn start(load: impl FnOnce() -> Result<(), String> + Send + 'static) -> Self {
        let (input, writes) = pipe().unwrap();
        let (reads, output) = pipe().unwrap();
        let (tell, begun) = channel();
        let (go_on, told) = channel();
        let model = move || {
            load().map(|()| Echo {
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

    fn send(&self, frame: &ToEngine) {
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

    fn ask(&self, id: u32, text: &str) {
        self.send(&ToEngine::Write(Request {
            id,
            begins: "<".into(),
            text: text.into(),
            ends: ">".into(),
            most: 10,
            stops: Vec::new(),
        }));
    }

    fn says(&self) -> Option<FromEngine> {
        self.from.recv_timeout(PATIENCE).unwrap()
    }

    fn ended(&self) -> io::Result<()> {
        self.ended.recv_timeout(PATIENCE).unwrap()
    }

    /// Waits until the model is at something, and says what.
    fn begins(&self) -> String {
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

fn text(id: u32, text: &str) -> Option<FromEngine> {
    Some(FromEngine::Text {
        id,
        text: text.into(),
    })
}

fn stopped(id: u32) -> Option<FromEngine> {
    Some(FromEngine::Failed {
        id,
        why: STOPPED.into(),
    })
}

#[test]
fn what_is_asked_while_it_loads_and_after_is_answered_in_its_order() {
    let (loaded, wait) = channel::<()>();
    let mut program = Program::start(move || {
        let _ = wait.recv();
        Ok(())
    });
    program.go_on = None;
    program.send(&ToEngine::Keep("<".into()));
    program.ask(1, "a");
    program.ask(2, "b");
    loaded.send(()).unwrap();
    assert_eq!(program.says(), Some(FromEngine::Loaded));
    assert_eq!(program.says(), text(1, "<a>"));
    assert_eq!(program.says(), text(2, "<b>"));
    program.ask(3, "c");
    assert_eq!(program.says(), text(3, "<c>"));
    assert_eq!([(); 4].map(|()| program.begins()), ["<", "a", "b", "c"]);
    program.to = None;
    program.ended().unwrap();
}

#[test]
fn a_stop_ends_the_writing_and_what_waits_before_it_and_nothing_after() {
    let mut program = Program::start(|| Ok(()));
    assert_eq!(program.says(), Some(FromEngine::Loaded));
    program.ask(1, "a");
    program.ask(2, "b");
    assert_eq!(program.begins(), "a");
    program.send(&ToEngine::Stop(2));
    // More than a pipe holds: once it is written, the stop has been read.
    let long = "c".repeat(200_000);
    program.ask(3, &long);
    program.go_on = None;
    assert_eq!(program.says(), stopped(1));
    assert_eq!(program.says(), stopped(2));
    assert_eq!(program.says(), text(3, &format!("<{long}>")));
    // The second was never begun.
    assert_eq!(program.begins(), long);
}

#[test]
fn a_model_that_cannot_be_loaded_is_told_and_ends_the_program() {
    let program = Program::start(|| Err("It is not there.".into()));
    let why = FromEngine::NotLoaded("It is not there.".into());
    assert_eq!(program.says(), Some(why));
    assert_eq!(program.says(), None);
    assert!(program.ended().is_err());
}

#[test]
fn the_end_of_the_input_ends_it_while_it_loads_and_while_it_writes() {
    let (_never, wait) = channel::<()>();
    let mut program = Program::start(move || {
        let _ = wait.recv();
        Ok(())
    });
    program.to = None;
    program.ended().unwrap();

    let mut program = Program::start(|| Ok(()));
    program.ask(1, "a");
    program.begins();
    program.to = None;
    program.ended().unwrap();
}

#[test]
fn a_panic_and_a_broken_frame_end_it() {
    let mut program = Program::start(|| Ok(()));
    program.go_on = None;
    program.ask(1, "panic");
    assert!(program.ended().is_err());

    let program = Program::start(|| Ok(()));
    program.write(vec![0; 5]);
    assert!(program.ended().is_err());
}
