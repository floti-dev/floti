//! What a person answered in a notification, carried to the host.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use floti_protocol::Bytes;
use floti_protocol::channel::RequestChannel;
use floti_protocol::channels::common::NotifyLevel;
use floti_protocol::channels::push::{ClientUsed, PushRegister, PushRegistration};
use floti_protocol::channels::sessions::{
    AnswerPromptRequest, EnqueueMessageRequest, PromptAnswer, SessionAnswerPrompt, SessionEnqueue,
    SessionSetNotify, SetNotifyRequest,
};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::Kept;
use crate::connection::Connection;
use crate::error::{ConnectError, RequestError};
use crate::registry::OPEN;
use crate::ssh::SshSigner;

/// How long after a try that did not get through the next begins, and how many
/// there are.
const AGAIN: Duration = Duration::from_secs(2);
const TRIES: u32 = 3;

/// How long the app's connection has to show that the host still answers: the
/// phone may have moved since the app was in front.
const PROBE_MS: u32 = 3_000;

/// How long the host has to answer what it is asked.
const ANSWER: Duration = Duration::from_secs(10);

/// What is carried.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "is", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Ask {
    /// An answer to one prompt, and to no other the session may have open by
    /// now.
    Prompt {
        session: u64,
        prompt_id: String,
        answer: PromptAnswer,
    },
    /// The session's next turn. `once` is the same for the same text, so it
    /// can be sent again without being said twice.
    Text {
        session: u64,
        text: String,
        once: Vec<u8>,
    },
    /// How much of the session the person is told from here on.
    Level { session: u64, level: NotifyLevel },
    /// Where the phone's messages go from here on.
    Register,
}

/// How it went. A `reason` is a sentence for the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "camelCase")]
pub enum Outcome {
    Done,
    /// The host has it and does not do it.
    Refused {
        reason: String,
    },
    /// It did not reach the host.
    NotSent {
        reason: String,
    },
    /// It was on its way when the connection ended, and may have arrived.
    Unknown {
        reason: String,
    },
}

/// One try.
enum Tried {
    Answered(Result<(), String>),
    /// Nothing was sent.
    NotConnected(ConnectError),
    /// It was sent, and nothing came back.
    Unanswered,
}

/// Carries `ask` to the host the app knows as `host`, and says how it went.
/// `signer` is the phone's keystore.
///
/// `patience` is how long it may take in all, connecting included: less than the
/// phone gives the work, so that there is time left to say how it went. Android
/// gives about a minute and is asked 45 seconds, and an iPhone gives 30 and is
/// asked 25.
pub async fn send(
    kept: &Kept,
    host: &str,
    ask: &Ask,
    signer: &Arc<dyn SshSigner>,
    patience: Duration,
) -> Outcome {
    let Some(to) = kept.hosts.iter().find(|each| each.id == host) else {
        return Outcome::NotSent {
            reason: "That computer is no longer in Floti.".to_owned(),
        };
    };
    let name = &to.name;
    // Asked again, a prompt that took the first answer says it is no longer
    // open, which would read as if it had not.
    let repeats = !matches!(ask, Ask::Prompt { .. });
    let is_answer = *ask != Ask::Register;
    persist(name, repeats, patience, async |sent| {
        if let Some(apps) = OPEN.open(host)
            && apps.probe(PROBE_MS).await
        {
            let rest = beside_an_answer(is_answer, kept.clone(), Arc::clone(&apps));
            sent.store(true, Ordering::Relaxed);
            return beside(carry(kept, ask, &apps), rest, async {}).await;
        }
        // One kept from before may stand on a network that is gone.
        floti_route::network_changed();
        let own = Connection::to_running(kept.options(to), Arc::clone(signer));
        if let Err(error) = own.connect().await {
            return Tried::NotConnected(error);
        }
        let rest = beside_an_answer(is_answer, kept.clone(), Arc::clone(&own));
        let ending = Arc::clone(&own);
        sent.store(true, Ordering::Relaxed);
        beside(carry(kept, ask, &own), rest, async move {
            ending.close().await;
        })
        .await
    })
    .await
}

/// What `answer` comes to, as soon as it does. `rest` goes on beside it and
/// holds nothing up, and `end` follows them both, also when this is given up.
async fn beside<T>(
    answer: impl Future<Output = T>,
    rest: impl Future<Output = ()> + Send + 'static,
    end: impl Future<Output = ()> + Send + 'static,
) -> T {
    let (answering, answered) = oneshot::channel::<()>();
    tokio::spawn(async move {
        rest.await;
        // It ends as its other half is dropped.
        let _ = answered.await;
        end.await;
    });
    let answer = answer.await;
    drop(answering);
    answer
}

/// What the host is told with an answer: where the phone is, as it forgets one
/// that does not say so again and a person who only ever answers here opens the
/// app for nothing, and that the person is at this phone, as phones are told of
/// sessions only while they are. One that does not know what it is asked tells
/// them anyway.
async fn beside_an_answer(is_answer: bool, kept: Kept, connection: Arc<Connection>) {
    if is_answer {
        tokio::join!(
            carry(&kept, &Ask::Register, &connection),
            asked::<ClientUsed>(&connection, &()),
        );
    }
}

