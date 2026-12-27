//! Telling a phone that is not connected that a session needs its user or has
//! finished: a sealed message through a relay and the phone's push service.
//!
//! - A phone registers over the protocol ([`kept`]). Until one has, there is
//!   no client, connection or lookup, and no agent's record is read.
//! - [`rules`] says what is told and when, from each activity pass
//!   ([`Push::observe`]), what an agent writes itself ([`Push::write`]), how
//!   much of each session its user wants to hear and whether they are at a
//!   phone ([`Push::used`]).
//! - [`sender`] holds what waits for the relay and hands it over. A message is
//!   sealed as it is sent, to the key its phone has registered by then, so
//!   the relay and the push service read nothing of it.
//! - No address, text or prompt is logged or in a `Debug`. A phone is named by
//!   its key's fingerprint.
//!
//! What a finished turn said last is read from its agent's own record, as a
//! client that follows the conversation reads it, and never from the screen.

mod kept;
pub mod rules;
mod sender;
#[cfg(test)]
mod tests;
mod words;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use floti_protocol::Bytes;
use floti_protocol::channels::push::PushRegistration;
use floti_protocol::channels::sessions::{BlockBody, ConversationBlock};
use floti_protocol::noise::{KeyPair, PublicKey};
use floti_protocol::push::PUSH_ID_LEN;
use reqwest::Client;
use tokio::runtime::Handle;
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};
use url::Url;

use crate::agent::{AgentBackend, fill_random};
use crate::conversation::{RecordWatch, Tail, Watched};
use kept::{Phone, Registered};
use rules::{Look, Order, Phones, Rules, Who};
pub use rules::{Now, Unsent};
pub use sender::relay_url;
use sender::{Next, Outcome, Queue, Waiting, post};
pub(crate) use words::last_name;

/// The file in the data folder that holds the registrations.
pub const PUSH_PHONES_FILE: &str = "push.phones";

/// How much earlier than its turn a text may say it is: an agent's own clock
/// reading and the host's are not taken at one moment.
const TEXT_SLACK_MS: u64 = 1_000;

/// What the host knows of its sessions and clients.
pub trait Sessions: Send + Sync {
    /// The devices that have `session` open on a screen in front of a person.
    fn watching(&self, session: u64) -> Phones;
    /// Which session it is, or `None` for what nobody is told of.
    fn who(&self, session: u64) -> Option<Who>;
    /// Where what is said in `session` is read, if it is anywhere.
    fn conversation(&self, session: u64) -> Option<(Arc<dyn AgentBackend>, String)>;
    /// Whether the conversation of `session`, which has ended, runs in another.
    fn resumed(&self, session: u64) -> bool;
}

/// The host's messages to phones. A clone is the same one.
#[derive(Clone)]
pub struct Push {
    shared: Arc<Shared>,
}

struct Shared {
    host: KeyPair,
    phones: Registered,
    sessions: Box<dyn Sessions>,
    rules: Mutex<Rules>,
    queue: Mutex<Queue>,
    relay: Mutex<String>,
    /// Phones are told also while Floti was last used on a computer.
    from_computer: AtomicBool,
    /// The records read before, each to where it was read, by its session.
    tails: Mutex<HashMap<u64, Tail>>,
    runtime: Handle,
    /// Something may be held back until another moment.
    held: Arc<Notify>,
    /// Something waits for the relay.
    queued: Arc<Notify>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.held.notify_one();
        self.queued.notify_one();
    }
}

impl Look for Shared {
    fn phones(&self, session: u64) -> Phones {
        let registered = self.phones.all(now_ms());
        if registered.is_empty() || !self.reaches_any_of(&registered) {
            return Phones::new();
        }
        &registered - &self.sessions.watching(session)
    }

    fn reaches(&self) -> bool {
        self.reaches_any_of(&self.phones.all(now_ms()))
    }

    fn who(&self, session: u64) -> Option<Who> {
        self.sessions.who(session)
    }

