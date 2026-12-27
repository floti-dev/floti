//! What phones are told of the sessions, and once: a pure state machine over
//! what each session was last known to do and what it does now. Time comes in
//! as a number, so a test steps it.
//!
//! How much is told of a session is its [`NotifyLevel`], looked up as it is
//! told; what a lower one leaves out goes at once ([`Rules::levels_changed`]).
//!
//! - *Needs you*, when it starts to wait. It waits
//!   [`PROMPT_WAIT_MS`] for the prompt it waits on, then goes without; a
//!   prompt that comes after that is told as more of the same.
//! - *Finished*, when its turn is over and nothing it started runs any more,
//!   unless its agent wrote to the user in that turn: one event is one
//!   notification. Where something runs on for [`BEHIND_WAIT_MS`] it is told
//!   then, as waiting on that, and its end is no news: what never ends keeps no
//!   news from the user. It waits [`TEXT_WAIT_MS`] for the turn's last text to be
//!   in its agent's record, then goes without.
//! - *Message*, what its agent writes to the user itself ([`Rules::write`]).
//!   It stands beside the others and none of them ends it. A runaway loop is
//!   stopped at [`WRITES`].
//! - *Needs you* again, when its program crashed ([`Rules::crashed`]). It
//!   stands until the conversation runs in another session.
//! - *Gone*, to the phones that were told, when it does something else or
//!   ends.
//!
//! What was already so when the host started is not told. Which phones there
//! are to tell is asked at the moment of telling ([`Look`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use floti_protocol::channels::common::NotifyLevel;
use floti_protocol::channels::sessions::SessionPrompt;
use floti_protocol::noise::PublicKey;
use floti_protocol::push::{PUSH_VERSION, PushKind, PushMessage, PushPrompt};
use floti_protocol::{BackendId, Bytes};

use super::words;

/// How long a wait is held back for the prompt it is about.
pub const PROMPT_WAIT_MS: u64 = 1_500;
/// How long the end of a turn is held back for its last text.
pub const TEXT_WAIT_MS: u64 = 2_000;
/// How long after the end of its turn a session is told of though something it
/// started still runs.
pub const BEHIND_WAIT_MS: u64 = 600_000;
/// How many messages an agent may write in how long.
pub const WRITES: [(usize, u64); 2] = [(10, 60_000), (100, 3_600_000)];

/// Phones, by the keys their devices proved.
pub type Phones = BTreeSet<PublicKey>;

/// What a session does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Working,
    /// At its prompt with something it started still running. Its turn has
    /// ended, and it works again only in a new one.
    Behind,
    Waiting,
    Idle,
    Failing,
}

impl Doing {
    /// It is at its prompt, its turn over.
    fn rests(self) -> bool {
        matches!(self, Self::Idle | Self::Behind)
    }
}

/// One running session as a pass found it.
#[derive(Clone, PartialEq, Eq)]
pub struct Now {
    pub id: u64,
    /// `None` when that is not known.
    pub doing: Option<Doing>,
    /// Since when, in epoch milliseconds.
    pub since: Option<u64>,
    pub prompt: Option<SessionPrompt>,
    /// What it waits on, in its agent's words.
    pub waiting_for: Option<String>,
}

/// Which session it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    pub name: String,
    pub agent: BackendId,
    /// The last name of its folder's path.
    pub folder: String,
    /// How much of it is told.
    pub level: NotifyLevel,
    /// Its agent's record of what is said can be read.
    pub read: bool,
}

impl Who {
    fn tells(&self, kind: PushKind) -> bool {
        match self.level {
            NotifyLevel::Every => true,
            NotifyLevel::NeedsMe => kind != PushKind::Finished,
            NotifyLevel::Off => false,
        }
    }
}

/// Why what an agent wrote was not sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsent {
    /// It is no session anybody is told of.
    NoSession,
    /// The user has notifications off for it.
    Off,
    NoPhone,
    /// Its user is at a computer, and did not ask to be told of this.
    AtComputer,
    /// It has written too many: not before this many milliseconds from now.
    TooMany(u64),
}

/// Whether the registered `phones` are told of sessions while `last` is the
/// device Floti was last used on: when it is one of them, or nobody has used
/// Floti on any yet. While it is a computer, only `from_computer`, which is
/// the user's setting.
pub fn reaches(last: Option<&PublicKey>, phones: &Phones, from_computer: bool) -> bool {
    from_computer || last.is_none_or(|device| phones.contains(device))
}

/// What the rules ask as they tell something.
pub trait Look {
    /// The phones to tell of `session`: every registered one that does not
    /// have it open on its screen, and none while [`reaches`] says so.
    fn phones(&self, session: u64) -> Phones;
    /// What [`reaches`] says now.
    fn reaches(&self) -> bool;
    /// Which session it is; `None` for what nobody is told of, such as a
    /// command an agent runs.
    fn who(&self, session: u64) -> Option<Who>;
    /// Whether what was said in `session`, which has ended, goes on in one
    /// that runs.
    fn resumed(&self, session: u64) -> bool;
}

/// What is to be done.
#[derive(Clone, PartialEq, Eq)]
pub enum Order {
    Tell {
        to: Phones,
        message: Say,
    },
    /// Find the last text of a turn that began at `from` and give it to
    /// [`Rules::text`] with `turn`, by `until`.
    Read {
        session: u64,
        turn: u64,
        from: u64,
        until: u64,
    },
}

/// A message before it is given its id.
#[derive(Clone, PartialEq, Eq)]
pub struct Say {
    pub session: u64,
    pub who: Who,
    pub kind: PushKind,
    pub at_ms: u64,
    pub text: Option<String>,
    pub prompt: Option<PushPrompt>,
}

impl Say {
    pub fn message(self, id: Bytes) -> PushMessage {
        PushMessage {
            v: PUSH_VERSION,
            id,
            at_ms: self.at_ms,
            session: self.session,
            name: self.who.name,
            agent: self.who.agent,
            folder: self.who.folder,
            kind: self.kind,
            text: self.text,
            cut: false,
            prompt: self.prompt,
        }
    }
}

