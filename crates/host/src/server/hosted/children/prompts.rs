//! The permission prompt a session waits on, as a client is shown it, and the
//! answer a client gives it (`session:answerPrompt`).
//!
//! **A key is pressed only at a prompt the host is sure of.** Nothing an
//! agent tells says which prompt is on its screen, and a key meant for one
//! would answer another. So the host puts together what the agent's hook kept
//! of each request ([`crate::agent::hook::request`]) and what the agent's own
//! signals say, and a request is the open prompt only while all of this holds
//! ([`Asked::open`]):
//!
//! 1. the session waits on a permission prompt;
//! 2. it is the only request pending, a subagent's counted too;
//! 3. it came with this wait: within [`OF_ITS_WAIT_MS`] of the wait's
//!    beginning, before or after, or later than that once another request of
//!    this wait has been answered or has finished. With neither, the prompt
//!    this wait began with is one the host was not told of;
//! 4. nobody has typed into the session or used the mouse in it since the
//!    earlier of its coming and the wait's beginning: the prompt may have
//!    been on the screen from then on.
//!
//! A request that Floti's plugin in the agent answers by its id ([`ReplyTo`])
//! needs only the first two: no key is pressed for it, and the plugin says
//! when it has been answered, so what is typed meanwhile, such as the reason
//! for a no, leaves it open.
//!
//! Whatever is in doubt (a request that cannot be read, a wait with no known
//! beginning, one from before this host started, when nobody can say what was
//! typed) leaves the session with no prompt a client is shown, and its
//! terminal is where it is answered.
//!
//! **When a request ends.** When its tool has finished (the hook takes that
//! one away), when a client answered it, when the session is seen doing
//! anything but wait after it, and with the session. It is then forgotten and
//! its file goes. A wait that begins anew, or that is on something else, with
//! none of these seen between ends nothing: the request's prompt may still be
//! open under the new one. It is counted and is never the open prompt again.
//!
//! **Which answers.** Those of the agent's keys ([`PromptKeys`]), for the
//! tools they hold for, and none for a request answered in the terminal only.
//! An agent that declares no keys shows no prompt.
//!
//! **An answer is one key press**, or for a request that has no key for it one
//! order to Floti's plugin in the agent ([`ReplyTo`]), which
//! names the request it answers. It takes the session's typing lock, reads
//! the agent's signals afresh and looks at all of the above again. The prompt
//! is spent at the press, so a second tap or a second client is refused, and
//! the lock is held until the agent has taken the key, so nothing typed next
//! is read with it. An agent may say that it waits before its prompt takes
//! keys, above all while somebody is typing, so a prompt is shown to nobody
//! and takes no answer within [`PromptKeys::drawn_within`] of its beginning
//! and [`PromptKeys::held_after_input`] of the last input; the activity
//! reader's own next pass then brings it. Nothing here allows or refuses by
//! itself: every answer is a person's.
//!
//! What a prompt says is never logged, and is given to no agent tool.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use floti_protocol::channels::sessions::{
    PromptAnswer, SessionActivity, SessionActivityState, SessionPrompt, SessionsOverview,
};
use tokio::time::{Instant, sleep};

use super::client::unknown;
use super::send::shows_by;
use crate::agent::hook::request::{KeptRequest, ReplyTo, kept_requests, remove_request};
use crate::agent::{PromptKeys, fill_random, hex, orders};
use crate::server::hosted::{Hosted, lock, session_id};
use crate::session::{BlockedKind, SessionId, Touched, epoch_ms};

/// How far from a wait's beginning the request that began it may have come:
/// one agent runs its hook before it says that it waits, another after.
const OF_ITS_WAIT_MS: u64 = 5_000;

const GONE: &str = "That prompt is no longer open.";
const TOO_EARLY: &str = "That prompt has only just opened. Try again in a moment.";
const IN_ITS_TERMINAL: &str = "Answer this prompt in the session's terminal.";

/// What each session has asked a person and not been answered.
#[derive(Debug)]
pub(super) struct Prompts {
    /// When this host started, in milliseconds since the epoch.
    began_ms: u64,
    sessions: HashMap<SessionId, Asked>,
}

/// One session's requests.
#[derive(Debug, Default)]
struct Asked {
    /// The wait the last look found, whatever it is on.
    waiting: Option<Waiting>,
    requests: Vec<Request>,
    open: Option<Open>,
}

/// A wait on a person, told from another by when it began and what it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wait {
    since_ms: Option<u64>,
    on: Option<String>,
}

