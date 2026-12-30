//! Every text the prompts were tried on, with what the model answered when it was
//! last asked (`examples/measure.rs --record`): the same must come of it.

use std::collections::VecDeque;
use std::task::{Context, Poll, Waker};

use floti_speech_cleanup::{Cleanup, Model, Prompt};
use serde_json::Value;

/// Answers as it did, and nothing where it was not asked the same then.
struct Recorded(VecDeque<Value>);

impl Model for Recorded {
    async fn go_on(&mut self, prompt: Prompt<'_>) -> Option<String> {
        let next = self.0.pop_front()?;
        if next["asked"] != prompt.text {
            return None;
        }
        next["answer"].as_str().map(str::to_owned)
    }
}

/// Runs what never waits.
fn now<T>(work: impl Future<Output = T>) -> T {
    match std::pin::pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => unreachable!("nothing here waits"),
    }
}

#[test]
fn every_text_comes_out_as_it_did() {
    let recorded = include_str!("../texts/recorded.json");
    let recorded: Vec<Value> = serde_json::from_str(recorded).unwrap();
    assert!(recorded.len() > 150);
    let cleanup = Cleanup::new(&[]);
    let mut others = String::new();
    for text in recorded {
        let said = text["said"].as_str().unwrap();
        let mut model = Recorded(text["answers"].as_array().unwrap().clone().into());
        let cleaned = now(cleanup.clean(said, &mut model));
        let is_same = text["text"] == cleaned.text
            && cleaned.turned_down == text["turnedDown"].as_str()
            && model.0.is_empty();
        if !is_same {
            let (why, before) = (cleaned.turned_down, &text["text"]);
            others += &format!(
                "\n{said}\n was {before}\n  is {:?}, {why:?}\n",
                cleaned.text
            );
        }
    }
    assert!(others.is_empty(), "{others}");
}