/// What a session was last known to do, and what was told of it.
struct Mark {
    now: Now,
    /// It ran when the host started, and what it did then was not known yet.
    unseen: bool,
    /// When the turn it is in began, or the last one it was in.
    began: u64,
    /// When what it does now began, by the messages' clock: each change has a
    /// higher one than the one before.
    at: u64,
    /// Counts what it did, so a text that comes late finds the turn it ended.
    turn: u64,
    /// What is held back, and until when.
    held: Option<(PushKind, u64)>,
    /// When its last turn was seen to end.
    rested: u64,
    /// Its turn is over, which is told once nothing it started runs, or at
    /// [`Mark::late`].
    owes: bool,
    told: Option<Told>,
}

struct Told {
    kind: PushKind,
    who: Who,
    to: Phones,
}

/// Every running session the host knows.
#[derive(Default)]
pub struct Rules {
    /// When the first pass was.
    started: Option<u64>,
    /// When the last pass was.
    looked: u64,
    marks: BTreeMap<u64, Mark>,
    /// The sessions whose crash was told, until they are resumed.
    crashed: BTreeMap<u64, Mark>,
    /// The latest that a session which ended did anything, by the messages'
    /// clock.
    ended: u64,
    /// When each session's agent wrote to the user, as many as a limit looks
    /// back on.
    written: BTreeMap<u64, VecDeque<u64>>,
}

impl Rules {
    /// Takes in all running sessions as they are at `at`.
    pub fn observe(&mut self, sessions: Vec<Now>, at: u64, look: &dyn Look) -> Vec<Order> {
        let mut orders = Vec::new();
        let first = self.started.is_none();
        let started = *self.started.get_or_insert(at);
        let running: BTreeSet<u64> = sessions.iter().map(|now| now.id).collect();
        let ended = &mut self.ended;
        self.marks.retain(|id, mark| {
            let runs = running.contains(id);
            if !runs {
                mark.stamp(at);
                mark.over(&mut orders);
                *ended = mark.at.max(*ended);
            }
            runs
        });
        self.crashed.retain(|id, mark| {
            let resumed = look.resumed(*id);
            if resumed {
                mark.stamp(at);
                mark.over(&mut orders);
            }
            !resumed
        });
        self.written.retain(|id, _| running.contains(id));
        for now in sessions {
            // Read before it crashed.
            if self.crashed.contains_key(&now.id) {
                continue;
            }
            let Some(mark) = self.marks.get_mut(&now.id) else {
                let mut mark = Mark::new(now, self.looked, at);
                mark.unseen = first && mark.now.doing.is_none();
                if !first && mark.now.doing == Some(Doing::Waiting) {
                    mark.news(PushKind::NeedsYou, at, look, &mut orders);
                }
                self.marks.insert(mark.now.id, mark);
                continue;
            };
            // One nothing is known of for now is as it was last known.
            let Some(doing) = now.doing else {
                continue;
            };
            if goes_on(&mark.now, &now) {
                mark.go_on(now, look, &mut orders);
                if doing == Doing::Behind
                    && at < mark.late()
                    && matches!(mark.held, Some((PushKind::Finished, _)))
                {
                    mark.held = None;
                    mark.owes = true;
                }
                if doing == Doing::Idle && std::mem::take(&mut mark.owes) {
                    mark.stamp(at);
                    mark.news(PushKind::Finished, at, look, &mut orders);
                }
                continue;
            }
            let was = mark.now.doing;
            if !doing.rests() && !matches!(was, Some(Doing::Working | Doing::Waiting)) {
                mark.began = now.since.unwrap_or(self.looked);
            }
            let already =
                std::mem::take(&mut mark.unseen) && now.since.is_none_or(|since| since < started);
            let news = match doing {
                Doing::Waiting if !already => Some(PushKind::NeedsYou),
                // From waiting to rest, the person who was asked broke it off.
                Doing::Idle | Doing::Behind if was == Some(Doing::Working) => {
                    Some(PushKind::Finished)
                }
                _ => None,
            };
            mark.now = now;
            mark.turn += 1;
            mark.held = None;
            mark.stamp(at);
            // A message counts for the turn it was written in, though the
            // turn was seen to begin only after it.
            let wrote = self.written.get(&mark.now.id).and_then(VecDeque::back);
            let news = news.filter(|kind| {
                *kind != PushKind::Finished || wrote.is_none_or(|wrote| *wrote < mark.began)
            });
            if doing.rests() {
                mark.rested = at;
            }
            mark.owes = doing == Doing::Behind && news.is_some();
            match news.filter(|_| !mark.owes) {
                Some(kind) => mark.news(kind, at, look, &mut orders),
                None => mark.over(&mut orders),
            }
        }
        self.looked = at;
        orders
    }

    /// `session`'s program exited by itself with `code`, a failure. A pass may
    /// have found it gone already.
    pub fn crashed(&mut self, session: u64, code: i32, at: u64, look: &dyn Look) -> Vec<Order> {
        let mut orders = Vec::new();
        let now = Now {
            id: session,
            doing: Some(Doing::Failing),
            since: None,
            prompt: None,
            waiting_for: Some(words::crashed(code)),
        };
        let mut mark = match self.marks.remove(&session) {
            Some(mark) => Mark { now, ..mark },
            None => Mark::new(now, at, self.ended),
        };
        mark.stamp(at);
        mark.tell(PushKind::NeedsYou, None, look, &mut orders);
        if mark.told.is_some() {
            self.crashed.insert(session, mark);
        }
        orders
    }

    /// How much is told of some session changed: what is not wanted any more
    /// goes, and what was left out before is not told now.
    pub fn levels_changed(&mut self, at: u64, look: &dyn Look) -> Vec<Order> {
        let mut orders = Vec::new();
        for mark in self.marks.values_mut().chain(self.crashed.values_mut()) {
            let Some(told) = &mark.told else { continue };
            if (look.who(mark.now.id)).is_none_or(|who| !who.tells(told.kind)) {
                mark.stamp(at);
                mark.over(&mut orders);
            }
        }
        orders
    }

