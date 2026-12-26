//! Credit-based flow control for byte streams.
//!
//! A slow phone on a bad connection must never stall the host or another
//! client. So each stream's receiver grants credit in bytes, and its sender
//! sends at most that much, holding the rest until more is granted. A sender
//! that goes past its credit has broken the protocol. Streams are independent
//! of each other and of requests: one stream out of credit holds back only its
//! own bytes.

use std::collections::{BTreeMap, VecDeque};

use crate::bytes::Bytes;
use crate::error::ProtocolError;
use crate::message::{Message, StreamCredit, StreamData, TerminalHistory, TerminalState};

/// Credit each direction of a new stream starts with: 256 KiB.
pub const DEFAULT_INITIAL_CREDIT: u64 = 256 * 1024;

/// The largest `streamData` an [`Outbox`] sends at once, so one busy stream
/// cannot fill a frame the others are waiting behind.
pub const MAX_DATA_CHUNK: usize = 64 * 1024;

/// The sending side of one stream.
#[derive(Debug)]
pub struct CreditSender {
    stream: u64,
    credit: u64,
    held: VecDeque<u8>,
    /// How many of the bytes at the front of `held` are a fill
    /// ([`Self::write_fill`]).
    fill: usize,
    /// How many bytes of data have been sent.
    sent: u64,
    /// What a followed terminal's client is told, each with how many bytes of
    /// data go before it.
    states: VecDeque<(u64, TerminalState)>,
    /// A followed terminal's history, which goes between its data.
    history: VecDeque<u8>,
    /// Whether the history goes next, where both it and data wait.
    history_next: bool,
}

impl CreditSender {
    pub fn new(stream: u64, initial_credit: u64) -> Self {
        Self {
            stream,
            credit: initial_credit,
            held: VecDeque::new(),
            fill: 0,
            sent: 0,
            states: VecDeque::new(),
            history: VecDeque::new(),
            history_next: false,
        }
    }

    pub fn stream(&self) -> u64 {
        self.stream
    }

    /// Credit left: how many bytes may still be sent.
    pub fn credit(&self) -> u64 {
        self.credit
    }

    /// Bytes waiting for credit.
    pub fn held(&self) -> usize {
        self.held.len()
    }

    /// How far behind its receiver is: the bytes waiting for credit, less what
    /// is left of a fill. A fill is as long as the terminal's history is and
    /// says nothing of how fast its receiver takes output.
    pub fn behind_by(&self) -> usize {
        self.held.len() - self.fill
    }

    /// Whether everything queued has been sent.
    pub fn is_empty(&self) -> bool {
        self.held.is_empty() && self.states.is_empty() && self.history.is_empty()
    }

    /// Queues the bytes that bring a terminal's client up to date, before any
    /// output is queued after them.
    pub fn write_fill(&mut self, bytes: &[u8]) {
        debug_assert_eq!(self.held.len(), self.fill, "a fill goes before output");
        self.held.extend(bytes);
        self.fill = self.held.len();
    }

    /// Queues what a followed terminal's client is told, after the data queued
    /// so far and before any queued later. It takes no credit. Where only who
    /// answers has changed since the last, that one is brought up to date.
    pub fn write_state(&mut self, state: TerminalState) {
        let at = self.sent + self.held.len() as u64;
        if state.fill.is_none()
            && let Some((last_at, last)) = self.states.back_mut()
            && *last_at == at
            && last.position == state.position
            && (last.cols, last.rows) == (state.cols, state.rows)
        {
            last.answers = state.answers;
            return;
        }
        self.states.push_back((at, state));
    }

    /// How many states wait for the data before them.
    pub fn states_waiting(&self) -> usize {
        self.states.len()
    }

    /// Queues a followed terminal's history, sent in turns with the data once
    /// the fill has gone.
    pub fn write_history(&mut self, bytes: Vec<u8>) {
        self.history = bytes.into();
    }

    /// Queues bytes to send.
    pub fn write(&mut self, bytes: &[u8]) {
        self.held.extend(bytes);
    }

    /// Drops everything waiting to be sent, for a receiver that fell so far
    /// behind that what it has not taken is no longer worth sending. The
    /// credit left is kept.
    pub fn discard(&mut self) {
        self.held = VecDeque::new();
        self.fill = 0;
        self.states.clear();
        self.history = VecDeque::new();
    }

    /// Adds credit the receiver granted.
    pub fn grant(&mut self, bytes: u64) {
        self.credit = self.credit.saturating_add(bytes);
    }

    fn allowed(&self, max: usize) -> usize {
        usize::try_from(self.credit).unwrap_or(usize::MAX).min(max)
    }

    /// The next message on the stream, with at most `max` bytes in it, or
    /// `None` when nothing can be sent.
    pub fn next_message(&mut self, max: usize) -> Option<Message> {
        if self.states.front().is_some_and(|(at, _)| *at == self.sent) {
            return self
                .states
                .pop_front()
                .map(|(_, state)| Message::TerminalState(state));
        }
        if self.fill == 0
            && (self.history_next || self.held.is_empty())
            && let Some(history) = self.next_history(max)
        {
            self.history_next = false;
            return Some(Message::TerminalHistory(history));
        }
        let data = self.next_data(max)?;
        self.history_next = true;
        Some(Message::StreamData(data))
    }