    fn resumed(&self, session: u64) -> bool {
        self.sessions.resumed(session)
    }
}

impl Push {
    /// Sends as `host`, to the phones `file` keeps, through the relay
    /// [`follow`](Self::follow) names. Call it from inside a Tokio runtime.
    pub fn new(host: KeyPair, file: PathBuf, sessions: Box<dyn Sessions>) -> Self {
        let (held, queued) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        let shared = Arc::new(Shared {
            host,
            phones: Registered::load(file, now_ms()),
            sessions,
            rules: Mutex::default(),
            queue: Mutex::default(),
            relay: Mutex::default(),
            from_computer: AtomicBool::default(),
            tails: Mutex::default(),
            runtime: Handle::current(),
            held: Arc::clone(&held),
            queued: Arc::clone(&queued),
        });
        tokio::spawn(let_go(Arc::downgrade(&shared), held));
        tokio::spawn(hand_over(Arc::downgrade(&shared), queued));
        Self { shared }
    }

    /// Hands messages to the relay at `relay` from now on, also while Floti
    /// was last used on a computer if `from_computer`.
    pub fn follow(&self, relay: &str, from_computer: bool) {
        relay.clone_into(&mut lock(&self.shared.relay));
        (self.shared.from_computer).store(from_computer, Ordering::SeqCst);
    }

    /// The user is using Floti on `device` now.
    ///
    /// # Errors
    ///
    /// A sentence when that cannot be kept.
    pub fn used(&self, device: PublicKey) -> Result<(), String> {
        let shared = &self.shared;
        shared.phones.used(device).map_err(|err| err.to_string())?;
        if !shared.reaches() {
            lock(&shared.queue).drop_news();
        }
        Ok(())
    }

    /// Tells `device` of the sessions from now on, where `registration` says.
    ///
    /// # Errors
    ///
    /// A sentence when it is not one the host takes, or cannot be kept.
    pub fn register(
        &self,
        device: PublicKey,
        registration: PushRegistration,
    ) -> Result<(), String> {
        let phone = Phone::new(registration, now_ms())?;
        let kept = self.shared.phones.register(device, phone);
        kept.map_err(|err| err.to_string())
    }

    /// Tells `device` nothing more.
    ///
    /// # Errors
    ///
    /// A sentence when that cannot be kept.
    pub fn unregister(&self, device: &PublicKey) -> Result<(), String> {
        let known = self.shared.phones.forget(device);
        self.shared.left(device);
        known.map(drop).map_err(|err| err.to_string())
    }

    /// Takes in every running session as an activity pass found it.
    pub fn observe(&self, sessions: Vec<Now>) {
        let shared = &self.shared;
        lock(&shared.tails).retain(|id, _| sessions.iter().any(|now| now.id == *id));
        shared.step(|rules| rules.observe(sessions, now_ms(), &**shared));
        if lock(&shared.rules).due().is_some() {
            shared.held.notify_one();
        }
    }

    /// `session`'s program exited by itself with `code`, a failure.
    pub fn crashed(&self, session: u64, code: i32) {
        let shared = &self.shared;
        shared.step(|rules| rules.crashed(session, code, now_ms(), &**shared));
    }

    /// How much is told of some session has changed: what is not wanted any
    /// more goes.
    pub fn levels_changed(&self) {
        let shared = &self.shared;
        shared.step(|rules| rules.levels_changed(now_ms(), &**shared));
    }

    /// Sends `text`, which `session`'s agent wrote to its user, to every
    /// phone there is: because they `asked` to be told, or by its own
    /// judgement.
    ///
    /// # Errors
    ///
    /// Why nothing was sent.
    pub fn write(&self, session: u64, text: String, asked: bool) -> Result<(), Unsent> {
        let shared = &self.shared;
        let phones = shared.phones.all(now_ms());
        let mut unsent = None;
        shared.step(|rules| {
            rules
                .write(session, text, asked, phones, now_ms(), &**shared)
                .unwrap_or_else(|why| {
                    unsent = Some(why);
                    Vec::new()
                })
        });
        unsent.map_or(Ok(()), Err)
    }
}

