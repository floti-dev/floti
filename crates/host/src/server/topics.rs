//! Following the topics of a keyed event channel: one per session, open for
//! as long as a client follows it.
//!
//! A [`Followed`] says what a topic holds and how it is looked at; this keeps
//! which clients follow which session, looks at each open topic when it is
//! woken and at every [`ACTIVITY_POLL`], and publishes what changed. However
//! many clients follow a session, it is looked at once.
//!
//! **A snapshot leads to the next event.** A topic is looked at, numbered and
//! published under its own lock, and a snapshot is taken under the same one,
//! so it holds every event up to its number and none after.
//!
//! **Numbers never go back.** A topic closed with its last follower may still
//! have events on their way to a connection when a client opens it again.
//! Each opening numbers from its own start ([`NUMBERS_PER_OPENING`]), past
//! every number of the ones before, so those events read as already covered.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;

use floti_protocol::Payload;
use floti_protocol::channel::{EventChannel, KeyedChannel, from_payload, to_payload};
use floti_protocol::channels::sessions::HostSessionKey;
use tokio::sync::Notify;
use tokio::task::AbortHandle;

use super::events::{Events, KeyedStart};
use super::features::ACTIVITY_POLL;
use super::hosted::off_runtime;
use crate::session::ClientId;

/// How far apart the numbers of two openings start. Far more events than one
/// opening sends, and few enough that a client's numbers, which are exact to
/// 2^53, outlast half a billion openings.
const NUMBERS_PER_OPENING: u64 = 1 << 24;

/// What the topics of one channel hold.
pub(crate) trait Followed: Send + Sync + 'static {
    type Channel: KeyedChannel<Key = HostSessionKey>;
    /// One topic, as it was at the last look.
    type Topic: Send + 'static;

    /// Session `session`'s topic, not looked at yet. Whatever may change it
    /// notifies `wake`.
    ///
    /// # Errors
    ///
    /// The sentence a subscription is refused with, when there is no such
    /// session.
    fn open(&self, session: u64, wake: &Arc<Notify>) -> Result<Self::Topic, String>;

    /// Looks at `topic` again: the events that lead from what it was to what
    /// it is now.
    ///
    /// # Errors
    ///
    /// A sentence when it could not be looked at, which leaves it as it was.
    fn look(
        &self,
        topic: &mut Self::Topic,
    ) -> Result<Vec<<Self::Channel as EventChannel>::Event>, String>;

    /// `topic` as a subscription starts with it.
    fn snapshot(&self, topic: &Self::Topic) -> <Self::Channel as EventChannel>::Snapshot;

    /// Notes in `snapshot` that it took `ms` from when its subscription came
    /// until it was ready, where the channel tells that.
    fn took(snapshot: &mut <Self::Channel as EventChannel>::Snapshot, ms: u32) {
        let _ = (snapshot, ms);
    }
}

/// The topics of one channel.
pub(crate) struct Topics<F: Followed> {
    followed: F,
    events: Arc<Events>,
    open: Mutex<Open<F::Topic>>,
    openings: AtomicU64,
}

struct Open<T> {
    topics: HashMap<u64, Arc<Topic<T>>>,
    /// The sessions each client follows.
    wanted: HashMap<ClientId, BTreeSet<u64>>,
}

struct Topic<T> {
    session: u64,
    wake: Arc<Notify>,
    told: Mutex<Told<T>>,
    /// Looks at it for as long as it is open.
    pump: Mutex<Option<AbortHandle>>,
}

/// A topic as its followers were told it.
struct Told<T> {
    /// The number of the last event.
    seq: u64,
    /// `None` until the first subscription starts.
    topic: Option<T>,
}

impl<T> Drop for Topic<T> {
    fn drop(&mut self) {
        if let Some(pump) = lock(&self.pump).take() {
            pump.abort();
        }
    }
}

impl<F: Followed> Topics<F> {
    /// Serves the channel of `followed`.
    pub fn serve(events: &Arc<Events>, followed: F) -> Arc<Self> {
        let topics = Arc::new(Self {
            followed,
            events: Arc::clone(events),
            open: Mutex::new(Open {
                topics: HashMap::new(),
                wanted: HashMap::new(),
            }),
            openings: AtomicU64::new(0),
        });
        // Weakly: the events outlast the topics published on them.
        let serving = Arc::downgrade(&topics);
        events.serve_keyed::<F::Channel>(move |key| Self::start(&serving, key));
        topics
    }