    /// `session`'s agent writes `text` to its user, on all of `to`: a phone
    /// that has the session open knows to show nothing. What the user `asked`
    /// to be told of goes there wherever they are.
    ///
    /// # Errors
    ///
    /// Why it is not sent. It counts toward no limit then.
    pub fn write(
        &mut self,
        session: u64,
        text: String,
        asked: bool,
        to: Phones,
        at: u64,
        look: &dyn Look,
    ) -> Result<Vec<Order>, Unsent> {
        let who = look.who(session).ok_or(Unsent::NoSession)?;
        if !who.tells(PushKind::Message) {
            return Err(Unsent::Off);
        }
        if to.is_empty() {
            return Err(Unsent::NoPhone);
        }
        if !asked && !look.reaches() {
            return Err(Unsent::AtComputer);
        }
        let written = self.written.entry(session).or_default();
        let again = WRITES.into_iter().filter_map(|(most, within)| {
            let first = written.len().checked_sub(most)?;
            Some(written[first] + within)
        });
        if let Some(again) = again.max().filter(|again| *again > at) {
            return Err(Unsent::TooMany(again - at));
        }
        // Each is later than the one before, by the messages' clock.
        let at_ms = written.back().map_or(at, |last| at.max(last + 1));
        written.push_back(at_ms);
        if written.len() > WRITES[1].0 {
            written.pop_front();
        }
        let mut orders = Vec::new();
        // The end of its turn is this one now.
        if let Some(mark) = self.marks.get_mut(&session) {
            mark.owes = false;
            if matches!(mark.held, Some((PushKind::Finished, _))) {
                mark.held = None;
                mark.over(&mut orders);
            }
        }
        let message = Say {
            session,
            who,
            kind: PushKind::Message,
            at_ms,
            text: Some(text),
            prompt: None,
        };
        orders.push(Order::Tell { to, message });
        Ok(orders)
    }

    /// When something held back goes as it is, if anything is.
    pub fn due(&self) -> Option<u64> {
        self.marks
            .values()
            .flat_map(|mark| {
                let held = mark.held.map(|(_, until)| until);
                [held, mark.owes.then(|| mark.late())]
            })
            .flatten()
            .min()
    }

    /// Lets go what was held back until `at` or before.
    pub fn tick(&mut self, at: u64, look: &dyn Look) -> Vec<Order> {
        let mut orders = Vec::new();
        for mark in self.marks.values_mut() {
            if let Some((kind, until)) = mark.held
                && until <= at
            {
                mark.tell(kind, None, look, &mut orders);
            }
            if mark.owes && mark.late() <= at {
                mark.owes = false;
                mark.stamp(at);
                mark.news(PushKind::Finished, at, look, &mut orders);
            }
        }
        orders
    }

    /// The last text of the turn an [`Order::Read`] named.
    pub fn text(&mut self, session: u64, turn: u64, text: String, look: &dyn Look) -> Vec<Order> {
        let mut orders = Vec::new();
        if let Some(mark) = self.marks.get_mut(&session)
            && mark.turn == turn
            && matches!(mark.held, Some((PushKind::Finished, _)))
        {
            mark.tell(PushKind::Finished, Some(text), look, &mut orders);
        }
        orders
    }
}

impl Mark {
    fn new(now: Now, looked: u64, at: u64) -> Self {
        Self {
            unseen: false,
            began: now.since.unwrap_or(looked),
            at,
            turn: 0,
            held: None,
            rested: at,
            owes: false,
            told: None,
            now,
        }
    }

    /// When the end of its turn is told though something still runs.
    fn late(&self) -> u64 {
        self.rested + BEHIND_WAIT_MS
    }

    /// It does something else from `at` on.
    fn stamp(&mut self, at: u64) {
        self.at = at.max(self.at + 1);
    }

    /// `now` is more of what it did before.
    fn go_on(&mut self, now: Now, look: &dyn Look, orders: &mut Vec<Order>) {
        let since = now.since.or(self.now.since);
        let more = self.now.prompt.is_none() && now.prompt.is_some();
        // A prompt that is not shown for a moment is the same one after.
        let prompt = now.prompt.clone().or_else(|| self.now.prompt.take());
        self.now = Now {
            since,
            prompt,
            ..now
        };
        if !more {
            return;
        }
        if self.held.is_some() {
            self.tell(PushKind::NeedsYou, None, look, orders);
        } else if let Some(told) = &self.told {
            // At the same time as what it adds to, which it takes the place of.
            let to: Phones = told
                .to
                .intersection(&look.phones(self.now.id))
                .copied()
                .collect();
            if !to.is_empty() {
                let message = self.say(PushKind::NeedsYou, told.who.clone(), None);
                orders.push(Order::Tell { to, message });
            }
        }
    }

    /// There is `kind` to tell, now or once it is whole.
    fn news(&mut self, kind: PushKind, at: u64, look: &dyn Look, orders: &mut Vec<Order>) {
        let id = self.now.id;
        // With nobody to tell, nothing is waited for or read.
        let who = (!look.phones(id).is_empty())
            .then(|| look.who(id))
            .flatten();
        let until = match (kind, &who) {
            (PushKind::NeedsYou, Some(_)) if self.now.prompt.is_none() => at + PROMPT_WAIT_MS,
            (PushKind::Finished, Some(who)) if who.tells(kind) && who.read => {
                let until = at + TEXT_WAIT_MS;
                orders.push(Order::Read {
                    session: id,
                    turn: self.turn,
                    from: self.began,
                    until,
                });
                until
            }
            _ => return self.tell(kind, None, look, orders),
        };
        self.held = Some((kind, until));
    }

