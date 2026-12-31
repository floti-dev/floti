//! The hook's read of its standard input, which ends when the input does. An
//! input can stay open with nobody left to end it, as when another process
//! holds the writing end, so the read is given up once the process the hook
//! answers to has ended: the agent, or where none is named and running, what
//! started the hook ([`crate::platform::starter`]). It is given up after
//! [`LIMIT`] in any case. An input
//! given up on is no event, which the hook fails closed on.

use std::io::Read;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use crate::platform::starter::{Native, Starter as _};

/// The longest the input may take while the process watched runs, for the one case the OS reports no end for: an agent that lives and
/// never closes it. It is the time Claude Code gives a command hook by
/// default, so an agent still writing by then has stopped waiting for the
/// answer.
const LIMIT: Duration = Duration::from_secs(600);

/// Once the process watched has ended, how long what was written has to arrive: it may
/// have written the whole event and left, and the end of it still be on its
/// way through the pipe.
const DRAIN: Duration = Duration::from_secs(5);

/// What the threads reading and watching tell the one waiting.
enum Heard {
    Input(Vec<u8>),
    StarterEnded,
}

/// Why the input was given up on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
enum GivenUp {
    #[error("its input was still open after the process it answers to had ended")]
    StarterEnded,
    #[error("its input did not end")]
    NeverEnded,
}

/// The whole of standard input, or nothing when it could not be read to its
/// end: half an event is no event. `agent` is the agent's process, where its
/// environment names it. `stderr` is told of an input given up on.
pub(super) fn read(agent: Option<u32>, stderr: &mut dyn std::io::Write) -> Vec<u8> {
    let (heard, hearing) = mpsc::channel();
    // Looked up before any of the input is taken, so whoever wrote what the
    // hook has read is known by then.
    let wait = Native.watch(agent);
    if !spawn_reader(heard.clone()) {
        // Read here with nothing watching: a healthy agent's answer matters more.
        return read_to_end(std::io::stdin().lock());
    }
    // With no thread to watch on, the limit still holds.
    let _ = std::thread::Builder::new().spawn(move || {
        if wait() {
            let _ = heard.send(Heard::StarterEnded);
        }
    });
    await_input(&hearing, LIMIT, DRAIN).unwrap_or_else(|why| {
        // A panic here would be no answer.
        let _ = writeln!(stderr, "floti hook: {why}");
        Vec::new()
    })
}

fn spawn_reader(heard: Sender<Heard>) -> bool {
    std::thread::Builder::new()
        .spawn(move || {
            let _ = heard.send(Heard::Input(read_to_end(std::io::stdin().lock())));
        })
        .is_ok()
}

fn read_to_end(mut input: impl Read) -> Vec<u8> {
    let mut bytes = Vec::new();
    if input.read_to_end(&mut bytes).is_err() {
        bytes.clear();
    }
    bytes
}

/// The input `hearing` brings within `limit`, or within `drain` of word that
/// the process watched has ended.
fn await_input(
    hearing: &Receiver<Heard>,
    limit: Duration,
    drain: Duration,
) -> Result<Vec<u8>, GivenUp> {
    match hearing.recv_timeout(limit) {
        Ok(Heard::Input(input)) => Ok(input),
        Ok(Heard::StarterEnded) => match hearing.recv_timeout(drain) {
            Ok(Heard::Input(input)) => Ok(input),
            _ => Err(GivenUp::StarterEnded),
        },
        Err(_) => Err(GivenUp::NeverEnded),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(all: impl IntoIterator<Item = Heard>) -> (Sender<Heard>, Receiver<Heard>) {
        let (sender, hearing) = mpsc::channel();
        for one in all {
            sender.send(one).unwrap();
        }
        (sender, hearing)
    }

    // A wait of no time takes what is already there and nothing else.
    fn await_now(hearing: &Receiver<Heard>) -> Result<Vec<u8>, GivenUp> {
        await_input(hearing, Duration::ZERO, Duration::ZERO)
    }

    #[test]
    fn an_input_that_ended_is_given_whether_or_not_its_starter_has() {
        let (_open, hearing) = heard([Heard::Input(b"event".to_vec())]);
        assert_eq!(await_now(&hearing), Ok(b"event".to_vec()));

        let (_open, hearing) = heard([Heard::StarterEnded, Heard::Input(b"event".to_vec())]);
        assert_eq!(await_now(&hearing), Ok(b"event".to_vec()));
    }

    #[test]
    fn an_input_still_open_is_given_up_after_its_starter_or_the_limit() {
        let (_open, hearing) = heard([Heard::StarterEnded]);
        assert_eq!(await_now(&hearing), Err(GivenUp::StarterEnded));

        let (_open, hearing) = heard([]);
        assert_eq!(await_now(&hearing), Err(GivenUp::NeverEnded));
    }
}