    /// `client` follows `sessions` now, and no others. Call it from inside a
    /// Tokio runtime.
    pub fn follow(self: &Arc<Self>, client: ClientId, sessions: BTreeSet<u64>) {
        let mut open = lock(&self.open);
        if sessions.is_empty() {
            if open.wanted.remove(&client).is_none() {
                return;
            }
        } else {
            open.wanted.insert(client, sessions);
        }
        let wanted: BTreeSet<u64> = open.wanted.values().flatten().copied().collect();
        let closed: Vec<Arc<Topic<F::Topic>>> = open
            .topics
            .extract_if(|session, _| !wanted.contains(session))
            .map(|(_, topic)| topic)
            .collect();
        for session in wanted {
            open.topics
                .entry(session)
                .or_insert_with(|| self.open_topic(session));
        }
        drop(open);
        if !closed.is_empty() {
            // Letting go of what a topic watches may block.
            tokio::task::spawn_blocking(move || drop(closed));
        }
    }

    /// Something every topic shows may have changed.
    pub fn wake_all(&self) {
        for topic in lock(&self.open).topics.values() {
            topic.wake.notify_one();
        }
    }

    /// What `of` finds in session `session`'s topic as it was at the last
    /// look, or `None` where nobody follows it. It waits for a look under
    /// way, so call it from a blocking thread.
    pub fn peek<R>(&self, session: u64, of: impl FnOnce(&F::Topic) -> Option<R>) -> Option<R> {
        let topic = lock(&self.open).topics.get(&session).cloned()?;
        let told = lock(&topic.told);
        told.topic.as_ref().and_then(of)
    }

    fn open_topic(self: &Arc<Self>, session: u64) -> Arc<Topic<F::Topic>> {
        let opening = self.openings.fetch_add(1, Ordering::Relaxed) + 1;
        let topic = Arc::new(Topic {
            session,
            wake: Arc::new(Notify::new()),
            told: Mutex::new(Told {
                seq: opening * NUMBERS_PER_OPENING,
                topic: None,
            }),
            pump: Mutex::new(None),
        });
        let pump = tokio::spawn(pump(
            Arc::downgrade(self),
            Arc::downgrade(&topic),
            Arc::clone(&topic.wake),
        ));
        *lock(&topic.pump) = Some(pump.abort_handle());
        topic
    }

    /// How a subscription to the topic `key` names starts, once its client is
    /// among those that [`follow`](Self::follow) it.
    fn start(topics: &Weak<Self>, key: &Payload) -> KeyedStart {
        let asked = Instant::now();
        let key = from_payload::<HostSessionKey>(key);
        let topics = topics.upgrade();
        Box::pin(async move {
            let session = key?.host_session_id;
            let ended = || format!("Session {session} is not followed any more.");
            let topics = topics.ok_or_else(ended)?;
            let topic = lock(&topics.open).topics.get(&session).cloned();
            let topic = topic.ok_or_else(ended)?;
            off_runtime(move || topics.start_on(&topic, asked)).await
        })
    }

    /// `topic` as it is now, for a subscription that came at `asked`, and its
    /// number.
    fn start_on(&self, topic: &Topic<F::Topic>, asked: Instant) -> Result<(u64, Payload), String> {
        let mut told = lock(&topic.told);
        if told.topic.is_some() {
            self.look_at(topic.session, &mut told);
        } else {
            // Nobody has been told anything, so there are no events yet.
            let mut opened = self.followed.open(topic.session, &topic.wake)?;
            self.followed.look(&mut opened)?;
            told.topic = Some(opened);
        }
        let Told { seq, topic } = &*told;
        let snapshot = topic.as_ref().map(|topic| {
            let mut snapshot = self.followed.snapshot(topic);
            let ms = asked.elapsed().as_millis();
            F::took(&mut snapshot, u32::try_from(ms).unwrap_or(u32::MAX));
            snapshot
        });
        let snapshot = to_payload(&snapshot).map_err(|err| err.to_string())?;
        Ok((*seq, snapshot))
    }

