//! Cleans up texts with the real model and says what came out, to be read.
//!
//!   cargo run --release -p floti-speech-cleanup --example measure -- \
//!     <the cleanup engine> <the model's file> [--least <right ones>] [--record <file>] [--read <folder>] <texts.json>...
//!
//! Each list has texts with `kind`, `said` and the answers that are `right`. One
//! that comes out as a listed answer counts, whatever its signs and capitals.
//! Of every other one only a reader can tell, so it is printed. `--least` fails
//! when fewer count than that. `--record` writes down every answer of the model,
//! which is what the tests of this crate go by. `--read` is the folder where the
//! engine keeps the beginnings it has read. `--heard` is for the texts with words
//! that may or may not be one of the user's own.

use std::io::BufReader;
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use floti_cleanup_engine::{FromEngine, Request, ToEngine};
use floti_speech_cleanup::{Cleanup, Model, Prompt, is_for_cleanup, sure_words};
use floti_speech_text::{Names, OwnWord, tidy};
use serde_json::{Value, json};

/// The engine, asked one thing at a time.
struct Engine {
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    id: u32,
    answers: Vec<Value>,
}

impl Model for Engine {
    async fn go_on(&mut self, prompt: Prompt<'_>) -> Option<String> {
        self.id += 1;
        let request = Request {
            id: self.id,
            begins: prompt.begins.into(),
            text: prompt.text.into(),
            ends: prompt.ends.into(),
            most: prompt.most,
            stops: Vec::new(),
        };
        ToEngine::Write(request).write(&mut self.to).unwrap();
        let answer = match FromEngine::read(&mut self.from).unwrap() {
            Some(FromEngine::Text { text, .. }) => Some(text),
            Some(FromEngine::Failed { why, .. }) => {
                println!("the engine failed: {why}");
                None
            }
            other => panic!("the engine said {other:?}"),
        };
        self.answers
            .push(json!({ "asked": prompt.text, "answer": answer }));
        answer
    }
}

/// Runs what never waits: the engine is read in place.
fn now<T>(work: impl Future<Output = T>) -> T {
    match std::pin::pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => unreachable!("nothing here waits"),
    }
}

/// The words alone: punctuation and capitals do not count.
fn bare(text: &str) -> Vec<String> {
    let kept = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '\'' | ' ');
    let text = text.to_lowercase().replace('\n', " ");
    let text: String = text.chars().filter(kept).collect();
    text.split_whitespace().map(str::to_owned).collect()
}

/// How long the host waits for a text at the most.
fn limit(words: usize) -> Duration {
    Duration::from_secs(4 + words as u64 / 25)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (program, model) = (args.next().unwrap(), args.next().unwrap());
    let mut names = false;
    let (mut least, mut record, mut read, mut lists) = (0, None, None, Vec::new());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--least" => least = args.next().unwrap().parse().unwrap(),
            "--record" => record = args.next(),
            "--read" => read = args.next(),
            "--heard" => names = true,
            _ => lists.push(arg),
        }
    }
    let own = if names { heard_words() } else { own_words() };
    let sure = sure_words(&own);
    let cleanup = Cleanup::new(&own);
    let started = Instant::now();
    let mut child = Command::new(program)
        .arg(model)
        .args(read)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut engine = Engine {
        to: child.stdin.take().unwrap(),
        from: BufReader::new(child.stdout.take().unwrap()),
        id: 0,
        answers: Vec::new(),
    };
    let loaded = FromEngine::read(&mut engine.from).unwrap();
    assert_eq!(loaded, Some(FromEngine::Loaded));
    println!("loaded in {:.1?}", started.elapsed());
    let started = Instant::now();
    for begins in cleanup.begins() {
        ToEngine::Keep(begins.into()).write(&mut engine.to).unwrap();
    }
    now(cleanup.clean("Open the first page for me.", &mut engine));
    println!(
        "read its beginnings and wrote a text in {:.1?}",
        started.elapsed()
    );

    let (mut right, mut counted, mut late) = (0, 0, 0);
    let mut times = Vec::new();
    let mut recorded = Vec::new();
    for list in lists {
        let texts: Vec<Value> = serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
        for text in texts {
            let said = text["said"].as_str().unwrap();
            let given = tidy(
                said,
                &Names {
                    own: &sure,
                    known: &[],
                },
            );
            engine.answers.clear();
            let started = Instant::now();
            let cleaned = now(cleanup.clean(&given, &mut engine));
            let took = started.elapsed();
            let words = given.split_whitespace().count();
            times.push((took, words));
            late += usize::from(took > limit(words));
            recorded.push(json!({
                "said": given,
                "answers": engine.answers,
                "text": cleaned.text,
                "turnedDown": cleaned.turned_down,
            }));
            let answers = text["right"].as_array().unwrap();
            counted += usize::from(!answers.is_empty());
            let is_right = answers
                .iter()
                .any(|answer| bare(answer.as_str().unwrap()) == bare(&cleaned.text));
            right += usize::from(is_right);
            let skipped = if is_for_cleanup(&given) {
                ""
            } else {
                "NOT TAKEN FOR ENGLISH "
            };
            if !is_right || !skipped.is_empty() {
                let turned_down = cleaned
                    .turned_down
                    .map(|why| format!("TURNED DOWN, {why}: "));
                println!(
                    "\n{skipped}[{}] {given}\n -> {}{}",
                    text["kind"].as_str().unwrap(),
                    turned_down.unwrap_or_default(),
                    cleaned.text
                );
            }
        }
    }
    println!(
        "\n{right} of {counted} came out as listed, {late} of {} took too long.",
        times.len()
    );
    times.sort();
    let (middle, (longest, words)) = (times[times.len() / 2].0, times[times.len() - 1]);
    println!(
        "Half of them took {middle:.2?} at the most, the longest {longest:.2?} for {words} words."
    );
    if let Some(file) = record {
        let mut lines = serde_json::to_string_pretty(&recorded).unwrap();
        lines.push('\n');
        std::fs::write(file, lines).unwrap();
    }
    drop(engine);
    assert!(child.wait().unwrap().success());
    assert!(right >= least, "{right} is fewer than {least}");
}

fn heard_words() -> Vec<OwnWord> {
    let own = |word: &str, heard: &str, what: &str| OwnWord {
        word: word.into(),
        heard: vec![heard.into()],
        what: Some(what.into()),
    };
    vec![
        own("Floti", "floaty", "the app that runs coding agents"),
        own("Trackr", "tracker", "keeps tasks and epics"),
        own("Codex", "codecs", "a coding agent"),
        own("Notion", "motion", "where the team keeps its notes"),
    ]
}

fn own_words() -> Vec<OwnWord> {
    let own = |word: &str, what: &str| OwnWord {
        word: word.into(),
        what: Some(what.into()),
        ..OwnWord::default()
    };
    vec![
        own("Trackr", "keeps tasks and epics"),
        own("GitHub", "where the code is"),
        own("Codex", "a coding agent"),
        own("Antigravity", "a coding agent"),
    ]
}