impl Shared {
    fn reaches_any_of(&self, registered: &Phones) -> bool {
        let last = self.phones.last_used();
        let from_computer = self.from_computer.load(Ordering::SeqCst);
        rules::reaches(last.as_ref(), registered, from_computer)
    }

    /// Steps the rules and does what they order, in the order they do.
    fn step(self: &Arc<Self>, step: impl FnOnce(&mut Rules) -> Vec<Order>) {
        let mut rules = lock(&self.rules);
        self.obey(step(&mut rules));
    }

    /// Not part of [`step`](Self::step), which is made anew for each closure:
    /// what this spawns steps the rules again.
    fn obey(self: &Arc<Self>, orders: Vec<Order>) {
        for order in orders {
            match order {
                Order::Tell { to, message } => {
                    let message = message.message(Bytes(fresh_id()));
                    let mut queue = lock(&self.queue);
                    for phone in to {
                        queue.push(phone, message.clone(), now_ms());
                    }
                    self.queued.notify_one();
                }
                Order::Read {
                    session,
                    turn,
                    from,
                    until,
                } => {
                    let shared = Arc::clone(self);
                    self.runtime.spawn(async move {
                        let left = Duration::from_millis(until.saturating_sub(now_ms()));
                        let read = last_text(&shared, session, from);
                        if let Ok(Some(text)) = timeout(left, read).await {
                            shared.step(|rules| rules.text(session, turn, text, &*shared));
                        }
                    });
                }
            }
        }
    }

    /// `device` is not told any more.
    fn left(&self, device: &PublicKey) {
        lock(&self.queue).forget(device);
        if self.phones.all(now_ms()).is_empty() {
            lock(&self.tails).clear();
        }
    }

    /// Reads what `session`'s record has now. Its last text, if that is of a
    /// turn that began at `from`, and what to watch for more. Blocking.
    fn read(&self, session: u64, from: u64, look_again: bool) -> (Option<String>, Option<Watched>) {
        let Some((backend, conversation)) = self.sessions.conversation(session) else {
            return (None, None);
        };
        let known = lock(&self.tails).remove(&session);
        let mut tail = known
            .filter(|tail| tail.conversation_id() == conversation)
            .unwrap_or_else(|| Tail::new(backend, conversation));
        if look_again {
            tail.look_again();
        }
        // One that cannot be read now may be a moment later.
        let text = tail
            .read()
            .ok()
            .and_then(|_| last_said(&tail.latest().0, from));
        let watched = tail.watched();
        if !self.phones.all(now_ms()).is_empty() {
            lock(&self.tails).insert(session, tail);
        }
        (text, watched)
    }

    /// Tries `waiting` once with `client`, which is made when there is none.
    async fn try_once(&self, waiting: Waiting, client: &mut Option<(Url, Client)>) {
        let Some(phone) = self.phones.get(&waiting.to, now_ms()) else {
            return;
        };
        let named = waiting.to.fingerprint();
        let dropped = |why: &str| {
            log_line!("floti host: a message for the phone {named} was not sent: {why}");
        };
        let sealed = match waiting.message.seal(&self.host, &phone.key) {
            Ok(sealed) => sealed,
            Err(err) => return dropped(&err.to_string()),
        };
        let relay = lock(&self.relay).clone();
        let Some(relay) = relay_url(&relay) else {
            return dropped("the settings name no relay");
        };
        if client
            .as_ref()
            .is_none_or(|(for_relay, _)| *for_relay != relay)
        {
            match sender::client(&relay) {
                Ok(made) => *client = Some((relay.clone(), made)),
                Err(why) => return dropped(&why),
            }
        }
        let Some((_, client)) = client.as_ref() else {
            return;
        };
        match post(
            client,
            &relay,
            &phone.address,
            waiting.message.kind,
            &sealed,
        )
        .await
        {
            Outcome::Sent => {}
            Outcome::AddressGone => match self.phones.forget_address(&waiting.to, &phone.address) {
                Ok(true) => {
                    log_line!("floti host: the phone {named} takes no messages any more");
                    self.left(&waiting.to);
                }
                Ok(false) => {}
                Err(err) => log_line!("floti host: {err}"),
            },
            Outcome::Later(pause) => {
                if !lock(&self.queue).again(waiting, pause, now_ms()) {
                    dropped("the relay could not be reached or could not take it");
                }
            }
            Outcome::Refused(status) => dropped(&format!("the relay answered {status}")),
        }
    }
}

