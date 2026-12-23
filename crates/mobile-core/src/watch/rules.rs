//! What is told, and once: a pure state machine over what each session was
//! last known to do and what it does now.
//!
//! What it was last known to do is kept through a lost connection and the
//! process's end, in ids and times alone, so what happened in between is told
//! once too.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What a session does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Doing {
    Working,
    Waiting,
    Idle,
    Failing,
}

/// What a notification is about. Each has a channel of its own on the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    NeedsYou,
    Finished,
}

/// One session as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Session {
    pub id: u64,
    pub name: String,
    /// Its folder's own name.
    pub folder: String,
    /// No other session started it.
    pub own: bool,
    /// `None` when that is not known.
    pub doing: Option<Doing>,
    /// Since when, by the host's clock.
    pub since: Option<u64>,
    /// The prompt it waits on, by the host's id for it.
    pub prompt: Option<String>,
    /// What it waits on, for a person.
    pub waits_on: String,
}

/// What a session was last known to do, and what the phone shows of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Mark {
    doing: Doing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    since: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shown: Option<Kind>,
}

/// What to do with the phone's notifications. One session has one at most.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    Post {
        session: u64,
        kind: Kind,
        /// False for one that is there already and only says more.
        alert: bool,
        title: String,
        body: String,
    },
    TakeDown {
        session: u64,
    },
}

/// Every session the watch knows, by its host.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Rules(BTreeMap<String, BTreeMap<u64, Mark>>);

impl Rules {
    /// Takes in all of `host`'s sessions as they are now. After a `gap` some
    /// of what they did was not seen. Only with `tell` is anything posted:
    /// what is so while the app is in front is known and not told later.
    pub fn observe(
        &mut self,
        host: &str,
        sessions: &[Session],
        gap: bool,
        tell: bool,
    ) -> Vec<Change> {
        // What a host's sessions did before it was first seen is not news.
        let known = self.0.contains_key(host);
        let marks = self.0.entry(host.to_owned()).or_default();
        let mut changes = Vec::new();
        marks.retain(|id, mark| {
            let runs = sessions.iter().any(|session| session.id == *id);
            if !runs && mark.shown.is_some() {
                changes.push(Change::TakeDown { session: *id });
            }
            runs
        });
        for now in sessions {
            // One nothing is known of for now is as it was last known.
            let Some(doing) = now.doing else {
                continue;
            };
            let before = marks.get(&now.id);
            let mut mark = Mark {
                doing,
                since: now.since,
                prompt: now.prompt.clone(),
                shown: None,
            };
            let (news, alert) = match before {
                Some(before) if goes_on(before, &mark, gap) => {
                    mark.shown = before.shown;
                    mark.since = mark.since.or(before.since);
                    mark.prompt = mark.prompt.or_else(|| before.prompt.clone());
                    // The host learned what the prompt asks a moment after
                    // that there is one.
                    let more = before.prompt.is_none() && mark.prompt.is_some();
                    (mark.shown.filter(|_| more), false)
                }
                _ => (news(before, now, doing, known, gap), true),
            };
            if let Some(kind) = news.filter(|_| tell) {
                mark.shown = Some(kind);
                changes.push(now.post(kind, alert));
            } else if mark.shown.is_none() && before.is_some_and(|before| before.shown.is_some()) {
                changes.push(Change::TakeDown { session: now.id });
            }
            marks.insert(now.id, mark);
        }
        changes
    }

    /// The person has a session on the screen. Whether it was shown.
    pub fn opened(&mut self, host: &str, session: u64) -> bool {
        let mark = self
            .0
            .get_mut(host)
            .and_then(|marks| marks.get_mut(&session));
        mark.is_some_and(|mark| mark.shown.take().is_some())
    }

    /// Forgets `host`. Answers which of its sessions were shown.
    pub fn forget(&mut self, host: &str) -> Vec<u64> {
        let marks = self.0.remove(host).unwrap_or_default();
        let shown = marks.into_iter().filter(|(_, mark)| mark.shown.is_some());
        shown.map(|(id, _)| id).collect()
    }

    /// Every host it knows.
    pub fn hosts(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }
}

impl Session {
    fn post(&self, kind: Kind, alert: bool) -> Change {
        let (title, body) = match kind {
            Kind::NeedsYou => (format!("{} needs you", self.name), &self.waits_on),
            Kind::Finished => (format!("{} finished", self.name), &self.folder),
        };
        Change::Post {
            session: self.id,
            kind,
            alert,
            title,
            body: body.clone(),
        }
    }
}