    /// Looks at `topic` and publishes what changed. Nothing before its first
    /// subscription has started.
    fn pass(&self, topic: &Topic<F::Topic>) {
        self.look_at(topic.session, &mut lock(&topic.told));
    }

    fn look_at(&self, session: u64, told: &mut Told<F::Topic>) {
        let Some(topic) = &mut told.topic else {
            return;
        };
        match self.followed.look(topic) {
            Ok(events) => {
                for event in &events {
                    told.seq += 1;
                    let key = HostSessionKey {
                        host_session_id: session,
                    };
                    let sent = self
                        .events
                        .publish_keyed::<F::Channel>(&key, told.seq, event);
                    if let Err(err) = sent {
                        log_line!("floti host: {err}");
                    }
                }
            }
            Err(why) => log_line!("floti host: {why}"),
        }
    }
}

/// Looks at `topic` each time it is woken and at every poll, until it closes.
async fn pump<F: Followed>(
    topics: Weak<Topics<F>>,
    topic: Weak<Topic<F::Topic>>,
    wake: Arc<Notify>,
) {
    loop {
        tokio::select! {
            () = wake.notified() => {}
            () = tokio::time::sleep(ACTIVITY_POLL) => {}
        }
        let (Some(topics), Some(topic)) = (topics.upgrade(), topic.upgrade()) else {
            return;
        };
        let _ = tokio::task::spawn_blocking(move || topics.pass(&topic)).await;
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use floti_protocol::channels::sessions::{
        ConversationBlock, ConversationEvent, ConversationSnapshot, ConversationState,
        SessionConversation,
    };

    use super::*;
    use crate::server::events::{Publication, Start};

    const A: ClientId = ClientId(1);
    const B: ClientId = ClientId(2);

    /// Topics whose sessions each hold a list of blocks a test adds to;
    /// session 404 is no session.
    #[derive(Default)]
    struct Lists {
        written: Mutex<HashMap<u64, Vec<ConversationBlock>>>,
        looks: AtomicU64,
    }

    impl Followed for Lists {
        type Channel = SessionConversation;
        type Topic = (u64, Vec<ConversationBlock>);

        fn open(&self, session: u64, _wake: &Arc<Notify>) -> Result<Self::Topic, String> {
            if session == 404 {
                return Err("No such session.".to_owned());
            }
            Ok((session, Vec::new()))
        }

        fn look(&self, topic: &mut Self::Topic) -> Result<Vec<ConversationEvent>, String> {
            self.looks.fetch_add(1, Ordering::SeqCst);
            let written = lock(&self.written)
                .get(&topic.0)
                .cloned()
                .unwrap_or_default();
            let new = written[topic.1.len()..].to_vec();
            topic.1 = written;
            Ok(new
                .into_iter()
                .map(|block| ConversationEvent::Append {
                    blocks: vec![block],
                    using: None,
                })
                .collect())
        }

        fn snapshot(&self, topic: &Self::Topic) -> ConversationSnapshot {
            ConversationSnapshot {
                state: ConversationState::Ready,
                conversation_id: None,
                blocks: topic.1.clone(),
                has_earlier: false,
                before: None,
                using: None,
                took_ms: None,
            }
        }

        fn took(snapshot: &mut ConversationSnapshot, ms: u32) {
            snapshot.took_ms = Some(ms);
        }
    }

    struct World {
        events: Arc<Events>,
        topics: Arc<Topics<Lists>>,
        heard: tokio::sync::broadcast::Receiver<Publication>,
    }

    impl World {
        fn new() -> Self {
            let events = Arc::new(Events::new());
            let topics = Topics::serve(&events, Lists::default());
            let heard = events.listen(A);
            Self {
                events,
                topics,
                heard,
            }
        }

        fn write(&self, session: u64, id: &str) {
            let block = crate::agent::live::tool_call(id.to_owned(), 0, "Read", "");
            lock(&self.topics.followed.written)
                .entry(session)
                .or_default()
                .push(block);
        }

        /// A subscription to `session`'s topic: its number and block ids.
        async fn start(&self, session: u64) -> Result<(u64, Vec<String>), String> {
            let key = to_payload(&HostSessionKey {
                host_session_id: session,
            })
            .unwrap();
            let Some(Start::Later(start)) =
                self.events.start(SessionConversation::NAME, Some(&key))
            else {
                panic!("a keyed channel starts later");
            };
            let (seq, snapshot) = start.await?;
            let snapshot: ConversationSnapshot = from_payload(&snapshot).unwrap();
            Ok((
                seq,
                snapshot.blocks.into_iter().map(|block| block.id).collect(),
            ))
        }

        fn pass(&self, session: u64) {
            let topic = Arc::clone(&lock(&self.topics.open).topics[&session]);
            self.topics.pass(&topic);
        }

        /// The session and number of each event sent since the last call.
        fn heard(&mut self) -> Vec<(u64, u64)> {
            std::iter::from_fn(|| self.heard.try_recv().ok())
                .map(|sent| {
                    let key: HostSessionKey = from_payload(sent.key.as_ref().unwrap()).unwrap();
                    (key.host_session_id, sent.seq)
                })
                .collect()
        }
    }

    // The clock is paused and never advanced, so a topic is looked at only
    // where a test does.
    #[tokio::test(start_paused = true)]
    async fn two_sessions_are_followed_at_once_each_with_its_own_snapshot_and_numbers() {
        let mut world = World::new();
        world.topics.follow(A, BTreeSet::from([1, 2]));
        world.write(1, "one");
        let (first, blocks) = world.start(1).await.unwrap();
        assert_eq!(blocks, ["one"]);
        let (second, blocks) = world.start(2).await.unwrap();
        assert!(blocks.is_empty());
        assert_eq!(world.heard(), [], "a snapshot is no event");

        world.write(1, "two");
        world.write(2, "other");
        world.write(1, "three");
        world.pass(1);
        world.pass(2);
        assert_eq!(
            world.heard(),
            [(1, first + 1), (1, first + 2), (2, second + 1)]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_later_subscription_starts_where_the_events_before_it_ended() {
        let mut world = World::new();
        world.topics.follow(A, BTreeSet::from([1]));
        let (first, _) = world.start(1).await.unwrap();
        world.topics.follow(B, BTreeSet::from([1]));
        world.write(1, "one");
        let (second, blocks) = world.start(1).await.unwrap();
        assert_eq!((second, blocks), (first + 1, vec!["one".to_owned()]));
        assert_eq!(world.heard(), [(1, second)], "the first follower hears it");
    }

    #[tokio::test(start_paused = true)]
    async fn a_snapshot_says_how_long_it_took_with_the_wait_for_a_look_under_way() {
        let world = World::new();
        world.topics.follow(A, BTreeSet::from([1]));
        let topic = Arc::clone(&lock(&world.topics.open).topics[&1]);
        let asked = Instant::now() - Duration::from_millis(250);
        let (_, snapshot) = world.topics.start_on(&topic, asked).unwrap();
        let snapshot: ConversationSnapshot = from_payload(&snapshot).unwrap();
        assert!(snapshot.took_ms >= Some(250));
        assert_eq!(world.topics.followed.looks.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_topic_closes_with_its_last_follower_and_opens_again_past_its_numbers() {
        let world = World::new();
        world.topics.follow(A, BTreeSet::from([1]));
        world.topics.follow(B, BTreeSet::from([1]));
        let (first, _) = world.start(1).await.unwrap();
        world.topics.follow(A, BTreeSet::new());
        assert_eq!(world.start(1).await.unwrap().0, first, "B still follows");
        world.topics.follow(B, BTreeSet::new());
        assert!(lock(&world.topics.open).topics.is_empty());
        assert!(world.start(1).await.is_err(), "nobody follows it");
        world.topics.follow(A, BTreeSet::from([1]));
        assert_eq!(world.start(1).await.unwrap().0, first + NUMBERS_PER_OPENING);
    }

    #[tokio::test(start_paused = true)]
    async fn a_topic_is_not_looked_at_before_it_starts_and_an_unknown_one_is_refused() {
        let world = World::new();
        world.topics.follow(A, BTreeSet::from([1, 404]));
        world.pass(1);
        assert_eq!(world.topics.followed.looks.load(Ordering::SeqCst), 0);
        assert_eq!(world.start(404).await.unwrap_err(), "No such session.");
    }
}