/// Lets go what the rules hold back as its time comes, for as long as `shared`
/// is there.
async fn let_go(shared: Weak<Shared>, held: Arc<Notify>) {
    loop {
        let due = {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            shared.step(|rules| rules.tick(now_ms(), &*shared));
            lock(&shared.rules).due()
        };
        wait_until(due, &held).await;
    }
}

/// Hands what waits to the relay, one after another, for as long as `shared`
/// is there. The client goes once nothing waits, and its connection with it.
async fn hand_over(shared: Weak<Shared>, queued: Arc<Notify>) {
    let mut client = None;
    loop {
        let next = {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            lock(&shared.queue).next(now_ms())
        };
        match next {
            Next::Send(waiting) => {
                if let Some(shared) = shared.upgrade() {
                    shared.try_once(*waiting, &mut client).await;
                }
            }
            Next::At(due) => wait_until(Some(due), &queued).await,
            Next::Nothing => {
                client = None;
                queued.notified().await;
            }
        }
    }
}

/// Until `due`, or until `woken`.
async fn wait_until(due: Option<u64>, woken: &Notify) {
    match due {
        Some(due) => {
            let left = Duration::from_millis(due.saturating_sub(now_ms()));
            // Woken or not, what there is to do is looked at again.
            let _ = timeout(left, woken.notified()).await;
        }
        None => woken.notified().await,
    }
}

/// The last text of `session`'s turn that began at `from`, once its agent has
/// recorded it.
async fn last_text(shared: &Arc<Shared>, session: u64, from: u64) -> Option<String> {
    let wake = Arc::new(Notify::new());
    let mut watch: Option<RecordWatch> = None;
    loop {
        let look_again = watch.as_ref().is_some_and(RecordWatch::appeared);
        let reading = Arc::clone(shared);
        // To its end even when nobody waits for it any more, so the next turn
        // is read from where this one was.
        let read = tokio::task::spawn_blocking(move || reading.read(session, from, look_again));
        let (text, on) = read.await.ok()?;
        if text.is_some() {
            return text;
        }
        if watch.as_ref().map(RecordWatch::on) != on.as_ref() {
            watch = on.map(|on| RecordWatch::start(on, Arc::clone(&wake)));
        }
        if watch.is_none() {
            // Nothing to watch yet: its folder is not there.
            sleep(Duration::from_millis(100)).await;
        } else {
            wake.notified().await;
        }
    }
}

/// The text `blocks` end with, if it is of a turn that began at `from`. After
/// a tool's call there is more to come.
fn last_said(blocks: &[ConversationBlock], from: u64) -> Option<String> {
    let last =
        (blocks.iter().rev()).find(|block| !matches!(block.body, BlockBody::Thinking { .. }))?;
    match &last.body {
        BlockBody::Assistant { text } if last.at + TEXT_SLACK_MS >= from => {
            Some(text.trim().to_owned()).filter(|text| !text.is_empty())
        }
        _ => None,
    }
}

fn fresh_id() -> Vec<u8> {
    let mut id = vec![0; PUSH_ID_LEN];
    fill_random(&mut id);
    id
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