/// The wait a session is in, and what became of its requests.
#[derive(Debug)]
struct Waiting {
    wait: Wait,
    /// When one of this wait's requests was last answered by a client or
    /// found finished, in milliseconds since the epoch.
    settled_ms: Option<u64>,
}

/// A request in the session's launch folder.
#[derive(Debug)]
struct Request {
    kept: KeptRequest,
    /// The host's own id for it.
    id: String,
    /// The session's count of a person's input when it was first seen.
    touches: u64,
    /// Whether a look found it while the session waited.
    waited: bool,
    /// Whether the wait it was found in is over with nothing seen of how its
    /// prompt ended. It is counted, and is not the open prompt again.
    outlived: bool,
    /// Whether it has ended, and only its file may still be there.
    ended: bool,
}

/// The prompt that is on the session's screen.
#[derive(Debug, Clone)]
struct Open {
    prompt: SessionPrompt,
    /// From when on it surely takes keys.
    drawn_ms: u64,
    /// The file of its request.
    name: String,
    touches: u64,
    reply_to: Option<ReplyTo>,
}

/// What a session is found doing.
struct Look<'a> {
    activity: Option<SessionActivity>,
    waiting_for: Option<&'a str>,
    /// Since when it does that.
    since_ms: Option<u64>,
    /// What was sent into it, read before the requests.
    touched: Touched,
    /// The requests in its launch folder, or `None` where they could not be
    /// listed.
    kept: Option<Vec<KeptRequest>>,
    keys: &'a PromptKeys,
    now_ms: u64,
}

/// A prompt an answer was found right for, which is spent.
#[derive(Debug, PartialEq, Eq)]
struct Spent {
    name: String,
    touches: u64,
    reply_to: Option<ReplyTo>,
}

impl Prompts {
    /// No prompt known yet, by a host that started at `began_ms`.
    pub(super) fn since(began_ms: u64) -> Self {
        Self {
            began_ms,
            sessions: HashMap::new(),
        }
    }

    /// The prompt session `id` has open by `look`, and the files of its
    /// requests that have ended.
    fn look(&mut self, id: SessionId, look: Look<'_>) -> (Option<SessionPrompt>, Vec<String>) {
        let asked = self.sessions.entry(id).or_default();
        asked.open = None;
        let Some(kept) = look.kept else {
            return (None, Vec::new());
        };
        asked.take(kept, look.touched.count, look.now_ms);
        asked.follow(look.activity, look.waiting_for, look.since_ms);
        // What it does now, not the wait it was last seen in.
        if look.activity == Some(SessionActivity::Waiting) {
            asked.open = asked.open(self.began_ms, look.touched, look.keys);
        }
        let ended = asked
            .requests
            .iter()
            .filter(|request| request.ended)
            .map(|request| request.kept.name.clone())
            .collect();
        let shown = asked.open.as_ref().filter(|open| open.drawn(look.now_ms));
        (shown.map(|open| open.prompt.clone()), ended)
    }

    /// Spends prompt `prompt` of session `id` on `answer`, given at `now_ms`.
    ///
    /// # Errors
    ///
    /// A sentence when it is not the one open, does not take that answer, or
    /// has only just opened. It is not spent then.
    fn spend(
        &mut self,
        id: SessionId,
        prompt: &str,
        answer: PromptAnswer,
        now_ms: u64,
    ) -> Result<Spent, &'static str> {
        let asked = self.sessions.get_mut(&id).ok_or(GONE)?;
        let open = asked
            .open
            .take_if(|open| {
                open.prompt.id == prompt
                    && open.prompt.answers.contains(&answer)
                    && open.drawn(now_ms)
            })
            .ok_or_else(|| match &asked.open {
                Some(open) if open.prompt.id != prompt => GONE,
                Some(open) if !open.prompt.answers.contains(&answer) => IN_ITS_TERMINAL,
                Some(_) => TOO_EARLY,
                None => GONE,
            })?;
        for request in &mut asked.requests {
            request.ended |= request.kept.name == open.name;
        }
        if let Some(waiting) = &mut asked.waiting {
            waiting.settled_ms = Some(now_ms);
        }
        Ok(Spent {
            name: open.name,
            touches: open.touches,
            reply_to: open.reply_to,
        })
    }

    /// Forgets every session `runs` does not hold for.
    fn retain(&mut self, runs: impl Fn(SessionId) -> bool) {
        self.sessions.retain(|id, _| runs(*id));
    }
}