/// Asks the host over `connection`, once.
async fn carry(kept: &Kept, ask: &Ask, connection: &Connection) -> Tried {
    match ask.clone() {
        Ask::Prompt {
            session,
            prompt_id,
            answer,
        } => {
            let request = AnswerPromptRequest {
                host_session_id: session,
                prompt_id,
                answer,
            };
            asked::<SessionAnswerPrompt>(connection, &request).await
        }
        Ask::Text {
            session,
            text,
            once,
        } => {
            let request = EnqueueMessageRequest {
                host_session_id: session,
                text,
                pictures: Vec::new(),
                once: Some(Bytes(once)),
            };
            asked::<SessionEnqueue>(connection, &request).await
        }
        Ask::Level { session, level } => {
            let level = Some(level);
            asked::<SessionSetNotify>(connection, &SetNotifyRequest { session, level }).await
        }
        Ask::Register => {
            let (Some(address), Ok(pair)) = (kept.address.clone(), kept.message_pair()) else {
                return Tried::Answered(Ok(()));
            };
            let key = Bytes(pair.public().as_bytes().to_vec());
            asked::<PushRegister>(connection, &PushRegistration { address, key }).await
        }
    }
}

async fn asked<C: RequestChannel>(connection: &Connection, request: &C::Request) -> Tried {
    match tokio::time::timeout(ANSWER, connection.ask::<C>(request)).await {
        Ok(Ok(_)) => Tried::Answered(Ok(())),
        Ok(Err(RequestError::Closed)) | Err(_) => Tried::Unanswered,
        Ok(Err(refused)) => Tried::Answered(Err(refused.to_string())),
    }
}

/// Tries until the host answers, trying again is of no use, or time is up.
/// What was sent and not answered is sent again only when it `repeats`. An
/// `attempt` says that it sends as it does, since time may be up before its end.
async fn persist(
    name: &str,
    repeats: bool,
    patience: Duration,
    mut attempt: impl AsyncFnMut(&AtomicBool) -> Tried,
) -> Outcome {
    let deadline = Instant::now() + patience;
    let sent = AtomicBool::new(false);
    let mut last = None;
    for number in 1..=TRIES {
        let Ok(tried) = tokio::time::timeout_at(deadline, attempt(&sent)).await else {
            break;
        };
        match tried {
            Tried::Answered(Ok(())) => return Outcome::Done,
            Tried::Answered(Err(reason)) => return Outcome::Refused { reason },
            Tried::Unanswered if repeats => {}
            Tried::Unanswered => break,
            Tried::NotConnected(error) => {
                let stop = only_the_person_can_fix(&error);
                last = Some(error);
                if stop {
                    break;
                }
            }
        }
        let next = Instant::now() + AGAIN;
        if number == TRIES || next >= deadline {
            break;
        }
        tokio::time::sleep_until(next).await;
    }
    if sent.into_inner() {
        return Outcome::Unknown {
            reason: format!("The connection to {name} was lost. It may not have arrived."),
        };
    }
    Outcome::NotSent {
        reason: match last {
            Some(ConnectError::NoHostRunning { .. }) => {
                format!("Floti is not running on {name}.")
            }
            Some(error) if only_the_person_can_fix(&error) => {
                format!("Open Floti to see what is wrong with {name}.")
            }
            _ => format!("Can’t reach {name}."),
        },
    }
}

