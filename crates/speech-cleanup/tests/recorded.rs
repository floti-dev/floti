//! Every text the prompts were tried on, with what the model answered when it was
//! last asked (`examples/measure.rs --record`): the same must come of it.

use std::collections::VecDeque;
use std::task::{Context, Poll, Waker};

use floti_speech_cleanup::{Cleanup, Model, Prompt};
use serde_json::Value;

/// Answers as it did, and only what it was asked then.
struct Recorded(VecDeque<Value>);

impl Model for Recorded {
    async fn go_on(&mut self, prompt: Prompt<'_>) -> Option<String> {
        let next = self.0.pop_front().expect("one more question than then");
        assert_eq!(next["asked"], prompt.text);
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
    for text in recorded {
        let said = text["said"].as_str().unwrap();
        let mut model = Recorded(text["answers"].as_array().unwrap().clone().into());
        let cleaned = now(cleanup.clean(said, &mut model));
        assert_eq!(cleaned.text, text["text"], "{said}");
        assert_eq!(cleaned.turned_down, text["turnedDown"].as_str(), "{said}");
        assert!(model.0.is_empty(), "{said}");
    }
}