impl Open {
    /// Whether it surely takes keys at `now_ms`.
    fn drawn(&self, now_ms: u64) -> bool {
        now_ms >= self.drawn_ms
    }
}

impl Asked {
    /// Takes the requests a look found at `now_ms`, `kept`, with the session's
    /// count of a person's input `touches`: a new one gets its id, one whose
    /// file is gone has finished and goes.
    fn take(&mut self, kept: Vec<KeptRequest>, touches: u64, now_ms: u64) {
        let requests = std::mem::take(&mut self.requests);
        let (here, gone): (Vec<_>, Vec<_>) = requests
            .into_iter()
            .partition(|request| kept.iter().any(|kept| kept.name == request.kept.name));
        self.requests = here;
        let of_this_wait =
            |request: &Request| request.waited && !request.outlived && !request.ended;
        if let Some(waiting) = &mut self.waiting
            && gone.iter().any(of_this_wait)
        {
            waiting.settled_ms = Some(now_ms);
        }
        for kept in kept {
            if self
                .requests
                .iter()
                .all(|request| request.kept.name != kept.name)
            {
                let mut id = [0u8; 16];
                fill_random(&mut id);
                self.requests.push(Request {
                    kept,
                    id: hex(&id),
                    touches,
                    waited: false,
                    outlived: false,
                    ended: false,
                });
            }
        }
    }

    /// Ends what ended by what the session does now.
    fn follow(
        &mut self,
        activity: Option<SessionActivity>,
        waiting_for: Option<&str>,
        since_ms: Option<u64>,
    ) {
        match activity {
            // It could not be told, so nothing ended by it.
            None => {}
            Some(SessionActivity::Waiting) => {
                let wait = Wait {
                    since_ms,
                    on: waiting_for.map(str::to_owned),
                };
                let another = self
                    .waiting
                    .as_ref()
                    .is_none_or(|waiting| waiting.wait != wait);
                for request in &mut self.requests {
                    request.outlived |= another && request.waited;
                    request.waited = true;
                }
                if another {
                    self.waiting = Some(Waiting {
                        wait,
                        settled_ms: None,
                    });
                }
            }
            Some(_) => {
                self.waiting = None;
                for request in &mut self.requests {
                    // One that came since is about to be asked.
                    request.ended |=
                        request.waited || since_ms.is_some_and(|since| since > request.kept.at_ms);
                }
            }
        }
    }

    /// The prompt on the session's screen, where there is no doubt which.
    fn open(&self, host_began_ms: u64, touched: Touched, keys: &PromptKeys) -> Option<Open> {
        let Waiting { wait, settled_ms } = self.waiting.as_ref()?;
        if wait.on.as_deref() != Some(BlockedKind::Permission.words()) {
            return None;
        }
        let mut pending = self.requests.iter().filter(|request| !request.ended);
        let request = pending.next()?;
        if pending.next().is_some() {
            return None;
        }
        let at_ms = request.kept.at_ms;
        let asks = request.kept.request.as_ref()?;
        let since_ms = if asks.reply_to.is_some() {
            wait.since_ms.unwrap_or(at_ms)
        } else {
            let since_ms = wait.since_ms?;
            let began_it = at_ms.abs_diff(since_ms) <= OF_ITS_WAIT_MS;
            let followed = at_ms > since_ms && settled_ms.is_some();
            if request.outlived || !(began_it || followed) {
                return None;
            }
            // From here on its prompt may have been on the screen.
            let from_ms = at_ms.min(since_ms);
            let untouched = request.touches == touched.count
                && touched.at_ms.is_none_or(|touched| touched < from_ms);
            if !untouched || from_ms < host_began_ms {
                return None;
            }
            since_ms
        };
        let answers = if keys.hold_for(&asks.tool) && !asks.terminal_only {
            vec![PromptAnswer::AllowOnce, PromptAnswer::Deny]
        } else {
            Vec::new()
        };
        // One that waited behind another is drawn as that one closes.
        let began_ms = at_ms.max(since_ms).max(settled_ms.unwrap_or(0));
        let after = |ms: u64, hold: Duration| {
            ms.saturating_add(u64::try_from(hold.as_millis()).unwrap_or(u64::MAX))
        };
        let held_ms = touched
            .input_at_ms
            .map_or(0, |input| after(input, keys.held_after_input));
        Some(Open {
            prompt: SessionPrompt {
                id: request.id.clone(),
                action: asks.action,
                tool: asks.tool.clone(),
                text: asks.text.clone(),
                description: asks.description.clone(),
                edits: asks.edits.clone(),
                answers,
            },
            drawn_ms: after(began_ms, keys.drawn_within).max(held_ms),
            name: request.kept.name.clone(),
            touches: touched.count,
            reply_to: asks.reply_to.clone(),
        })
    }
}