/// Whether `now` is the same turn, wait or rest as `before`, and not another
/// of its kind.
fn goes_on(before: &Mark, now: &Mark, gap: bool) -> bool {
    let same_time = match (before.since, now.since) {
        (Some(before), Some(now)) => before == now,
        // The time comes on a channel of its own, a moment later.
        _ => true,
    };
    before.doing == now.doing
        && match now.doing {
            Doing::Waiting => match (&before.prompt, &now.prompt) {
                (Some(before), Some(now)) => before == now,
                _ => same_time,
            },
            // A turn that began and ended is seen, unless there was a gap.
            Doing::Idle => !gap || same_time,
            Doing::Working | Doing::Failing => true,
        }
}

/// What there is to tell of a session that does something else than before.
fn news(
    before: Option<&Mark>,
    now: &Session,
    doing: Doing,
    known: bool,
    gap: bool,
) -> Option<Kind> {
    match (doing, before) {
        (Doing::Waiting, Some(_)) => Some(Kind::NeedsYou),
        // A session that began since.
        (Doing::Waiting, None) if known => Some(Kind::NeedsYou),
        // From waiting to idle, the person who was asked broke it off. Not
        // seen, it may have gone on and finished.
        (Doing::Idle, Some(before)) if now.own && (before.doing == Doing::Working || gap) => {
            Some(Kind::Finished)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "studio";

    fn session(doing: Doing, since: u64) -> Session {
        Session {
            id: 1,
            name: "checkout".to_owned(),
            folder: "shop".to_owned(),
            own: true,
            doing: Some(doing),
            since: Some(since),
            prompt: None,
            waits_on: "Waiting on a question".to_owned(),
        }
    }

    fn asks(prompt: &str, since: u64) -> Session {
        Session {
            prompt: Some(prompt.to_owned()),
            ..session(Doing::Waiting, since)
        }
    }

    /// The rules, having seen `sessions` with the app in front.
    fn seen(sessions: &[Session]) -> Rules {
        let mut rules = Rules::default();
        assert_eq!(rules.observe(HOST, sessions, true, false), []);
        rules
    }

    /// What is told of one session, seen as it changes with the app behind.
    fn told(rules: &mut Rules, now: Session) -> Vec<String> {
        said(&rules.observe(HOST, &[now], false, true))
    }

    fn after_gap(rules: &mut Rules, now: Session) -> Vec<String> {
        said(&rules.observe(HOST, &[now], true, true))
    }

    fn said(changes: &[Change]) -> Vec<String> {
        let says = |change: &Change| match change {
            Change::Post {
                alert, title, body, ..
            } => format!("{}{title}: {body}", if *alert { "" } else { "quietly " }),
            Change::TakeDown { session } => format!("gone {session}"),
        };
        changes.iter().map(says).collect()
    }

    const FINISHED: &str = "checkout finished: shop";
    const NEEDS_YOU: &str = "checkout needs you: Waiting on a question";
    const GONE: &str = "gone 1";

    #[test]
    fn a_turns_end_a_prompt_and_the_return_to_work_are_each_told_once() {
        let mut rules = seen(&[session(Doing::Working, 1)]);
        assert_eq!(told(&mut rules, session(Doing::Idle, 2)), [FINISHED]);
        assert!(told(&mut rules, session(Doing::Idle, 2)).is_empty());
        assert_eq!(told(&mut rules, session(Doing::Working, 3)), [GONE]);
        assert_eq!(told(&mut rules, asks("a", 4)), [NEEDS_YOU]);
        assert!(told(&mut rules, asks("a", 4)).is_empty());
        assert_eq!(told(&mut rules, session(Doing::Working, 5)), [GONE]);
        assert!(told(&mut rules, session(Doing::Working, 5)).is_empty());
    }

    #[test]
    fn another_prompt_takes_the_place_of_the_one_before() {
        let mut rules = seen(&[session(Doing::Working, 1)]);
        assert_eq!(told(&mut rules, asks("a", 2)), [NEEDS_YOU]);
        // The two were asked together, so the time is the same.
        assert_eq!(told(&mut rules, asks("b", 2)), [NEEDS_YOU]);
        // A question after them has no id.
        assert_eq!(told(&mut rules, session(Doing::Waiting, 3)), [NEEDS_YOU]);
        assert!(told(&mut rules, session(Doing::Waiting, 3)).is_empty());
    }

    #[test]
    fn what_comes_a_moment_later_is_no_other_wait() {
        let mut rules = seen(&[session(Doing::Working, 1)]);
        let untimed = Session {
            since: None,
            ..session(Doing::Waiting, 0)
        };
        assert_eq!(told(&mut rules, untimed), [NEEDS_YOU]);
        assert!(told(&mut rules, session(Doing::Waiting, 2)).is_empty());
        let more = Session {
            waits_on: "Wants to run ls".to_owned(),
            ..asks("a", 2)
        };
        let quietly = "quietly checkout needs you: Wants to run ls";
        assert_eq!(told(&mut rules, more.clone()), [quietly]);
        assert!(told(&mut rules, more).is_empty());
    }

    #[test]
    fn what_was_so_in_front_is_not_told_behind() {
        for so in [asks("a", 1), session(Doing::Idle, 1)] {
            let mut rules = seen(std::slice::from_ref(&so));
            assert!(told(&mut rules, so.clone()).is_empty());
            assert!(after_gap(&mut rules, so).is_empty());
        }
        // A turn that ended before the app went behind, too.
        let mut rules = seen(&[session(Doing::Working, 1)]);
        rules.observe(HOST, &[session(Doing::Idle, 2)], false, false);
        assert!(told(&mut rules, session(Doing::Idle, 2)).is_empty());
    }

    #[test]
    fn what_happened_in_a_gap_is_told_once() {
        for (before, now, says) in [
            (
                session(Doing::Working, 1),
                session(Doing::Idle, 2),
                FINISHED,
            ),
            (session(Doing::Working, 1), asks("a", 2), NEEDS_YOU),
            // A whole turn.
            (session(Doing::Idle, 1), session(Doing::Idle, 2), FINISHED),
            // A prompt that was answered, and its turn.
            (asks("a", 1), session(Doing::Idle, 2), FINISHED),
            (asks("a", 1), asks("b", 2), NEEDS_YOU),
        ] {
            let mut rules = seen(&[before]);
            assert_eq!(after_gap(&mut rules, now.clone()), [says], "{now:?}");
            assert!(after_gap(&mut rules, now).is_empty());
        }
    }

    #[test]
    fn a_prompt_that_is_broken_off_has_finished_nothing() {
        let mut rules = seen(&[session(Doing::Working, 1)]);
        assert_eq!(told(&mut rules, asks("a", 2)), [NEEDS_YOU]);
        assert_eq!(told(&mut rules, session(Doing::Idle, 3)), [GONE]);
        assert_eq!(told(&mut rules, session(Doing::Failing, 4)), [""; 0]);
        assert_eq!(told(&mut rules, session(Doing::Idle, 5)), [""; 0]);
    }

    #[test]
    fn a_session_another_started_is_told_of_only_when_it_needs_a_person() {
        let child = |doing, since| Session {
            own: false,
            ..session(doing, since)
        };
        let mut rules = seen(&[child(Doing::Working, 1)]);
        assert!(told(&mut rules, child(Doing::Idle, 2)).is_empty());
        assert!(told(&mut rules, child(Doing::Working, 3)).is_empty());
        assert_eq!(told(&mut rules, child(Doing::Waiting, 4)), [NEEDS_YOU]);
    }

    #[test]
    fn a_new_session_is_told_of_when_it_asks_and_a_host_seen_first_is_not() {
        let mut rules = seen(&[]);
        assert_eq!(told(&mut rules, asks("a", 1)), [NEEDS_YOU]);
        let mut rules = seen(&[]);
        assert!(told(&mut rules, session(Doing::Idle, 1)).is_empty());
        assert!(after_gap(&mut Rules::default(), asks("a", 1)).is_empty());
    }

    #[test]
    fn a_notification_goes_when_its_session_ends_is_opened_or_works_in_front() {
        let shown = || {
            let mut rules = seen(&[session(Doing::Working, 1)]);
            told(&mut rules, session(Doing::Idle, 2));
            rules
        };
        assert_eq!(said(&shown().observe(HOST, &[], false, true)), [GONE]);
        let working = [session(Doing::Working, 3)];
        assert_eq!(said(&shown().observe(HOST, &working, false, false)), [GONE]);
        assert_eq!(shown().forget(HOST), [1]);
        let mut rules = shown();
        assert!(rules.opened(HOST, 1));
        assert!(!rules.opened(HOST, 1) && !rules.opened("other", 1));
        assert!(told(&mut rules, session(Doing::Idle, 2)).is_empty());
    }

    #[test]
    fn a_session_nothing_is_known_of_is_as_it_was() {
        let mut rules = seen(&[session(Doing::Working, 1)]);
        let unknown = Session {
            doing: None,
            ..session(Doing::Idle, 0)
        };
        assert!(told(&mut rules, unknown).is_empty());
        assert_eq!(told(&mut rules, session(Doing::Idle, 2)), [FINISHED]);
    }

    #[test]
    fn what_is_kept_is_ids_and_times() {
        let mut rules = seen(&[session(Doing::Working, 1)]);
        told(&mut rules, asks("a", 2));
        let kept = serde_json::to_string(&rules).unwrap();
        let mark = r#"{"doing":"waiting","since":2,"prompt":"a","shown":"needsyou"}"#;
        assert_eq!(kept, format!(r#"{{"studio":{{"1":{mark}}}}}"#));
        let mut again: Rules = serde_json::from_str(&kept).unwrap();
        assert_eq!(again, rules);
        // The process ended while it worked on.
        assert_eq!(after_gap(&mut again, session(Doing::Idle, 3)), [FINISHED]);
    }
}