    /// Tells `kind` now, in the place of whatever was told before.
    fn tell(
        &mut self,
        kind: PushKind,
        text: Option<String>,
        look: &dyn Look,
        orders: &mut Vec<Order>,
    ) {
        self.held = None;
        let to = look.phones(self.now.id);
        let who = (!to.is_empty())
            .then(|| look.who(self.now.id))
            .flatten()
            .filter(|who| who.tells(kind));
        let Some(who) = who else {
            return self.over(orders);
        };
        if let Some(told) = &mut self.told {
            told.to = &told.to - &to;
        }
        self.over(orders);
        let message = self.say(kind, who.clone(), text);
        self.told = Some(Told {
            kind,
            who,
            to: to.clone(),
        });
        orders.push(Order::Tell { to, message });
    }

    /// What was told of it is over.
    fn over(&mut self, orders: &mut Vec<Order>) {
        if let Some(Told { who, to, .. }) = self.told.take()
            && !to.is_empty()
        {
            let message = self.say(PushKind::Gone, who, None);
            orders.push(Order::Tell { to, message });
        }
    }

    fn say(&self, kind: PushKind, who: Who, text: Option<String>) -> Say {
        let prompt = (self.now.prompt.as_ref()).filter(|_| kind == PushKind::NeedsYou);
        let text = match kind {
            PushKind::NeedsYou => Some(prompt.map_or_else(
                || words::waits_on(self.now.waiting_for.as_deref()),
                words::asks,
            )),
            PushKind::Finished if self.now.doing == Some(Doing::Behind) => {
                Some(words::behind(text.as_deref()))
            }
            PushKind::Finished | PushKind::Message => text,
            PushKind::Gone => None,
        };
        Say {
            session: self.now.id,
            who,
            kind,
            at_ms: self.at,
            text,
            prompt: prompt.map(|prompt| PushPrompt {
                id: prompt.id.clone(),
                action: prompt.action,
                answers: prompt.answers.clone(),
            }),
        }
    }
}