impl Hosted {
    /// Gives each of `states`, what a pass found the sessions doing, the
    /// prompt it has open. `overview` is the same pass's.
    pub(crate) fn show_prompts(
        &self,
        states: &mut [SessionActivityState],
        overview: &SessionsOverview,
    ) {
        for state in &mut *states {
            let Some(session) = session_id(state.id).and_then(|id| self.sessions.get(id)) else {
                continue;
            };
            let Some(folder) = session.launch_folder() else {
                continue;
            };
            let listed = overview
                .sessions
                .iter()
                .find(|listed| listed.host_session_id == Some(state.id));
            let Some((listed, keys)) =
                listed.and_then(|listed| Some((listed, self.prompt_keys(&listed.backend)?)))
            else {
                continue;
            };
            // Before the requests: a key typed meanwhile counts against them.
            let touched = session.touched();
            let kept = kept_requests(folder).ok();
            let (open, ended) = lock(&self.children.prompts).look(
                session.id(),
                Look {
                    activity: state.activity,
                    waiting_for: state.waiting_for.as_deref(),
                    since_ms: listed.status_since_ms,
                    touched,
                    kept,
                    keys,
                    now_ms: epoch_ms(),
                },
            );
            state.prompt = open;
            for name in ended {
                forget(folder, &name);
            }
        }
        lock(&self.children.prompts).retain(|id| self.sessions.get(id).is_some());
    }

    fn prompt_keys(&self, backend: &floti_protocol::BackendId) -> Option<&'static PromptKeys> {
        self.find_backend(backend)?.input()?.prompts
    }

    /// Answers prompt `prompt` of session `session` with its agent's own key,
    /// or by an order where it has none for it.
    /// Call it from a blocking thread of a Tokio runtime.
    ///
    /// # Errors
    ///
    /// A sentence when the session is unknown or has ended, or when that
    /// prompt is not surely the one open, takes no such answer from a client,
    /// or has only just opened. No key is pressed then.
    pub(crate) fn answer_from_client(
        self: &Arc<Self>,
        session: u64,
        prompt: &str,
        answer: PromptAnswer,
    ) -> Result<(), String> {
        let id = session_id(session).ok_or_else(|| unknown(session))?;
        let input = self
            .running_input(&self.ledger.store(), session, id)?
            .ok_or(IN_ITS_TERMINAL)?;
        let keys = input.prompts.ok_or(IN_ITS_TERMINAL)?;
        let turn = self.children.typing_lock(id).blocking_lock_owned();
        let activity = self.activity.get().ok_or(GONE)?;
        activity.read_now().ok_or(GONE)?;
        let session = self.sessions.get(id).ok_or(GONE)?;
        let spent = lock(&self.children.prompts).spend(id, prompt, answer, epoch_ms())?;
        let folder = session.launch_folder();
        let given = match (&spent.reply_to, folder) {
            (Some(to), Some(folder)) => Ok(orders::answer(folder, to, answer)),
            _ => session.press_untouched(keys.key(answer), spent.touches),
        };
        if let Some(folder) = folder {
            forget(folder, &spent.name);
        }
        if !given.map_err(|err| err.to_string())? {
            return Err(GONE.to_owned());
        }

        let hosted = Arc::downgrade(self);
        let within = input.turn_shows_within.unwrap_or_default();
        tokio::spawn(async move {
            let _one_at_a_time = turn;
            let bound = Instant::now() + within;
            sleep(input.pause).await;
            shows_by(session.turn_signs(), bound, |_| {
                hosted.upgrade().is_none_or(|hosted| {
                    hosted.children.news.activity_of(id) != Some(SessionActivity::Waiting)
                })
            })
            .await;
        });
        // Every client hears now that the prompt is gone.
        let _ = activity.read_now();
        Ok(())
    }
}

