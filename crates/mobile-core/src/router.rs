//! Everything in flight on one connection: which request an answer is for,
//! which listener an event or a byte is for, and what is to be sent. It does
//! no reading, writing or waiting, so its rules are tested by handing it
//! messages.

use std::collections::HashMap;
use std::sync::LazyLock;

use floti_protocol::message::{
    ErrorCode, ErrorReply, Event, Request, Snapshot, StreamClose, StreamData, StreamOpen,
    Subscribe, SubscriptionError, Unsubscribe,
};
use floti_protocol::{
    Catalogue, ChannelKind, CreditReceiver, DEFAULT_INITIAL_CREDIT, Delivery, EventCursor, Message,
    Outbox, Payload,
};
use tokio::sync::oneshot;

use crate::error::RequestError;
use crate::mailbox::{Receiver, Sender, mailbox};

/// The most events that wait for one listener. Past that, as while the phone
/// has the app suspended, they are dropped and the subscription is made again
/// once the listener takes more, so it starts over from a snapshot.
const EVENTS_WAITING: usize = 256;

static CATALOGUE: LazyLock<Catalogue> = LazyLock::new(Catalogue::protocol);

/// What a subscription's listener is given.
#[derive(Debug, PartialEq)]
pub(crate) enum Update {
    /// The channel's whole state, in place of everything before it.
    Snapshot(Payload),
    Event(Payload),
    /// Events of a channel without state were missed.
    Missed,
    /// The listener fell behind: subscribe again when it gets here.
    Behind,
    Ended(SubscriptionEnd),
}

/// Why a subscription ended without the app ending it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SubscriptionEnd {
    /// The host does not start it. `code` is the protocol's `ErrorCode`.
    Refused { code: String, reason: String },
    /// The connection ended.
    ConnectionClosed,
    /// The listener threw, or was sent something that has no JSON form.
    Failed { reason: String },
}

/// What a stream's listener is given.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Incoming {
    Data(Vec<u8>),
    Ended(StreamEnd),
}

/// Why a stream ended without the app ending it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum StreamEnd {
    /// The host closed it, and why when it did not end normally.
    Closed { reason: Option<String> },
    /// The connection ended.
    ConnectionClosed,
    /// The listener threw.
    Failed { reason: String },
}

pub(crate) type Answer = Result<Payload, RequestError>;

/// Who follows a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Follower {
    App,
    /// The watch, which goes on while the app is paused.
    Watch,
}

struct Subscription {
    follower: Follower,
    /// The number the host knows it by, a new one each time it is made, so
    /// what was still on its way for the last one is told apart.
    number: Option<u64>,
    channel: String,
    key: Option<Payload>,
    /// Whether the channel carries state, and so starts with a snapshot.
    state: bool,
    cursor: EventCursor,
    updates: Sender<Update>,
}

struct Stream {
    credit: CreditReceiver,
    incoming: Sender<Incoming>,
}

#[derive(Default)]
pub(crate) struct Router {
    /// The last number given to anything.
    last: u64,
    requests: HashMap<u64, oneshot::Sender<Answer>>,
    /// Every subscription, by the number the app holds it by.
    subscriptions: HashMap<u64, Subscription>,
    /// Which subscription each number the host knows is.
    numbers: HashMap<u64, u64>,
    streams: HashMap<u64, Stream>,
    /// Streams the app has closed with bytes still to send.
    closing: Vec<u64>,
    /// The app is behind: nothing is sent for it. Holds how many bytes of each
    /// stream its listener is done with since.
    paused: Option<HashMap<u64, usize>>,
    outbox: Outbox,
}