/// As `onlyTheUserCanFix` in the app's `runtime/retries.ts`: trying again
/// would come to the same.
fn only_the_person_can_fix(error: &ConnectError) -> bool {
    matches!(
        error,
        ConnectError::NoCommonAlgorithm { .. }
            | ConnectError::SshKeyRefused { .. }
            | ConnectError::SshHostKeyChanged { .. }
            | ConnectError::FlotiNotFound { .. }
            | ConnectError::HostKeyChanged { .. }
            | ConnectError::NotLetIn { .. }
            | ConnectError::CodeSpent { .. }
            | ConnectError::VersionMismatch { .. }
            | ConnectError::InvalidOptions { .. }
    )
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(45);

    fn at() -> String {
        "studio.example".to_owned()
    }

    fn unreachable() -> Tried {
        Tried::NotConnected(ConnectError::Unreachable {
            at: at(),
            reason: "no route".to_owned(),
        })
    }

    /// How it goes with these tries, and how many of them there were.
    async fn goes(repeats: bool, tries: impl IntoIterator<Item = Tried>) -> (Outcome, usize) {
        let mut tries: VecDeque<_> = tries.into_iter().collect();
        let all = tries.len();
        let outcome = persist("studio", repeats, PATIENCE, async |sent| {
            let tried = tries.pop_front().expect("no further try");
            if !matches!(tried, Tried::NotConnected(_)) {
                sent.store(true, Ordering::Relaxed);
            }
            tried
        })
        .await;
        (outcome, all - tries.len())
    }

    #[tokio::test(start_paused = true)]
    async fn it_is_tried_again_until_the_host_answers() {
        let done = [unreachable(), Tried::Unanswered, Tried::Answered(Ok(()))];
        assert_eq!(goes(true, done).await, (Outcome::Done, 3));
        let reason = "That prompt is no longer open.".to_owned();
        let refused = [
            unreachable(),
            Tried::Answered(Err(reason.clone())),
            unreachable(),
        ];
        assert_eq!(goes(false, refused).await, (Outcome::Refused { reason }, 2));
    }

    #[tokio::test(start_paused = true)]
    async fn what_may_have_arrived_is_said_to_be_and_a_prompts_answer_goes_once() {
        let is_unknown = |outcome: &Outcome| matches!(outcome, Outcome::Unknown { .. });
        let (outcome, tries) = goes(false, [Tried::Unanswered, Tried::Unanswered]).await;
        assert!(is_unknown(&outcome) && tries == 1, "{outcome:?}, {tries}");
        let (outcome, tries) = goes(true, [Tried::Unanswered, unreachable(), unreachable()]).await;
        assert!(is_unknown(&outcome) && tries == 3, "{outcome:?}, {tries}");
    }

    #[tokio::test(start_paused = true)]
    async fn what_was_never_sent_says_why() {
        let not_sent = |reason: &str| Outcome::NotSent {
            reason: reason.to_owned(),
        };
        let (outcome, tries) = goes(true, [(); 3].map(|()| unreachable())).await;
        assert_eq!((outcome, tries), (not_sent("Can’t reach studio."), 3));
        let stopped =
            [(); 3].map(|()| Tried::NotConnected(ConnectError::NoHostRunning { at: at() }));
        let (outcome, _) = goes(true, stopped).await;
        assert_eq!(outcome, not_sent("Floti is not running on studio."));
        for error in [
            ConnectError::FlotiNotFound { at: at() },
            ConnectError::NotLetIn { at: at() },
            ConnectError::CodeSpent { at: at() },
        ] {
            let tries = [Tried::NotConnected(error), unreachable()];
            let expected = not_sent("Open Floti to see what is wrong with studio.");
            assert_eq!(goes(true, tries).await, (expected, 1));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_try_that_does_not_end_is_given_up_in_time_to_say_so() {
        for (secs, went_out) in [(45, false), (45, true), (25, false), (25, true)] {
            let patience = Duration::from_secs(secs);
            let start = Instant::now();
            let outcome = persist("studio", true, patience, async |sent| {
                sent.store(went_out, Ordering::Relaxed);
                std::future::pending().await
            })
            .await;
            assert_eq!(start.elapsed(), patience);
            // It may have arrived once it went out.
            let unknown = matches!(outcome, Outcome::Unknown { .. });
            let not_sent = matches!(outcome, Outcome::NotSent { .. });
            assert_eq!((unknown, not_sent), (went_out, !went_out));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_answer_waits_for_nothing_beside_it_and_the_end_for_both() {
        let start = Instant::now();
        for (answer, rest) in [(0, 10), (10, 0)] {
            let (ended, end) = oneshot::channel();
            let asked = Instant::now();
            let waited = |secs| tokio::time::sleep(Duration::from_secs(secs));
            beside(waited(answer), waited(rest), async move {
                ended.send(asked.elapsed().as_secs()).unwrap();
            })
            .await;
            assert_eq!(asked.elapsed().as_secs(), answer);
            assert_eq!(end.await, Ok(10));
        }
        assert_eq!(start.elapsed().as_secs(), 20);

        // Given up, it still ends.
        let (ended, end) = oneshot::channel();
        let given_up = beside(std::future::pending::<()>(), async {}, async move {
            ended.send(()).unwrap();
        });
        let limit = Duration::from_secs(1);
        assert!(tokio::time::timeout(limit, given_up).await.is_err());
        assert_eq!(end.await, Ok(()));
    }

    #[test]
    fn an_ask_is_read_as_kotlin_writes_it() {
        let read = |json: &str| serde_json::from_str::<Ask>(json).unwrap();
        assert!(
            read(r#"{"is":"prompt","session":7,"promptId":"ab","answer":"allowOnce"}"#)
                == Ask::Prompt {
                    session: 7,
                    prompt_id: "ab".to_owned(),
                    answer: PromptAnswer::AllowOnce,
                }
        );
        assert!(
            read(r#"{"is":"text","session":7,"text":"go on","once":[1,2]}"#)
                == Ask::Text {
                    session: 7,
                    text: "go on".to_owned(),
                    once: vec![1, 2],
                }
        );
        assert!(
            read(r#"{"is":"level","session":7,"level":"needsMe"}"#)
                == Ask::Level {
                    session: 7,
                    level: NotifyLevel::NeedsMe,
                }
        );
        assert!(read(r#"{"is":"register"}"#) == Ask::Register);
    }
}