/// Takes a request that ended out of its launch folder. One that cannot be
/// taken stays ended for as long as this host runs, and is from before the
/// next one started; each pass tries again.
fn forget(folder: &Path, name: &str) {
    let _ = remove_request(folder, name);
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::sessions::PromptAction;

    use super::*;
    use crate::agent::hook::request::PromptRequest;

    const ID: SessionId = SessionId(5);
    const PERMISSION: &str = "permission prompt";
    const KEYS: PromptKeys = PromptKeys {
        allow_once: b"y",
        deny: b"\x1b",
        tools: &["Bash"],
        drawn_within: Duration::from_millis(1_500),
        held_after_input: Duration::ZERO,
    };

    /// A host that started at 1000, and one session of its.
    struct Host {
        prompts: Prompts,
        kept: Vec<KeptRequest>,
        touched: Touched,
        keys: PromptKeys,
        ended: Vec<String>,
        /// The clock, long after any prompt began unless a test sets it.
        now_ms: u64,
    }

    impl Host {
        fn new() -> Self {
            Self {
                prompts: Prompts::since(1_000),
                kept: Vec::new(),
                touched: Touched::default(),
                keys: KEYS,
                ended: Vec::new(),
                now_ms: 1_000_000,
            }
        }

        /// The hook keeps a request for `text`, asked at `at_ms`.
        fn asks(&mut self, text: &str, at_ms: u64) {
            self.asks_for(
                PromptRequest::new(PromptAction::Run, "Bash", Some(text)),
                at_ms,
            );
        }

        fn asks_for(&mut self, request: PromptRequest, at_ms: u64) {
            self.kept.push(KeptRequest {
                name: request.text.clone(),
                at_ms,
                request: Some(request),
            });
        }

        /// The hook takes away the request for `text`: its tool finished.
        fn finishes(&mut self, text: &str) {
            self.kept.retain(|kept| kept.name != text);
        }

        /// The tool of the request for `text` finishes in the wait since
        /// `since_ms`, and the prompt behind it is drawn.
        fn gives_way(&mut self, text: &str, since_ms: u64) {
            self.finishes(text);
            assert_eq!(self.shows(since_ms), None, "not surely drawn yet");
            self.now_ms += 1_500;
        }

        /// A person types or uses the mouse at `at_ms`.
        fn touches(&mut self, at_ms: u64) {
            self.touched = Touched {
                count: self.touched.count + 1,
                at_ms: Some(at_ms),
                input_at_ms: Some(at_ms),
            };
        }

        /// A look that finds it doing `activity`, on `on`, since `since_ms`.
        /// The files of what ended stay, as where they cannot be removed.
        fn found(
            &mut self,
            activity: Option<SessionActivity>,
            on: Option<&str>,
            since_ms: Option<u64>,
        ) -> Option<SessionPrompt> {
            let (open, ended) = self.prompts.look(
                ID,
                Look {
                    activity,
                    waiting_for: on,
                    since_ms,
                    touched: self.touched,
                    kept: Some(self.kept.clone()),
                    keys: &self.keys,
                    now_ms: self.now_ms,
                },
            );
            self.ended = ended;
            open
        }

        fn waits(&mut self, since_ms: u64) -> Option<SessionPrompt> {
            self.found(
                Some(SessionActivity::Waiting),
                Some(PERMISSION),
                Some(since_ms),
            )
        }

        /// The text of the prompt it shows, waiting since `since_ms`.
        fn shows(&mut self, since_ms: u64) -> Option<String> {
            self.waits(since_ms).map(|prompt| prompt.text)
        }

        fn works(&mut self, since_ms: u64) {
            let open = self.found(Some(SessionActivity::Busy), None, Some(since_ms));
            assert_eq!(open, None);
        }

        fn answers(&mut self, prompt: &str, now_ms: u64) -> Result<(), &'static str> {
            self.prompts
                .spend(ID, prompt, PromptAnswer::AllowOnce, now_ms)
                .map(drop)
        }
    }

    #[test]
    fn the_one_request_of_a_wait_is_the_prompt_and_keeps_its_id() {
        let mut host = Host::new();
        host.asks("make", 9_900);
        host.works(9_000);
        let prompt = host.waits(10_000).expect("a prompt");
        assert_eq!(
            (prompt.tool.as_str(), prompt.text.as_str()),
            ("Bash", "make")
        );
        assert_eq!(
            prompt.answers,
            [PromptAnswer::AllowOnce, PromptAnswer::Deny]
        );
        assert_eq!(host.waits(10_000), Some(prompt));

        // One that came during its wait, as where the agent says it waits
        // before it runs its hook.
        let mut host = Host::new();
        assert_eq!(host.shows(10_000), None, "a prompt no hook reported");
        host.asks("make", 10_100);
        assert_eq!(host.shows(10_000).as_deref(), Some("make"));
    }

    #[test]
    fn an_answer_that_no_key_gives_names_its_request() {
        let to = ReplyTo {
            session: "ses_2".into(),
            request: "per_1".into(),
        };
        let mut host = Host::new();
        host.asks("make", 10_000);
        let asks = host.kept[0].request.take().unwrap();
        host.kept[0].request = Some(asks.replied_to(Some(to.clone())));
        let prompt = host.waits(10_000).expect("a prompt");
        let spent = host
            .prompts
            .spend(ID, &prompt.id, PromptAnswer::Deny, host.now_ms)
            .unwrap();
        assert_eq!(spent.reply_to, Some(to));
    }

    #[test]
    fn a_request_answered_by_its_id_stays_the_prompt_until_it_is_answered() {
        let mut host = Host::new();
        host.asks("make", 10_000);
        let asks = host.kept[0].request.take().unwrap();
        host.kept[0].request = Some(asks.replied_to(Some(ReplyTo {
            session: "ses_2".into(),
            request: "per_1".into(),
        })));
        let prompt = host.waits(10_000).expect("a prompt");
        // Somebody begins to write why not, and the agent says anew that it waits.
        host.touches(11_000);
        assert_eq!(host.waits(10_000).as_ref(), Some(&prompt));
        assert_eq!(host.waits(20_000).as_ref(), Some(&prompt));
        assert_eq!(host.answers(&prompt.id, host.now_ms), Ok(()));
        host.finishes("make");
        assert_eq!(host.shows(20_000), None);
    }

    #[test]
    fn a_session_that_does_not_surely_wait_on_a_permission_shows_no_prompt() {
        use SessionActivity::{Busy, Idle, Waiting};
        for (activity, on, since) in [
            (Some(Waiting), Some("question"), Some(10_000)),
            (Some(Waiting), None, Some(10_000)),
            (Some(Waiting), Some(PERMISSION), None),
            (Some(Busy), None, Some(9_000)),
            (Some(Idle), None, None),
            (None, Some(PERMISSION), Some(10_000)),
        ] {
            let mut host = Host::new();
            host.asks("make", 10_000);
            assert_eq!(host.found(activity, on, since), None, "{activity:?} {on:?}");
        }
        // A read that fails between two others ends nothing.
        let mut host = Host::new();
        host.asks("make", 10_000);
        let prompt = host.waits(10_000);
        assert!(prompt.is_some());
        assert_eq!(host.found(None, None, None), None);
        assert_eq!(host.waits(10_000), prompt);
    }

    #[test]
    fn two_requests_pending_show_no_prompt_until_one_has_finished() {
        let mut host = Host::new();
        host.asks("make", 10_000);
        host.asks_for(
            PromptRequest::new(PromptAction::Run, "Bash", Some("a subagent's"))
                .in_terminal_if(true),
            10_050,
        );
        assert_eq!(host.shows(10_100), None);
        host.gives_way("a subagent's", 10_100);
        assert_eq!(host.shows(10_100).as_deref(), Some("make"));

        // One that cannot be read is counted, and shows nothing alone.
        host.kept.push(KeptRequest {
            name: "unread".into(),
            at_ms: 10_200,
            request: None,
        });
        assert_eq!(host.shows(10_100), None);
        host.finishes("make");
        assert_eq!(host.shows(10_100), None);
    }

    #[test]
    fn the_request_a_wait_began_with_came_within_five_seconds_of_its_beginning() {
        for (since, shown) in [
            (15_000, true),
            (15_001, false),
            (5_000, true),
            (4_999, false),
        ] {
            let mut host = Host::new();
            host.asks("make", 10_000);
            assert_eq!(host.shows(since).is_some(), shown, "{since}");
        }
    }

    #[test]
    fn a_later_request_is_the_prompt_only_after_one_of_its_wait_was_answered_or_finished() {
        // The prompt the wait began with is one no hook told of.
        let mut host = Host::new();
        assert_eq!(host.shows(10_000), None);
        host.asks("later", 15_001);
        assert_eq!(host.shows(10_000), None);

        // One of this wait finished.
        let mut host = Host::new();
        host.asks("make", 10_000);
        assert!(host.shows(10_000).is_some());
        host.asks("later", 20_000);
        assert_eq!(host.shows(10_000), None, "two are pending");
        host.gives_way("make", 10_000);
        assert_eq!(host.shows(10_000).as_deref(), Some("later"));

        // One of a wait before it finished, which says nothing of this one.
        let mut host = Host::new();
        host.asks("before", 10_000);
        assert!(host.shows(10_000).is_some());
        assert_eq!(host.shows(20_000), None);
        host.finishes("before");
        host.asks("later", 25_001);
        assert_eq!(host.shows(20_000), None);
    }

    #[test]
    fn a_prompt_behind_another_is_shown_once_it_is_surely_drawn_in_its_place() {
        let mut host = Host::new();
        host.asks("make", 10_000);
        host.asks("next", 10_100);
        assert_eq!(host.shows(10_000), None);
        host.finishes("make");
        for (now, shown) in [(30_000, false), (31_499, false), (31_500, true)] {
            host.now_ms = now;
            assert_eq!(host.shows(10_000).is_some(), shown, "{now}");
        }
    }

    #[test]
    fn a_request_ends_when_the_session_is_seen_doing_anything_but_wait_after_it() {
        let mut host = Host::new();
        host.asks("make", 10_000);
        assert!(host.shows(10_000).is_some());
        host.works(12_000);
        assert_eq!(host.ended, ["make"]);
        assert_eq!(host.shows(12_500), None, "another prompt, no hook's");
        host.asks("next", 12_600);
        assert_eq!(host.shows(12_500).as_deref(), Some("next"));

        // No look saw its wait, and it works or rests since.
        let mut host = Host::new();
        host.asks("make", 10_000);
        host.works(10_001);
        assert_eq!(host.shows(10_500), None);
    }

    #[test]
    fn a_wait_that_begins_anew_or_is_on_something_else_leaves_its_request_counted_and_unshown() {
        for (on, since) in [(PERMISSION, 12_000), ("dialog open", 10_000)] {
            let mut host = Host::new();
            host.asks("a subagent's", 10_000);
            let prompt = host.waits(10_000).expect("a prompt");
            let waiting = Some(SessionActivity::Waiting);
            assert_eq!(host.found(waiting, Some(on), Some(since)), None, "{on}");
            assert_eq!(host.answers(&prompt.id, 20_000), Err(GONE), "{on}");
            assert_eq!(host.ended, Vec::<String>::new(), "its prompt may be open");
            assert_eq!(host.shows(since), None, "back on a permission: {on}");
            // What is asked now may stand behind it.
            host.asks("make", since + 100);
            assert_eq!(host.shows(since), None, "{on}");
            // Its tool finished, so only the other is left.
            host.finishes("a subagent's");
            assert_eq!(host.shows(since).as_deref(), Some("make"), "{on}");
        }
    }

    #[test]
    fn a_prompt_somebody_typed_or_clicked_over_is_not_shown() {
        // After it was seen.
        let mut host = Host::new();
        host.touches(8_000);
        host.asks("make", 10_000);
        let prompt = host.waits(10_000).expect("touched before it came");
        host.touches(11_000);
        assert_eq!(host.shows(10_000), None);
        assert_eq!(host.answers(&prompt.id, 20_000), Err(GONE));

        // Before the look that first saw it: from the earlier of its coming
        // and its wait's beginning on, its prompt may have been drawn.
        for (at, since, touched, shown) in [
            (10_000, 10_000, 10_000, false),
            (10_100, 10_000, 10_050, false),
            (10_100, 10_000, 10_000, false),
            (10_100, 10_000, 9_999, true),
            (10_000, 10_100, 10_050, false),
            (10_000, 10_100, 9_999, true),
        ] {
            let mut host = Host::new();
            host.touches(touched);
            host.asks("make", at);
            assert_eq!(host.shows(since).is_some(), shown, "{at} {since} {touched}");
        }
    }

    #[test]
    fn a_request_from_before_the_host_started_is_counted_and_not_shown() {
        let mut host = Host::new();
        host.asks("before", 999);
        assert_eq!(host.shows(1_200), None);
        host.asks("since", 1_300);
        assert_eq!(host.shows(1_200), None);

        // Nor is one whose wait began before it.
        let mut host = Host::new();
        host.asks("make", 1_300);
        assert_eq!(host.shows(999), None);
    }

    #[test]
    fn requests_that_cannot_be_listed_show_no_prompt() {
        let mut host = Host::new();
        host.asks("make", 10_000);
        let prompt = host.waits(10_000).expect("a prompt");
        let look = Look {
            activity: Some(SessionActivity::Waiting),
            waiting_for: Some(PERMISSION),
            since_ms: Some(10_000),
            touched: Touched::default(),
            kept: None,
            keys: &KEYS,
            now_ms: 20_000,
        };
        assert_eq!(host.prompts.look(ID, look), (None, Vec::new()));
        assert_eq!(host.answers(&prompt.id, 20_000), Err(GONE));
    }

    #[test]
    fn a_tool_with_no_keys_and_a_terminal_only_request_are_shown_with_no_answers() {
        for request in [
            PromptRequest::new(PromptAction::Other, "ExitPlanMode", Some("the plan")),
            PromptRequest::new(PromptAction::Run, "Bash", Some("make")).in_terminal_if(true),
        ] {
            let mut host = Host::new();
            host.asks_for(request, 10_000);
            let prompt = host.waits(10_000).expect("a prompt");
            assert_eq!(prompt.answers, []);
            assert_eq!(host.answers(&prompt.id, 20_000), Err(IN_ITS_TERMINAL));
        }
    }

    #[test]
    fn a_prompt_is_shown_once_it_is_surely_drawn_by_a_look_that_finds_nothing_else_new() {
        // From the later of the two: the wait began after the request.
        let mut host = Host::new();
        host.asks("make", 9_000);
        for (now, shown) in [(10_000, false), (11_499, false), (11_500, true)] {
            host.now_ms = now;
            assert_eq!(host.shows(10_000).is_some(), shown, "{now}");
        }
        // The request came after the wait began.
        let mut host = Host::new();
        host.asks("make", 10_400);
        for (now, shown) in [(11_899, false), (11_900, true)] {
            host.now_ms = now;
            assert_eq!(host.shows(10_000).is_some(), shown, "{now}");
        }
    }

    #[test]
    fn a_prompt_of_an_agent_that_waits_once_it_is_drawn_is_shown_and_answered_at_once() {
        let mut host = Host::new();
        host.keys.drawn_within = Duration::ZERO;
        host.keys.held_after_input = Duration::from_secs(2);
        host.asks("make", 10_000);
        host.now_ms = 10_100;
        let prompt = host.waits(10_100).expect("a prompt");
        assert_eq!(host.answers(&prompt.id, 10_100), Ok(()));
    }

    #[test]
    fn input_just_before_the_wait_holds_back_the_prompt_and_its_answer() {
        // A person's key, and what the host typed itself.
        for person in [true, false] {
            let mut host = Host::new();
            host.keys.drawn_within = Duration::ZERO;
            host.keys.held_after_input = Duration::from_secs(2);
            if person {
                host.touches(9_900);
            } else {
                host.touched.input_at_ms = Some(9_900);
            }
            host.asks("make", 10_000);
            for (now, shown) in [(10_000, false), (11_899, false), (11_900, true)] {
                host.now_ms = now;
                assert_eq!(host.shows(10_000).is_some(), shown, "{person} {now}");
            }
            let prompt = host.waits(10_000).expect("a prompt");
            assert_eq!(host.answers(&prompt.id, 11_899), Err(TOO_EARLY));
            assert_eq!(host.answers(&prompt.id, 11_900), Ok(()));
        }
    }

    #[test]
    fn an_answer_spends_its_prompt_once_and_never_before_it_is_drawn() {
        let mut host = Host::new();
        host.asks("make", 9_000);
        let prompt = host.waits(10_000).expect("a prompt");
        assert_eq!(host.answers(&prompt.id, 11_499), Err(TOO_EARLY));
        assert_eq!(host.answers("another", 11_500), Err(GONE));
        assert_eq!(host.answers(&prompt.id, 11_500), Ok(()));
        assert_eq!(host.answers(&prompt.id, 11_500), Err(GONE));
        // The session still says it waits, and its file is still there.
        assert_eq!(host.shows(10_000), None);
        assert_eq!(host.ended, ["make"]);
        assert_eq!(host.answers(&prompt.id, 12_000), Err(GONE));

        // The next prompt follows at once, in the same wait.
        host.asks("next", 13_000);
        let next = host.waits(10_000).expect("the next prompt");
        assert_eq!(next.text, "next");
        assert_eq!(host.answers(&prompt.id, 15_000), Err(GONE));
        assert_eq!(host.answers(&next.id, 14_499), Err(TOO_EARLY));
        assert_eq!(host.answers(&next.id, 14_500), Ok(()));
    }

    #[test]
    fn a_session_that_ended_has_no_prompt() {
        let mut host = Host::new();
        host.asks("make", 10_000);
        let prompt = host.waits(10_000).expect("a prompt");
        host.prompts.retain(|_| false);
        assert_eq!(host.answers(&prompt.id, 20_000), Err(GONE));
    }
}
