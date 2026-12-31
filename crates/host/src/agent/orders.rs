//! What the host has an agent's own plugin do, for what no key does: OpenCode's
//! stop key leaves the subagents at work, and its dialog for a subagent's
//! request has no key that refuses it at once.
//!
//! An order is a file in the session's launch folder, `order-<name>.json`,
//! written whole. The plugin takes it by renaming it to `order-<name>.taken`,
//! and takes that away once it is done. So the host knows whether anybody
//! heard: an order that is not taken in time it takes back, and exactly one of
//! the two has it.
//!
//! | order | done once |
//! |---|---|
//! | `stop` | no turn runs, a subagent's neither |
//! | `answer` (`session`, `request`, `decision`) | the request is answered |
//!
//! These functions block.

use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, Instant};

use floti_protocol::channels::sessions::PromptAnswer;
use serde_json::{Value, json};

use super::hook::request::ReplyTo;
use super::launch_folder::write_whole;

/// How long the plugin may take to take an order: it looks ten times a second.
const TAKEN_WITHIN: Duration = Duration::from_millis(1_500);

/// How long the turns may take to end once a stop is taken. The plugin watches
/// for a second that what a stopped subagent reports begins no turn.
const ENDS_WITHIN: Duration = Duration::from_secs(3);

const LOOK_EVERY: Duration = Duration::from_millis(20);

/// Orders the plugin of the launch in `folder` to stop every turn. Whether it
/// took the order.
pub fn stop(folder: &Path) -> bool {
    give(folder, "stop", &json!({}), TAKEN_WITHIN)
}

/// Waits until every turn that [`stop`] was taken for has ended. Whether they
/// have, in time.
pub fn stopped(folder: &Path) -> bool {
    let taken = folder.join("order-stop.taken");
    holds_within(ENDS_WITHIN, || matches!(taken.try_exists(), Ok(false)))
}

/// Orders the plugin to give the request `to` the answer `answer`. Whether it
/// took the order.
pub fn answer(folder: &Path, to: &ReplyTo, answer: PromptAnswer) -> bool {
    let decision = match answer {
        PromptAnswer::AllowOnce => "once",
        PromptAnswer::Deny => "reject",
    };
    let order = json!({ "session": to.session, "request": to.request, "decision": decision });
    give(folder, "answer", &order, TAKEN_WITHIN)
}

fn give(folder: &Path, name: &str, order: &Value, within: Duration) -> bool {
    let file = folder.join(format!("order-{name}.json"));
    if write_whole(&file, order.to_string().as_bytes()).is_err() {
        return false;
    }
    if holds_within(within, || matches!(file.try_exists(), Ok(false))) {
        return true;
    }
    // Taken back, unless it is taken just now.
    matches!(std::fs::remove_file(&file), Err(err) if err.kind() == ErrorKind::NotFound)
}

fn holds_within(within: Duration, holds: impl Fn() -> bool) -> bool {
    let until = Instant::now() + within;
    loop {
        if holds() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn an_order_nobody_takes_is_taken_back() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a launch");
        assert!(!give(&folder, "stop", &json!({}), Duration::ZERO));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        assert!(!give(
            &folder.join("gone"),
            "stop",
            &json!({}),
            Duration::ZERO
        ));
        assert!(stopped(&folder), "none is under way");
    }

    #[test]
    fn an_order_is_whole_when_it_is_taken_and_is_done_when_its_file_goes() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a launch");
        let plugin = {
            let folder = folder.clone();
            std::thread::spawn(move || {
                let [order, taken] =
                    ["json", "taken"].map(|end| folder.join(format!("order-answer.{end}")));
                while std::fs::rename(&order, &taken).is_err() {
                    std::thread::yield_now();
                }
                std::fs::read_to_string(taken).unwrap()
            })
        };
        let to = ReplyTo {
            session: "ses_1".into(),
            request: "per_1".into(),
        };
        assert!(answer(&folder, &to, PromptAnswer::Deny));
        assert_eq!(
            serde_json::from_str::<Value>(&plugin.join().unwrap()).unwrap(),
            json!({ "session": "ses_1", "request": "per_1", "decision": "reject" })
        );
    }
}