/// Whether `now` is the same turn, wait or rest as `before`, and not another
/// of its kind. What runs on behind a turn, and its end, are of the same rest.
fn goes_on(before: &Now, now: &Now) -> bool {
    let same_time = match (before.since, now.since) {
        (Some(before), Some(now)) => before == now,
        _ => true,
    };
    let rests = |now: &Now| now.doing.is_some_and(Doing::rests);
    (before.doing == now.doing || rests(before) && rests(now))
        && match (now.doing, &before.prompt, &now.prompt) {
            (Some(Doing::Waiting), Some(before), Some(now)) => before.id == now.id,
            (Some(Doing::Waiting), _, _) => same_time,
            _ => true,
        }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use floti_protocol::channels::sessions::{PromptAction, PromptAnswer};

    use super::*;

    const ID: u64 = 1;

    fn phone(number: u8) -> PublicKey {
        PublicKey::from_bytes([number; 32])
    }

    /// The phones there are, and what the session is.
    struct World {
        rules: Rules,
        at: u64,
        phones: Phones,
        /// Floti was last used on a computer.
        away: bool,
        who: Option<Who>,
        resumed: bool,
        asked: RefCell<usize>,
    }

    impl Look for World {
        fn phones(&self, _session: u64) -> Phones {
            let phones = self.phones.clone();
            if self.away { Phones::new() } else { phones }
        }

        fn reaches(&self) -> bool {
            !self.away
        }

        fn who(&self, _session: u64) -> Option<Who> {
            *self.asked.borrow_mut() += 1;
            self.who.clone()
        }

        fn resumed(&self, _session: u64) -> bool {
            self.resumed
        }
    }

    impl World {
        /// One session, doing `doing` as the host starts, and two phones.
        fn new(doing: Option<Doing>) -> Self {
            let mut world = Self {
                rules: Rules::default(),
                at: 10_000,
                phones: Phones::from([phone(1), phone(2)]),
                away: false,
                who: Some(Who {
                    name: "checkout".to_owned(),
                    agent: BackendId::claude_code(),
                    folder: "shop".to_owned(),
                    level: NotifyLevel::Every,
                    read: true,
                }),
                resumed: false,
                asked: RefCell::default(),
            };
            assert!(world.sees(now(doing, 1)).is_empty(), "told at the start");
            world
        }

        fn step(&mut self, orders: impl FnOnce(&mut Rules, u64, &Self) -> Vec<Order>) -> Vec<Said> {
            let mut rules = std::mem::take(&mut self.rules);
            let orders = orders(&mut rules, self.at, self);
            self.rules = rules;
            orders.into_iter().map(Said::from).collect()
        }

        /// A pass, a second after the last.
        fn passes(&mut self, sessions: Vec<Now>) -> Vec<Said> {
            self.at += 1_000;
            self.step(|rules, at, look| rules.observe(sessions, at, look))
        }

        fn sees(&mut self, now: Now) -> Vec<Said> {
            self.passes(vec![now])
        }

        /// The clock stands where what is held back is due.
        fn waits(&mut self) -> Vec<Said> {
            let due = self.rules.due().expect("something is held back");
            self.at = due - 1;
            assert!(self.step(|rules, at, look| rules.tick(at, look)).is_empty());
            self.at = due;
            self.step(|rules, at, look| rules.tick(at, look))
        }

        /// The session's program exits by itself with `code`.
        fn crashes(&mut self, code: i32) -> Vec<Said> {
            self.step(|rules, at, look| rules.crashed(ID, code, at, look))
        }

        /// The user chooses `level`.
        fn level(&mut self, level: NotifyLevel) -> Vec<Said> {
            self.who.as_mut().unwrap().level = level;
            self.step(|rules, at, look| rules.levels_changed(at, look))
        }

        /// The session's agent writes to the user.
        fn writes(&mut self, text: &str) -> Result<Vec<Said>, Unsent> {
            self.writes_as(false, text)
        }

        /// It does, as its user `asked` it to or not.
        fn writes_as(&mut self, asked: bool, text: &str) -> Result<Vec<Said>, Unsent> {
            let mut unsent = None;
            let said = self.step(|rules, at, look| {
                let sent = rules.write(ID, text.to_owned(), asked, look.phones.clone(), at, look);
                sent.unwrap_or_else(|why| {
                    unsent = Some(why);
                    Vec::new()
                })
            });
            unsent.map_or(Ok(said), Err)
        }

        fn text(&mut self, turn: u64, text: &str) -> Vec<Said> {
            self.step(|rules, _, look| rules.text(ID, turn, text.to_owned(), look))
        }
    }

    /// An order, as short as a test reads it.
    #[derive(Debug, PartialEq, Eq)]
    enum Said {
        Tell(Vec<u8>, PushKind, Option<String>),
        Read { turn: u64, from: u64 },
    }

    impl From<Order> for Said {
        fn from(order: Order) -> Self {
            match order {
                Order::Tell { to, message } => Self::Tell(
                    to.iter().map(|phone| phone.as_bytes()[0]).collect(),
                    message.kind,
                    message.text,
                ),
                Order::Read { turn, from, .. } => Self::Read { turn, from },
            }
        }
    }

    fn told(to: &[u8], kind: PushKind, text: Option<&str>) -> Vec<Said> {
        vec![Said::Tell(to.to_vec(), kind, text.map(str::to_owned))]
    }

    fn needs_you(text: &str) -> Vec<Said> {
        told(&[1, 2], PushKind::NeedsYou, Some(text))
    }

    fn message(text: &str) -> Vec<Said> {
        told(&[1, 2], PushKind::Message, Some(text))
    }

    fn gone() -> Vec<Said> {
        told(&[1, 2], PushKind::Gone, None)
    }

    fn now(doing: Option<Doing>, since: u64) -> Now {
        Now {
            id: ID,
            doing,
            since: Some(since),
            prompt: None,
            waiting_for: (doing == Some(Doing::Waiting)).then(|| "question".to_owned()),
        }
    }

    fn does(doing: Doing, since: u64) -> Now {
        now(Some(doing), since)
    }

    fn asks(prompt: &str, since: u64) -> Now {
        Now {
            prompt: Some(SessionPrompt {
                id: prompt.to_owned(),
                action: PromptAction::Run,
                tool: "Bash".to_owned(),
                text: format!("do {prompt}"),
                description: None,
                edits: None,
                answers: vec![PromptAnswer::AllowOnce, PromptAnswer::Deny],
            }),
            ..does(Doing::Waiting, since)
        }
    }

    #[test]
    fn the_end_of_a_turn_is_told_once_with_its_last_text_and_goes_as_work_goes_on() {
        let mut world = World::new(Some(Doing::Idle));
        assert!(world.sees(does(Doing::Working, 500)).is_empty());
        let read = world.sees(does(Doing::Idle, 900));
        assert_eq!(read, [Said::Read { turn: 2, from: 500 }]);
        assert!(world.text(1, "of another turn").is_empty());
        let finished = told(&[1, 2], PushKind::Finished, Some("All green."));
        assert_eq!(world.text(2, "All green."), finished);
        assert!(world.text(2, "All green.").is_empty());
        assert_eq!(world.rules.due(), None);
        assert!(world.sees(does(Doing::Idle, 900)).is_empty());
        assert_eq!(world.sees(does(Doing::Working, 950)), gone());
        assert!(world.sees(does(Doing::Working, 950)).is_empty());
    }

    #[test]
    fn a_text_that_does_not_come_is_not_waited_for_and_one_that_cannot_is_not_asked_for() {
        let mut world = World::new(Some(Doing::Working));
        world.sees(does(Doing::Idle, 2));
        assert_eq!(world.rules.due(), Some(world.at + TEXT_WAIT_MS));
        assert_eq!(world.waits(), told(&[1, 2], PushKind::Finished, None));
        assert!(world.text(1, "too late").is_empty());

        let mut world = World::new(Some(Doing::Working));
        world.who.as_mut().unwrap().read = false;
        let finished = told(&[1, 2], PushKind::Finished, None);
        assert_eq!(world.sees(does(Doing::Idle, 2)), finished);
    }

    #[test]
    fn a_turn_that_asked_on_its_way_is_read_from_where_it_began() {
        let mut world = World::new(Some(Doing::Idle));
        world.sees(does(Doing::Working, 100));
        world.sees(asks("a", 200));
        world.sees(does(Doing::Working, 300));
        let read = world.sees(does(Doing::Idle, 400));
        assert_eq!(read, [Said::Read { turn: 4, from: 100 }]);
    }

    #[test]
    fn a_wait_is_told_with_its_prompt_at_once_or_held_for_it() {
        let mut world = World::new(Some(Doing::Working));
        assert_eq!(world.sees(asks("a", 2)), needs_you("Wants to run do a"));
        assert!(world.sees(asks("a", 2)).is_empty());

        let mut world = World::new(Some(Doing::Working));
        assert!(world.sees(does(Doing::Waiting, 2)).is_empty());
        assert_eq!(world.rules.due(), Some(world.at + PROMPT_WAIT_MS));
        assert_eq!(world.sees(asks("a", 2)), needs_you("Wants to run do a"));
        assert_eq!(world.rules.due(), None);
    }

    #[test]
    fn a_prompt_that_comes_late_is_told_as_more_of_the_same() {
        let mut world = World::new(Some(Doing::Working));
        world.sees(does(Doing::Waiting, 2));
        let times = RefCell::new(Vec::new());
        let time = |world: &mut World, now: Option<Now>| {
            let at = world.rules.due().unwrap_or(world.at + 1_000);
            let mut rules = std::mem::take(&mut world.rules);
            let orders = match now {
                Some(now) => rules.observe(vec![now], at, world),
                None => rules.tick(at, world),
            };
            world.rules = rules;
            world.at = at;
            for order in &orders {
                if let Order::Tell { message, .. } = order {
                    times.borrow_mut().push(message.at_ms);
                }
            }
            orders.into_iter().map(Said::from).collect::<Vec<_>>()
        };
        assert_eq!(time(&mut world, None), needs_you("Waiting on a question"));
        let more = time(&mut world, Some(asks("a", 2)));
        assert_eq!(more, needs_you("Wants to run do a"));
        // Not shown for a moment, and then the same.
        assert!(time(&mut world, Some(does(Doing::Waiting, 2))).is_empty());
        assert!(time(&mut world, Some(asks("a", 2))).is_empty());
        // Another one takes its place.
        let next = time(&mut world, Some(asks("b", 2)));
        assert_eq!(next, needs_you("Wants to run do b"));
        assert_eq!(time(&mut world, Some(does(Doing::Idle, 3))), gone());
        let times = times.into_inner();
        assert_eq!(times[0], times[1], "one wait");
        assert!(times[1] < times[2] && times[2] < times[3], "{times:?}");
    }

    #[test]
    fn what_is_dealt_with_while_it_is_held_back_is_never_told() {
        let mut world = World::new(Some(Doing::Working));
        assert!(world.sees(does(Doing::Waiting, 2)).is_empty());
        assert!(world.sees(does(Doing::Working, 3)).is_empty());
        assert_eq!(world.sees(does(Doing::Idle, 4)).len(), 1, "a read");
        assert!(world.sees(does(Doing::Working, 5)).is_empty());
        assert_eq!(world.rules.due(), None);
        // What was told before a wait that was held back goes with it.
        world.sees(asks("a", 6));
        assert!(world.sees(does(Doing::Waiting, 7)).is_empty());
        assert_eq!(world.sees(does(Doing::Working, 8)), gone());
    }

    #[test]
    fn a_prompt_that_is_broken_off_and_a_turn_that_fails_have_finished_nothing() {
        let mut world = World::new(Some(Doing::Working));
        world.sees(asks("a", 2));
        assert_eq!(world.sees(does(Doing::Idle, 3)), gone());
        world.sees(does(Doing::Working, 4));
        assert!(world.sees(does(Doing::Failing, 5)).is_empty());
        assert!(world.sees(does(Doing::Idle, 6)).is_empty());
    }

    #[test]
    fn a_level_leaves_out_what_the_user_does_not_want_to_hear() {
        let mut world = World::new(Some(Doing::Working));
        world.level(NotifyLevel::NeedsMe);
        assert!(world.sees(does(Doing::Idle, 2)).is_empty());
        assert_eq!(world.rules.due(), None, "nothing is read for it");
        assert!(world.sees(does(Doing::Working, 3)).is_empty());
        assert_eq!(world.sees(asks("a", 4)), needs_you("Wants to run do a"));
        assert_eq!(world.writes("Look."), Ok(message("Look.")));
        assert!(world.level(NotifyLevel::NeedsMe).is_empty());

        // Off takes back what was told, and says nothing after.
        assert_eq!(world.level(NotifyLevel::Off), gone());
        assert!(world.sees(asks("c", 5)).is_empty());
        assert_eq!(world.writes("Look."), Err(Unsent::Off));
        assert!(world.sees(does(Doing::Working, 6)).is_empty());
        // More than before is told from the next event on.
        world.sees(asks("d", 7));
        assert!(world.level(NotifyLevel::Every).is_empty());
        assert!(world.sees(asks("d", 7)).is_empty());
        assert!(world.sees(does(Doing::Working, 8)).is_empty());
        // And of a command nothing is told.
        world.sees(does(Doing::Working, 5));
        world.who = None;
        assert!(world.sees(asks("b", 6)).is_empty());
        assert_eq!(world.writes("Look."), Err(Unsent::NoSession));
    }

    #[test]
    fn an_end_that_was_told_or_held_back_goes_as_it_is_no_longer_wanted() {
        let mut world = World::new(Some(Doing::Working));
        world.who.as_mut().unwrap().read = false;
        world.sees(does(Doing::Idle, 2));
        assert_eq!(world.level(NotifyLevel::NeedsMe), gone());

        let mut world = World::new(Some(Doing::Working));
        assert_eq!(world.sees(does(Doing::Idle, 2)).len(), 1, "a read");
        assert!(world.level(NotifyLevel::NeedsMe).is_empty());
        assert!(world.waits().is_empty());
    }

    #[test]
    fn a_turn_its_agent_wrote_in_ends_without_another_message() {
        let mut world = World::new(Some(Doing::Idle));
        world.sees(does(Doing::Working, 10_500));
        assert_eq!(world.writes("All done."), Ok(message("All done.")));
        // Nothing ends it, and what it needs is still told.
        assert_eq!(
            world.sees(asks("a", 11_500)),
            needs_you("Wants to run do a")
        );
        assert_eq!(world.sees(does(Doing::Working, 12_500)), gone());
        assert!(world.sees(does(Doing::Idle, 13_500)).is_empty());
        assert_eq!(world.rules.due(), None);

        // The turn after is told of again.
        world.sees(does(Doing::Working, 14_500));
        assert_eq!(world.sees(does(Doing::Idle, 15_500)).len(), 1, "a read");
        // Written as its end was held back, it is told in its place.
        assert_eq!(world.writes("And that."), Ok(message("And that.")));
        assert_eq!(world.rules.due(), None);

        // Written before the turn was seen to begin.
        let since = world.at + 1;
        world.at += 2;
        assert_eq!(world.writes("Quick."), Ok(message("Quick.")));
        world.sees(does(Doing::Working, since));
        assert!(world.sees(does(Doing::Idle, since + 1)).is_empty());
    }

    #[test]
    fn phones_are_told_while_one_was_used_last_or_the_user_wants_it_anyway() {
        let phones = Phones::from([phone(1), phone(2)]);
        for (last, from_computer, told) in [
            (None, false, true),
            (Some(phone(2)), false, true),
            (Some(phone(3)), false, false),
            (Some(phone(3)), true, true),
        ] {
            assert_eq!(reaches(last.as_ref(), &phones, from_computer), told);
        }
    }

    #[test]
    fn at_a_computer_only_what_was_told_ends_and_what_the_user_asked_for_is_sent() {
        let mut world = World::new(Some(Doing::Working));
        assert_eq!(world.sees(asks("a", 2)), needs_you("Wants to run do a"));
        world.away = true;
        assert_eq!(world.sees(does(Doing::Working, 3)), gone());
        assert!(world.sees(asks("b", 4)).is_empty());
        assert!(world.sees(does(Doing::Working, 5)).is_empty());
        assert!(world.sees(does(Doing::Idle, 6)).is_empty());
        assert_eq!(world.rules.due(), None, "nothing is held for later");
        assert_eq!(world.writes("Look."), Err(Unsent::AtComputer));
        assert_eq!(world.writes_as(true, "Look."), Ok(message("Look.")));
        world.level(NotifyLevel::Off);
        assert_eq!(world.writes_as(true, "Look."), Err(Unsent::Off));
        world.level(NotifyLevel::Every);

        // Back at the phone, it is told of what comes next.
        world.sees(asks("c", 7));
        world.away = false;
        assert!(world.sees(asks("c", 7)).is_empty());
        world.sees(does(Doing::Working, 8));
        assert_eq!(world.sees(asks("d", 9)), needs_you("Wants to run do d"));
    }

    #[test]
    fn a_session_has_finished_once_nothing_it_started_runs() {
        let mut world = World::new(Some(Doing::Working));
        let finished = |text| told(&[1, 2], PushKind::Finished, Some(text));
        assert!(world.sees(does(Doing::Behind, 2)).is_empty());
        assert_eq!(world.rules.due(), Some(world.at + BEHIND_WAIT_MS));
        let read = world.sees(does(Doing::Idle, 3));
        assert_eq!(read, [Said::Read { turn: 1, from: 1 }]);
        // Something is found to run while the turn's last text is looked for.
        assert!(world.sees(does(Doing::Behind, 3)).is_empty());
        assert!(world.text(1, "It runs.").is_empty());
        assert_eq!(world.sees(does(Doing::Idle, 4)).len(), 1, "a read");
        assert_eq!(world.text(1, "It runs."), finished("It runs."));
        // Told once.
        assert!(world.sees(does(Doing::Behind, 4)).is_empty());
        assert!(world.sees(does(Doing::Idle, 5)).is_empty());

        // Work that wakes the agent begins a turn, which ends as any does.
        assert_eq!(world.sees(does(Doing::Working, 6)), gone());
        assert!(world.sees(does(Doing::Behind, 7)).is_empty());
        assert!(world.sees(does(Doing::Working, 8)).is_empty());
        let read = world.sees(does(Doing::Idle, 9));
        assert_eq!(read, [Said::Read { turn: 5, from: 8 }]);
        assert_eq!(world.text(5, "It passed."), finished("It passed."));

        // Broken off at a question, it has finished nothing.
        world.sees(does(Doing::Working, 10));
        world.sees(asks("a", 11));
        assert_eq!(world.sees(does(Doing::Behind, 12)), gone());
        assert!(world.sees(does(Doing::Idle, 13)).is_empty());
    }

    #[test]
    fn what_runs_on_is_told_of_once_as_waiting_and_its_end_is_no_news() {
        let mut world = World::new(Some(Doing::Working));
        world.sees(does(Doing::Behind, 2));
        let ended = world.at;
        assert!(world.sees(does(Doing::Behind, 2)).is_empty());
        assert_eq!(world.waits(), [Said::Read { turn: 1, from: 1 }]);
        assert_eq!(world.at, ended + BEHIND_WAIT_MS, "from the turn's end");
        // A pass while the text is looked for changes nothing.
        assert!(world.sees(does(Doing::Behind, 2)).is_empty());
        let waits = |text| told(&[1, 2], PushKind::Finished, Some(text));
        assert_eq!(
            world.text(1, "It serves."),
            waits("Waiting on background work\nIt serves.")
        );
        assert_eq!(world.rules.due(), None);
        assert!(world.sees(does(Doing::Behind, 2)).is_empty());
        assert!(world.sees(does(Doing::Idle, 3)).is_empty());
        assert_eq!(world.rules.due(), None);

        // A new turn starts anew, and a text that does not come is not waited for.
        assert_eq!(world.sees(does(Doing::Working, 4)), gone());
        world.sees(does(Doing::Behind, 5));
        assert_eq!(world.rules.due(), Some(world.at + BEHIND_WAIT_MS));
        assert_eq!(world.waits().len(), 1, "a read");
        assert_eq!(world.waits(), waits("Waiting on background work"));

        // The last one ends while the text is looked for: it has finished.
        world.sees(does(Doing::Working, 6));
        world.sees(does(Doing::Behind, 7));
        assert_eq!(world.waits().len(), 1, "a read");
        assert!(world.sees(does(Doing::Idle, 8)).is_empty());
        assert_eq!(world.waits(), told(&[1, 2], PushKind::Finished, None));
    }

    #[test]
    fn a_turn_begun_with_work_still_running_is_a_new_one() {
        let mut world = World::new(Some(Doing::Idle));
        world.sees(does(Doing::Working, 10_500));
        assert_eq!(world.writes("Look."), Ok(message("Look.")));
        // Handed back, its command goes on and ends: the same turn, told of.
        assert!(world.sees(does(Doing::Behind, 12_500)).is_empty());
        assert!(world.sees(does(Doing::Idle, 13_500)).is_empty());

        world.sees(does(Doing::Working, 14_500));
        assert_eq!(world.writes("Look."), Ok(message("Look.")));
        world.sees(does(Doing::Behind, 16_500));
        // The user gives it another, which ends with nothing written.
        assert!(world.sees(does(Doing::Working, 17_500)).is_empty());
        let read = world.sees(does(Doing::Idle, 18_500));
        assert!(
            matches!(read[..], [Said::Read { from: 17_500, .. }]),
            "it is read from where it began"
        );
    }

    #[test]
    fn a_message_goes_to_every_phone_and_past_the_limits_is_refused_until_it_may_go() {
        let mut world = World::new(Some(Doing::Working));
        let phones = std::mem::take(&mut world.phones);
        assert_eq!(world.writes("x"), Err(Unsent::NoPhone));
        world.phones = phones;
        let start = world.at;
        for _ in 0..10 {
            assert!(world.writes("x").is_ok());
        }
        // The tenth before was the first, at the start.
        assert_eq!(world.writes("x"), Err(Unsent::TooMany(60_000)));
        world.at = start + 59_999;
        assert_eq!(world.writes("x"), Err(Unsent::TooMany(1)));
        for minute in 1..10 {
            world.at = start + minute * 60_100;
            for _ in 0..10 {
                assert!(world.writes("x").is_ok(), "in minute {minute}");
            }
        }
        world.at = start + 3_600_000 - 5;
        assert_eq!(world.writes("x"), Err(Unsent::TooMany(5)));
        world.at += 5;
        assert!(world.writes("x").is_ok());
    }

    #[test]
    fn what_was_so_when_the_host_started_is_not_told_though_it_is_learned_late() {
        let mut world = World::new(Some(Doing::Waiting));
        assert!(world.sees(does(Doing::Waiting, 1)).is_empty());

        // It waited before the host started, and it did not.
        let mut world = World::new(None);
        assert!(world.sees(asks("a", 1)).is_empty());
        let mut world = World::new(None);
        let since = world.at + 1;
        assert_eq!(world.sees(asks("a", since)).len(), 1);
    }

    #[test]
    fn a_session_that_began_since_is_told_of_when_it_asks_and_when_it_ends() {
        let mut world = World::new(Some(Doing::Idle));
        world.passes(Vec::new());
        assert_eq!(world.sees(asks("a", 2)), needs_you("Wants to run do a"));
        assert_eq!(world.passes(Vec::new()), gone());
        assert!(world.sees(now(None, 3)).is_empty());
        assert_eq!(world.sees(asks("b", 4)), needs_you("Wants to run do b"));
        // Not known for a moment is as it was.
        assert!(world.sees(now(None, 5)).is_empty());
        assert!(world.sees(asks("b", 4)).is_empty());
    }

    #[test]
    fn a_crash_needs_the_user_until_the_conversation_is_resumed() {
        let crashed = || needs_you("Crashed with exit code 3");
        let mut world = World::new(Some(Doing::Working));
        assert_eq!(world.crashes(3), crashed());
        // A pass that had read it before, and those that find it gone.
        assert!(world.sees(asks("a", 2)).is_empty());
        assert!(world.passes(Vec::new()).is_empty());
        world.resumed = true;
        assert_eq!(world.passes(Vec::new()), gone());
        assert!(world.passes(Vec::new()).is_empty());

        // It takes the place of what was told before.
        let mut world = World::new(Some(Doing::Working));
        world.sees(asks("a", 2));
        assert_eq!(world.crashes(3), crashed());
        assert_eq!(world.level(NotifyLevel::Off), gone());
    }

    #[test]
    fn a_crash_is_newer_than_the_end_a_pass_found_first() {
        let mut world = World::new(Some(Doing::Working));
        world.sees(asks("a", 2));
        let at = world.at;
        let mut rules = std::mem::take(&mut world.rules);
        let mut orders = rules.observe(Vec::new(), at, &world);
        orders.extend(rules.crashed(ID, 3, at, &world));
        let times: Vec<_> = orders
            .iter()
            .filter_map(|order| match order {
                Order::Tell { message, .. } => Some((message.kind, message.at_ms)),
                Order::Read { .. } => None,
            })
            .collect();
        let [(PushKind::Gone, gone), (PushKind::NeedsYou, crashed)] = times[..] else {
            panic!("{times:?}");
        };
        assert!(gone < crashed, "{gone} {crashed}");
    }

    #[test]
    fn a_crash_is_told_by_the_sessions_level_and_not_at_a_computer() {
        let mut world = World::new(Some(Doing::Working));
        world.level(NotifyLevel::NeedsMe);
        assert_eq!(world.crashes(3).len(), 1);
        let mut world = World::new(Some(Doing::Working));
        world.level(NotifyLevel::Off);
        assert!(world.crashes(3).is_empty());
        let mut world = World::new(Some(Doing::Working));
        world.away = true;
        assert!(world.crashes(3).is_empty());
        // And of a command nothing is told.
        let mut world = World::new(Some(Doing::Working));
        world.who = None;
        assert!(world.crashes(3).is_empty());
    }

    #[test]
    fn a_phone_with_the_session_open_is_not_told_and_what_it_was_told_before_goes() {
        let mut world = World::new(Some(Doing::Working));
        world.phones.remove(&phone(1));
        let one = told(&[2], PushKind::NeedsYou, Some("Wants to run do a"));
        assert_eq!(world.sees(asks("a", 2)), one);
        // Closed later, the same wait is not news to it.
        world.phones.insert(phone(1));
        assert!(world.sees(asks("a", 2)).is_empty());
        assert_eq!(
            world.sees(does(Doing::Working, 3)),
            told(&[2], PushKind::Gone, None)
        );

        assert_eq!(world.sees(asks("b", 4)), needs_you("Wants to run do b"));
        world.phones.remove(&phone(2));
        let mut both = told(&[2], PushKind::Gone, None);
        both.extend(told(&[1], PushKind::NeedsYou, Some("Wants to run do c")));
        assert_eq!(world.sees(asks("c", 5)), both);
    }

    #[test]
    fn with_no_phone_to_tell_nothing_is_held_back_read_or_asked() {
        let mut world = World::new(Some(Doing::Working));
        let phones = std::mem::take(&mut world.phones);
        for now in [
            does(Doing::Idle, 2),
            does(Doing::Working, 3),
            does(Doing::Waiting, 4),
        ] {
            assert!(world.sees(now).is_empty());
            assert_eq!(world.rules.due(), None);
        }
        assert_eq!(*world.asked.borrow(), 0);
        // One that registers now is not told of what was so before it did.
        world.phones = phones;
        assert!(world.sees(does(Doing::Waiting, 4)).is_empty());
        assert!(world.sees(does(Doing::Working, 5)).is_empty());
    }
}