impl Router {
    fn next(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    pub fn request(&mut self, channel: String, payload: Payload) -> oneshot::Receiver<Answer> {
        let id = self.next();
        let (answer, answered) = oneshot::channel();
        self.requests.insert(id, answer);
        self.outbox.push(Message::Request(Request {
            id,
            channel,
            payload,
        }));
        answered
    }

    /// Answers request `id`, if it still waits.
    pub fn answer(&mut self, id: u64, answer: Answer) {
        if let Some(asked) = self.requests.remove(&id) {
            // An error is a caller that stopped waiting.
            let _ = asked.send(answer);
        }
    }

    /// Follows `channel`, and the topic `key` names on a keyed one.
    pub fn subscribe(
        &mut self,
        channel: String,
        key: Option<Payload>,
    ) -> Result<(u64, Receiver<Update>), RequestError> {
        self.subscribe_for(Follower::App, channel, key)
    }

    /// Follows `channel` for the watch.
    pub fn follow(&mut self, channel: String) -> Result<(u64, Receiver<Update>), RequestError> {
        self.subscribe_for(Follower::Watch, channel, None)
    }

    fn subscribe_for(
        &mut self,
        follower: Follower,
        channel: String,
        key: Option<Payload>,
    ) -> Result<(u64, Receiver<Update>), RequestError> {
        let state = match CATALOGUE.get(&channel).map(|decl| decl.kind()) {
            Some(ChannelKind::Event { snapshot }) => snapshot,
            Some(_) => return Err(misused(ErrorCode::NotAnEvent, &channel, "an event channel")),
            None => return Err(unknown(&channel)),
        };
        let (updates, receiver) = mailbox();
        let handle = self.next();
        self.subscriptions.insert(
            handle,
            Subscription {
                follower,
                number: None,
                channel,
                key,
                state,
                cursor: EventCursor::new(),
                updates,
            },
        );
        self.start(handle);
        Ok((handle, receiver))
    }

    /// Subscribes `handle` with the host, afresh if it was already. The app's
    /// wait while it is paused.
    pub fn start(&mut self, handle: u64) {
        self.stop(handle);
        let follower = self.subscriptions.get(&handle).map(|each| each.follower);
        if self.paused.is_some() && follower == Some(Follower::App) {
            return;
        }
        let number = self.next();
        let Some(subscription) = self.subscriptions.get_mut(&handle) else {
            return;
        };
        subscription.number = Some(number);
        subscription.cursor = EventCursor::new();
        self.numbers.insert(number, handle);
        self.outbox.push(Message::Subscribe(Subscribe {
            subscription: number,
            channel: subscription.channel.clone(),
            key: subscription.key.clone(),
        }));
    }

    /// Ends what the host sends for `handle`.
    fn stop(&mut self, handle: u64) {
        let number = self
            .subscriptions
            .get_mut(&handle)
            .and_then(|subscription| subscription.number.take());
        if let Some(number) = number {
            self.numbers.remove(&number);
            self.outbox.push(Message::Unsubscribe(Unsubscribe {
                subscription: number,
            }));
        }
    }

    /// Ends a subscription for good.
    pub fn unsubscribe(&mut self, handle: u64) {
        self.stop(handle);
        self.subscriptions.remove(&handle);
    }

    /// Every subscription of the app's.
    fn app_subscriptions(&self) -> Vec<u64> {
        let of_app = |(handle, subscription): (&u64, &Subscription)| {
            (subscription.follower == Follower::App).then_some(*handle)
        };
        self.subscriptions.iter().filter_map(of_app).collect()
    }

    /// Has the host send nothing more for the app, which is behind and shows
    /// nobody anything. What it asked for is still answered.
    pub fn pause_app(&mut self) {
        if self.paused.is_some() {
            return;
        }
        self.paused = Some(HashMap::new());
        for handle in self.app_subscriptions() {
            self.stop(handle);
        }
    }

    /// Goes on where [`pause_app`](Self::pause_app) stopped: from a fresh
    /// snapshot, or for a channel without state, told that it missed some.
    pub fn resume_app(&mut self) {
        let Some(taken) = self.paused.take() else {
            return;
        };
        for handle in self.app_subscriptions() {
            let subscription = self.subscriptions.get(&handle);
            if let Some(subscription) = subscription.filter(|each| !each.state) {
                subscription.updates.put(Update::Missed);
            }
            self.start(handle);
        }
        for (stream, bytes) in taken {
            self.taken(stream, bytes);
        }
    }

    /// Ends all the app had here, telling it nothing: another begins.
    pub fn forget_app(&mut self) {
        for handle in self.app_subscriptions() {
            self.unsubscribe(handle);
        }
        let streams: Vec<u64> = self.streams.keys().copied().collect();
        for stream in streams {
            self.close_stream(stream);
        }
        self.paused = None;
    }

    pub fn open_stream(
        &mut self,
        channel: String,
        params: Payload,
    ) -> Result<(u64, Receiver<Incoming>), RequestError> {
        match CATALOGUE.get(&channel).map(|decl| decl.kind()) {
            Some(ChannelKind::Stream) => {}
            Some(_) => return Err(misused(ErrorCode::Other, &channel, "a stream channel")),
            None => return Err(unknown(&channel)),
        }
        let (incoming, receiver) = mailbox();
        let stream = self.next();
        self.streams.insert(
            stream,
            Stream {
                credit: CreditReceiver::new(stream, DEFAULT_INITIAL_CREDIT),
                incoming,
            },
        );
        self.outbox.open_stream(stream, DEFAULT_INITIAL_CREDIT);
        self.outbox.push(Message::StreamOpen(StreamOpen {
            stream,
            channel,
            params,
        }));
        Ok((stream, receiver))
    }

    /// Sends `bytes` on `stream` as the host's credit allows. False when the
    /// stream has ended.
    pub fn write(&mut self, stream: u64, bytes: &[u8]) -> bool {
        self.streams.contains_key(&stream) && self.outbox.write(stream, bytes).is_ok()
    }

    /// The listener is done with `bytes` of `stream`: the host may send as
    /// many more.
    pub fn taken(&mut self, stream: u64, bytes: usize) {
        if let Some(taken) = &mut self.paused {
            *taken.entry(stream).or_default() += bytes;
            return;
        }
        if let Some(open) = self.streams.get_mut(&stream) {
            let credit = open.credit.grant(bytes as u64);
            self.outbox.push(Message::StreamCredit(credit));
        }
    }

    /// Ends `stream` once what was written to it has gone.
    pub fn close_stream(&mut self, stream: u64) {
        if self.streams.remove(&stream).is_some() {
            self.closing.push(stream);
        }
    }

    /// The next message to send, or `None` until something changes.
    pub fn next_message(&mut self) -> Option<Message> {
        let written = self
            .closing
            .iter()
            .position(|stream| self.outbox.stream(*stream).is_none_or(|s| s.held() == 0));
        if let Some(written) = written {
            let stream = self.closing.swap_remove(written);
            self.outbox.close_stream(stream);
            self.outbox.push(Message::StreamClose(StreamClose {
                stream,
                reason: None,
            }));
        }
        self.outbox.next_message()
    }

    /// Takes a message from the host. An error is the host breaking the
    /// protocol, which ends the connection.
    pub fn receive(&mut self, message: Message) -> Result<(), String> {
        match message {
            Message::Response(response) => self.answer(response.id, Ok(response.payload)),
            Message::Error(error) => self.answer(error.id, Err(refused(&error))),
            Message::Snapshot(snapshot) => self.snapshot(snapshot),
            Message::Event(event) => self.event(event),
            Message::SubscriptionError(error) => self.not_started(error),
            Message::StreamData(data) => return self.data(data),
            Message::StreamCredit(credit) => {
                // An error is credit for a stream closed since.
                let _ = self.outbox.grant(&credit);
            }
            Message::StreamClose(close) => self.stream_closed(close),
            _ => {}
        }
        Ok(())
    }

    fn snapshot(&mut self, snapshot: Snapshot) {
        let Some(subscription) = self.numbered(snapshot.subscription) else {
            return;
        };
        subscription.cursor.on_snapshot(&snapshot);
        // The state includes whatever still waits.
        subscription
            .updates
            .replace(Update::Snapshot(snapshot.state));
    }

    fn event(&mut self, event: Event) {
        let Some(handle) = self.numbers.get(&event.subscription).copied() else {
            return;
        };
        let Some(subscription) = self.subscriptions.get_mut(&handle) else {
            return;
        };
        if !subscription.state {
            subscription.stateless(event);
            return;
        }
        match subscription.cursor.on_event(&event) {
            Delivery::Apply if subscription.updates.len() < EVENTS_WAITING => {
                subscription.updates.put(Update::Event(event.payload));
            }
            Delivery::Apply => {
                subscription.updates.replace(Update::Behind);
                self.stop(handle);
            }
            Delivery::Stale => {}
            Delivery::Gap { .. } => self.start(handle),
        }
    }

    fn not_started(&mut self, error: SubscriptionError) {
        let Some(handle) = self.numbers.remove(&error.subscription) else {
            return;
        };
        if let Some(subscription) = self.subscriptions.remove(&handle) {
            let end = SubscriptionEnd::Refused {
                code: code_name(error.code),
                reason: error.message,
            };
            subscription.updates.put(Update::Ended(end));
        }
    }

    fn data(&mut self, data: StreamData) -> Result<(), String> {
        // Data for no stream here was on its way when the app closed it.
        if let Some(stream) = self.streams.get_mut(&data.stream) {
            stream.credit.accept(&data).map_err(|err| err.to_string())?;
            stream.incoming.put(Incoming::Data(data.data.0));
        }
        Ok(())
    }

    fn stream_closed(&mut self, close: StreamClose) {
        self.outbox.close_stream(close.stream);
        self.closing.retain(|stream| *stream != close.stream);
        if let Some(stream) = self.streams.remove(&close.stream) {
            stream.incoming.put(Incoming::Ended(StreamEnd::Closed {
                reason: close.reason,
            }));
        }
    }

    fn numbered(&mut self, number: u64) -> Option<&mut Subscription> {
        self.subscriptions.get_mut(self.numbers.get(&number)?)
    }

    /// The connection has ended: every listener is told, and dropping the
    /// router fails every request.
    pub fn end(self) {
        for subscription in self.subscriptions.into_values() {
            let end = SubscriptionEnd::ConnectionClosed;
            subscription.updates.put(Update::Ended(end));
        }
        for stream in self.streams.into_values() {
            stream
                .incoming
                .put(Incoming::Ended(StreamEnd::ConnectionClosed));
        }
    }
}

impl Subscription {
    /// Gives an event of a channel without state. Its numbers do not start
    /// at 1 for a client that joins late, so the first one seen sets where
    /// they run on from. There is no state to start over from after a gap;
    /// the listener is told of it.
    fn stateless(&mut self, event: Event) {
        match self.cursor.on_event(&event) {
            Delivery::Apply => {}
            Delivery::Gap { .. } => {
                self.updates.put(Update::Missed);
                self.count_from(&event);
            }
            // Before the first event the cursor calls everything stale.
            Delivery::Stale => self.count_from(&event),
        }
        self.updates.put(Update::Event(event.payload));
    }