    fn next_history(&mut self, max: usize) -> Option<TerminalHistory> {
        let len = self.history.len().min(self.allowed(max));
        if len == 0 {
            return None;
        }
        self.credit -= len as u64;
        let data: Vec<u8> = self.history.drain(..len).collect();
        Some(TerminalHistory {
            stream: self.stream,
            data: Bytes(data),
            last: self.history.is_empty(),
        })
    }

    /// The next `streamData`, at most `max` bytes, never more than the credit
    /// left and never past a state that goes first, or `None` when no data can
    /// be sent.
    pub fn next_data(&mut self, max: usize) -> Option<StreamData> {
        let before_state = self.states.front().map_or(usize::MAX, |(at, _)| {
            usize::try_from(at - self.sent).unwrap_or(usize::MAX)
        });
        let len = self.held.len().min(self.allowed(max)).min(before_state);
        if len == 0 {
            return None;
        }
        self.credit -= len as u64;
        self.sent += len as u64;
        self.fill = self.fill.saturating_sub(len);
        let data: Vec<u8> = self.held.drain(..len).collect();
        Some(StreamData {
            stream: self.stream,
            data: Bytes(data),
        })
    }
}

/// The receiving side of one stream.
#[derive(Debug)]
pub struct CreditReceiver {
    stream: u64,
    credit: u64,
}

impl CreditReceiver {
    pub fn new(stream: u64, initial_credit: u64) -> Self {
        Self {
            stream,
            credit: initial_credit,
        }
    }

    /// Credit the sender still has.
    pub fn credit(&self) -> u64 {
        self.credit
    }

    /// Takes data off the credit, or refuses data beyond it.
    pub fn accept(&mut self, data: &StreamData) -> Result<(), ProtocolError> {
        self.take(data.stream, data.data.len() as u64)
    }

    /// Takes a piece of a followed terminal's history off the credit, as
    /// [`Self::accept`] does data.
    pub fn accept_history(&mut self, history: &TerminalHistory) -> Result<(), ProtocolError> {
        self.take(history.stream, history.data.len() as u64)
    }

    fn take(&mut self, stream: u64, len: u64) -> Result<(), ProtocolError> {
        if stream != self.stream {
            return Err(ProtocolError::UnknownStream(stream));
        }
        if len > self.credit {
            return Err(ProtocolError::CreditExceeded {
                stream: self.stream,
                len,
                credit: self.credit,
            });
        }
        self.credit -= len;
        Ok(())
    }

    /// Grants the sender `bytes` more: the message to send it.
    pub fn grant(&mut self, bytes: u64) -> StreamCredit {
        self.credit = self.credit.saturating_add(bytes);
        StreamCredit {
            stream: self.stream,
            bytes,
        }
    }
}

/// Everything one side has to send on a connection, in the order it may go.
///
/// Messages other than stream data (responses, events, credit) are never held
/// back by credit and go first. Stream data goes round-robin among the streams
/// that have both bytes and credit.
#[derive(Debug, Default)]
pub struct Outbox {
    messages: VecDeque<Message>,
    streams: BTreeMap<u64, CreditSender>,
    /// The stream that sent last, so the next turn starts after it.
    last_stream: Option<u64>,
}

impl Outbox {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a message that is not stream data.
    pub fn push(&mut self, message: Message) {
        self.messages.push_back(message);
    }

    pub fn open_stream(&mut self, stream: u64, initial_credit: u64) {
        self.streams
            .insert(stream, CreditSender::new(stream, initial_credit));
    }

    pub fn close_stream(&mut self, stream: u64) -> Option<CreditSender> {
        self.streams.remove(&stream)
    }

    pub fn stream(&self, stream: u64) -> Option<&CreditSender> {
        self.streams.get(&stream)
    }

    /// The sending side of `stream`, to queue what it is to send.
    pub fn sender(&mut self, stream: u64) -> Result<&mut CreditSender, ProtocolError> {
        self.streams
            .get_mut(&stream)
            .ok_or(ProtocolError::UnknownStream(stream))
    }

    pub fn write(&mut self, stream: u64, bytes: &[u8]) -> Result<(), ProtocolError> {
        self.sender(stream)?.write(bytes);
        Ok(())
    }

    /// Drops everything `stream` holds; see [`CreditSender::discard`].
    pub fn discard(&mut self, stream: u64) -> Result<(), ProtocolError> {
        self.sender(stream)?.discard();
        Ok(())
    }

    /// Applies credit the peer granted.
    pub fn grant(&mut self, credit: &StreamCredit) -> Result<(), ProtocolError> {
        self.streams
            .get_mut(&credit.stream)
            .ok_or(ProtocolError::UnknownStream(credit.stream))?
            .grant(credit.bytes);
        Ok(())
    }

    /// The next message that may be sent now, or `None` when everything left
    /// is waiting for credit.
    pub fn next_message(&mut self) -> Option<Message> {
        if let Some(message) = self.messages.pop_front() {
            return Some(message);
        }
        let after = self.last_stream;
        let order = self
            .streams
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|last| *id > last))
            .chain(
                self.streams
                    .keys()
                    .copied()
                    .filter(|id| after.is_some_and(|last| *id <= last)),
            )
            .collect::<Vec<_>>();
        for id in order {
            if let Some(message) = self
                .streams
                .get_mut(&id)
                .and_then(|sender| sender.next_message(MAX_DATA_CHUNK))
            {
                self.last_stream = Some(id);
                return Some(message);
            }
        }
        None
    }

    /// Everything that may be sent now.
    pub fn drain(&mut self) -> Vec<Message> {
        std::iter::from_fn(|| self.next_message()).collect()
    }
}