    fn count_from(&mut self, event: &Event) {
        self.cursor.on_snapshot(&Snapshot {
            subscription: event.subscription,
            seq: event.seq,
            state: Payload::Null,
        });
    }
}

/// The code as the protocol spells it, which the generated types name.
pub(crate) fn code_name(code: ErrorCode) -> String {
    match serde_json::to_value(code) {
        Ok(serde_json::Value::String(code)) => code,
        _ => "other".to_owned(),
    }
}

fn refused(error: &ErrorReply) -> RequestError {
    RequestError::Refused {
        code: code_name(error.code),
        reason: error.message.clone(),
    }
}

fn unknown(channel: &str) -> RequestError {
    RequestError::Refused {
        code: code_name(ErrorCode::UnknownChannel),
        reason: format!("The protocol has no channel `{channel}`."),
    }
}

fn misused(code: ErrorCode, channel: &str, kind: &str) -> RequestError {
    RequestError::Refused {
        code: code_name(code),
        reason: format!("`{channel}` is not {kind}."),
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::Bytes;
    use floti_protocol::message::StreamCredit;

    use super::*;

    const STATE: &str = "session:activity";
    const STATELESS: &str = "session:exit";
    const STREAM: &str = "session:data";

    fn sent(router: &mut Router) -> Vec<Message> {
        std::iter::from_fn(|| router.next_message()).collect()
    }

    fn waiting<T>(receiver: &mut Receiver<T>) -> Vec<T> {
        std::iter::from_fn(|| receiver.next_if(|_| true)).collect()
    }

    /// The number the last `subscribe` in `messages` gave the host.
    fn number(messages: &[Message]) -> u64 {
        messages
            .iter()
            .rev()
            .find_map(|message| match message {
                Message::Subscribe(subscribe) => Some(subscribe.subscription),
                _ => None,
            })
            .expect("a subscribe")
    }

    fn state(value: u64) -> Payload {
        Payload::from(value)
    }

    fn snapshot(subscription: u64, seq: u64) -> Message {
        Message::Snapshot(Snapshot {
            subscription,
            seq,
            state: state(seq),
        })
    }

    fn event(subscription: u64, seq: u64) -> Message {
        Message::Event(Event {
            subscription,
            seq,
            payload: state(seq),
        })
    }

    fn receive(router: &mut Router, messages: impl IntoIterator<Item = Message>) {
        for message in messages {
            router.receive(message).unwrap();
        }
    }

    #[test]
    fn events_run_on_from_the_snapshots_number_and_none_is_given_twice() {
        let mut router = Router::default();
        let (_, mut updates) = router.subscribe(STATE.to_owned(), None).unwrap();
        let on = number(&sent(&mut router));
        receive(
            &mut router,
            [snapshot(on, 7), event(on, 7), event(on, 8), event(on, 8)],
        );
        assert_eq!(
            waiting(&mut updates),
            [Update::Snapshot(state(7)), Update::Event(state(8))]
        );
    }

    #[test]
    fn a_gap_starts_over_from_a_fresh_snapshot() {
        let mut router = Router::default();
        let (_, mut updates) = router.subscribe(STATE.to_owned(), None).unwrap();
        let first = number(&sent(&mut router));
        receive(&mut router, [snapshot(first, 1), event(first, 4)]);
        let messages = sent(&mut router);
        assert!(matches!(
            messages[0],
            Message::Unsubscribe(Unsubscribe { subscription }) if subscription == first
        ));
        let second = number(&messages);
        // What was on its way for the first is not mistaken for the second's.
        receive(
            &mut router,
            [
                event(first, 5),
                snapshot(second, 5),
                event(first, 6),
                event(second, 6),
            ],
        );
        assert_eq!(
            waiting(&mut updates),
            [Update::Snapshot(state(5)), Update::Event(state(6))]
        );
    }

    #[test]
    fn a_listener_too_far_behind_starts_over_once_it_takes_more() {
        let mut router = Router::default();
        let (handle, mut updates) = router.subscribe(STATE.to_owned(), None).unwrap();
        let on = number(&sent(&mut router));
        receive(&mut router, [snapshot(on, 0)]);
        receive(
            &mut router,
            (1..=2 * EVENTS_WAITING as u64).map(|seq| event(on, seq)),
        );
        assert_eq!(waiting(&mut updates), [Update::Behind]);
        assert!(matches!(
            sent(&mut router)[..],
            [Message::Unsubscribe(Unsubscribe { subscription })] if subscription == on
        ));
        router.start(handle);
        let again = number(&sent(&mut router));
        receive(&mut router, [snapshot(again, 900)]);
        assert_eq!(waiting(&mut updates), [Update::Snapshot(state(900))]);
    }

    #[test]
    fn while_the_app_is_behind_only_the_watch_is_sent_anything_and_the_app_starts_over_after() {
        let mut router = Router::default();
        let (_, mut app) = router.subscribe(STATE.to_owned(), None).unwrap();
        let of_app = number(&sent(&mut router));
        let (_, mut exits) = router.subscribe(STATELESS.to_owned(), None).unwrap();
        let of_exits = number(&sent(&mut router));
        let (_, mut watch) = router.follow(STATE.to_owned()).unwrap();
        let of_watch = number(&sent(&mut router));
        receive(&mut router, [snapshot(of_app, 1), snapshot(of_watch, 1)]);
        waiting(&mut app);
        waiting(&mut watch);

        router.pause_app();
        let mut stopped: Vec<u64> = sent(&mut router)
            .into_iter()
            .map(|message| match message {
                Message::Unsubscribe(Unsubscribe { subscription }) => subscription,
                other => panic!("{other:?}"),
            })
            .collect();
        stopped.sort_unstable();
        assert_eq!(stopped, [of_app, of_exits]);
        receive(&mut router, [event(of_app, 2), event(of_watch, 2)]);
        assert_eq!(waiting(&mut app), []);
        assert_eq!(waiting(&mut watch), [Update::Event(state(2))]);

        // One the app asks for only now waits too.
        let (_, _late) = router.subscribe(STATE.to_owned(), None).unwrap();
        assert!(sent(&mut router).is_empty());

        router.resume_app();
        let again = sent(&mut router);
        assert_eq!(again.len(), 3);
        assert_eq!(waiting(&mut exits), [Update::Missed]);
        assert_eq!(waiting(&mut watch), []);
    }

    #[test]
    fn a_stream_is_given_its_credit_once_the_app_is_back() {
        let mut router = Router::default();
        let (stream, _incoming) = router.open_stream(STREAM.to_owned(), state(1)).unwrap();
        sent(&mut router);
        router.pause_app();
        router.taken(stream, 10);
        router.taken(stream, 5);
        assert!(sent(&mut router).is_empty());
        router.resume_app();
        assert!(matches!(
            sent(&mut router)[..],
            [Message::StreamCredit(StreamCredit { bytes: 15, .. })]
        ));
    }

    #[test]
    fn a_channel_without_state_runs_on_from_its_first_event_and_says_what_it_missed() {
        let mut router = Router::default();
        let (_, mut updates) = router.subscribe(STATELESS.to_owned(), None).unwrap();
        let on = number(&sent(&mut router));
        receive(&mut router, [event(on, 40), event(on, 41), event(on, 44)]);
        assert_eq!(
            waiting(&mut updates),
            [
                Update::Event(state(40)),
                Update::Event(state(41)),
                Update::Missed,
                Update::Event(state(44)),
            ]
        );
        assert_eq!(sent(&mut router), []);
    }

    #[test]
    fn a_key_names_the_topic_each_time_it_is_followed() {
        let mut router = Router::default();
        let key = Payload::Map(vec![(Payload::from("hostSessionId"), Payload::from(3))]);
        let (handle, _updates) = router
            .subscribe("session:conversation".to_owned(), Some(key.clone()))
            .unwrap();
        router.start(handle);
        let keys: Vec<_> = sent(&mut router)
            .into_iter()
            .filter_map(|message| match message {
                Message::Subscribe(subscribe) => Some(subscribe.key),
                _ => None,
            })
            .collect();
        assert_eq!(keys, [Some(key.clone()), Some(key)]);
    }

    #[test]
    fn a_refused_subscription_ends_with_the_hosts_reason() {
        let mut router = Router::default();
        let (_, mut updates) = router.subscribe(STATE.to_owned(), None).unwrap();
        let on = number(&sent(&mut router));
        receive(
            &mut router,
            [Message::SubscriptionError(SubscriptionError {
                subscription: on,
                channel: STATE.to_owned(),
                code: ErrorCode::MissingCapability,
                message: "It needs more.".to_owned(),
            })],
        );
        assert_eq!(
            waiting(&mut updates),
            [Update::Ended(SubscriptionEnd::Refused {
                code: "missingCapability".to_owned(),
                reason: "It needs more.".to_owned(),
            })]
        );
    }

    #[test]
    fn a_channel_of_another_kind_is_refused_here() {
        let mut router = Router::default();
        for channel in ["session:list", "nothing:here"] {
            assert!(router.subscribe(channel.to_owned(), None).is_err());
            assert!(
                router
                    .open_stream(channel.to_owned(), Payload::Null)
                    .is_err()
            );
        }
        assert_eq!(sent(&mut router), []);
    }

    fn data(stream: u64, len: usize) -> Message {
        Message::StreamData(StreamData {
            stream,
            data: Bytes(vec![0; len]),
        })
    }

    #[test]
    fn the_host_is_given_credit_only_as_the_listener_takes_bytes() {
        let mut router = Router::default();
        let (stream, _incoming) = router
            .open_stream(STREAM.to_owned(), Payload::Null)
            .unwrap();
        sent(&mut router);
        let all = usize::try_from(DEFAULT_INITIAL_CREDIT).unwrap();
        receive(&mut router, [data(stream, all)]);
        assert_eq!(sent(&mut router), []);
        assert!(router.receive(data(stream, 1)).is_err());
        router.taken(stream, 10);
        assert_eq!(
            sent(&mut router),
            [Message::StreamCredit(StreamCredit { stream, bytes: 10 })]
        );
        receive(&mut router, [data(stream, 10)]);
    }

    #[test]
    fn a_closed_stream_first_sends_what_was_written_to_it() {
        let mut router = Router::default();
        let (stream, _incoming) = router
            .open_stream(STREAM.to_owned(), Payload::Null)
            .unwrap();
        sent(&mut router);
        let credit = usize::try_from(DEFAULT_INITIAL_CREDIT).unwrap();
        assert!(router.write(stream, &vec![1; credit + 5]));
        router.close_stream(stream);
        assert!(!router.write(stream, &[1]));
        let before: usize = sent(&mut router).iter().map(data_len).sum();
        assert_eq!(before, credit);
        // Output still on its way is nobody's.
        receive(
            &mut router,
            [
                data(stream, 3),
                Message::StreamCredit(StreamCredit { stream, bytes: 5 }),
            ],
        );
        let after = sent(&mut router);
        assert_eq!(data_len(&after[0]), 5);
        assert_eq!(
            after[1..],
            [Message::StreamClose(StreamClose {
                stream,
                reason: None
            })]
        );
    }

    fn data_len(message: &Message) -> usize {
        match message {
            Message::StreamData(data) => data.data.len(),
            _ => 0,
        }
    }

    #[test]
    fn the_connections_end_reaches_everyone_waiting() {
        let mut router = Router::default();
        let mut answered = router.request("session:list".to_owned(), Payload::Null);
        let (_, mut updates) = router.subscribe(STATE.to_owned(), None).unwrap();
        let (_, mut incoming) = router
            .open_stream(STREAM.to_owned(), Payload::Null)
            .unwrap();
        router.end();
        assert!(matches!(
            answered.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        ));
        assert_eq!(
            waiting(&mut updates),
            [Update::Ended(SubscriptionEnd::ConnectionClosed)]
        );
        assert_eq!(
            waiting(&mut incoming),
            [Incoming::Ended(StreamEnd::ConnectionClosed)]
        );
    }
}
