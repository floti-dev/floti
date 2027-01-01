//! Sending: what `agents_send` and `floti agent send` do. The caller is its
//! child's user for the one turn: the text arrives in the child's terminal as
//! one bracketed paste followed by the backend's submit key, as if it had been
//! typed there.
//!
//! **Only the caller's own children.** A name is resolved among the caller's
//! children, and anything else is not found. A child that has ended takes
//! nothing, and a command child, which takes no turns, is refused too.
//!
//! **Every message is queued, and typed when the child can take it.** A send
//! puts its text at the end of the child's queue in floti.db
//! ([`super::queue`]) and answers at once. The queue is delivered in order,
//! one message at a time, at the first moment the child can take one with
//! nothing typed over a person ([`super::queue::hold`]): its turn has ended
//! (and the turn the last message gave it too), whether or not a background
//! task of its still runs; no person has typed into its terminal since (their
//! keys come first, and may be half a line in the prompt), where the user's
//! own message from a client waits only for keys typed after it was sent
//! ([`Queued::typed_until`]); and no dialog is open (Floti answers none). An interrupt
//! does not wait for the turn to end, and still waits for the rest.
//!
//! **A session that is starting is not typed into.** An agent may open on a
//! menu of its own, where the submit key would choose. One that reports its
//! own status from its start ([`StatusOrigin::OwnReports`]) takes its first
//! message, an interrupt too, only once it has reported. One the host took
//! back from the keeper reported to an earlier host and says nothing more
//! until its next turn, so it is not waited for ([`tells_its_turns`]). One
//! whose rules need something of Floti's in the agent takes none before that is
//! there ([`AgentBackend::readiness`], [`super::ready`]).
//!
//! **When a message is delivered.** A send tries at once, and answers that the
//! text was sent when it was typed then; otherwise it answers that the text is
//! queued, and why, and the parent hears delivered news when it is typed. The
//! queue is tried again at each moment that can change the answer: the
//! activity reader seeing a child's activity move or its turn end
//! (`observe_activity`), a host starting, and the turn a message gave lapsing
//! ([`UNSEEN_TURN_GRACE`]). Nothing is read from the child's screen. A message
//! whose child ends before it can be delivered is dropped: no delivered news
//! comes for it.
//!
//! **A message given now goes during the turn.** An agent may take a message
//! while it works ([`AgentInput::during_turn`]), and the sender may ask for it:
//! the user of one of theirs that waits, an agent of the text it sends
//! ([`Hosted::give_now_locked`]). That one message is typed, whatever waits
//! before it, and the others keep their order. Every gate holds but the turn's
//! end ([`queue::may_send_now`]), and each is looked at again before the key
//! that enters it. One whose turn has ended by then is entered as an ordinary
//! turn, and one whose turn had ended when it was asked for goes the ordinary
//! way ([`type_during_turn`]). What it gives is the turn in hand, marked as any
//! other, so what is behind it waits for the running turn to end and no longer.
//!
//! **A turn nothing saw.** The next message waits for the turn the last one
//! gave to end. A text the agent answers without a turn (one it takes as a
//! command of its own) changes none of its signals, so that turn is taken as
//! over once [`UNSEEN_TURN_GRACE`] has passed with no sign of it; a turn in
//! progress then still holds the queue by its own activity.
//!
//! **The keys are the backend's.** What opens and closes a paste, what
//! submits it, what stops a turn and how long to wait between the end of the
//! paste and the submit key are declared by the child's adapter
//! ([`AgentInput`]); nothing here names an agent. A backend that declares no
//! input (a plain terminal or command) takes no turns.
//!
//! **The pause is a timer; the turn is confirmed.** An agent that reads the
//! paste and the key after it together does not submit on that key, so the
//! submit key is pressed only after the adapter's pause. A pause cannot make an
//! agent read in time: one a loaded machine does not schedule, or one still in
//! a turn-end hook that has already told its status, reads both together all
//! the same. So once the key is pressed the host waits up to the adapter's
//! [`AgentInput::turn_shows_within`] for the agent's own signals to show the
//! turn it began (a pass finding it at work, or a rest begun after the key)
//! and, with none, presses the submit key once more: once, never again, and
//! only through the gates a message passes, but the turn it gave
//! ([`queue::may_submit_again`]): never at a prompt or dialog, never after a
//! person typed, never into a session nothing tells the turns of, and never
//! once another message was typed ([`submit_again_due`]). A text that names a
//! command of the agent's own ([`AgentInput::names_a_command`]) may give no
//! turn, or open a menu that a second key would choose in. So for that one the
//! key is not pressed again where the agent wrote something between the paste
//! and the key, having been still before ([`took_the_paste`]): it had read the
//! paste by then, so the key reached it apart. Any other text gives a turn, and
//! gets the second key whatever was drawn: a message left unsent is worse than
//! an empty turn. A message given during a turn never gets the second key: the
//! agent is at work already, so nothing tells a key it read from one it did
//! not. A plain command line
//! declares no bound, so it is never watched and never gets its submit word
//! twice, whatever its program reports. Nothing is read from the screen.
//!
//! **Pictures come first, as the agent takes them.** A client's message with
//! pictures ([`super::pictures`]) is the pastes its adapter makes of it
//! ([`AgentInput::pastes`]), one for each picture and one for the text or a
//! single one with all of them, then one submit key: one turn ([`type_parts`]).
//! The gates are looked at again before each but the first and before the key
//! ([`queue::may_go_on`]). Once a person has typed or a prompt has
//! opened, nothing more is typed, the submit key least of all, and the message
//! is said to be unsure. Any key of a person's counts, even where the turn it
//! gave has ended since; the mouse and a change of focus do not. What was typed
//! stays in the agent's box, which the host never clears.
//!
//! **A message is typed once.** Its row is marked before any of it is typed
//! ([`queue::begin_typing`]), so one a host or the computer went down in is not
//! typed again by the next host, and is unsure.
//!
//! **An interrupt waits for the stopped turn's end.** With `interrupt` the stop
//! key is pressed first, and the text follows once the child's signals show a
//! rest begun after it, so that it reaches an agent back at its prompt; if
//! none shows within the same bound, it follows anyway. A turn begun a moment
//! ago may not have shown yet, so it waits unless the child is plainly idle
//! ([`stop_waits`]): no turn in hand (none a message gave and not yet ended,
//! and its first turn, the opening task, seen to end) and its signals at rest
//! since before the stop key. A plain command line does not wait. The text
//! always follows after at least the pause, so that the stop is read apart
//! from the paste's opening.
//!
//! **Typing is one turn at a time.** Deliveries to one child are taken in
//! turn, so the paste and submit of one never come between another's. A send
//! holds the child's turn from before it queues its text until it answers, so
//! a pass a moment starts meanwhile never types that text behind its back and
//! the answer says truly whether it was sent or why it waits.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::sync::{OwnedMutexGuard, watch};
use tokio::time::{Instant, sleep, sleep_until};

use super::inbox::{self, EventKind, Facts};
use super::queue::{self, Hold, Moment, Queued, Sender, TakeBack};
use super::{not_found, off_runtime, pictures, rows};
use crate::agent::{AgentBackend, AgentInput, DuringTurn, Readiness, StatusOrigin, orders};
use crate::platform::path_style::{Native as NativePaths, PathSpelling as _};
use crate::server::hosted::{Hosted, signals_of};
use crate::session::{
    Over, ReportState, Session, SessionId, TurnSigns, activity_of_report, epoch_ms,
};
use crate::store::Store;
use floti_protocol::channels::sessions::SessionActivity;

/// What `agents_send` was asked: the child, the text and whether to stop the
/// child's turn in progress first, or to give it the text during that turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SendChild {
    pub child: String,
    pub text: String,
    pub interrupt: bool,
    /// Given during the child's turn, where its agent takes a text then.
    pub now: bool,
}

/// What a send did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChildSent {
    /// The child's name.
    pub name: String,
    /// Whether the stop key is pressed first.
    pub interrupted: bool,
    /// Whether it was given to the turn the child was in.
    pub during_turn: bool,
    /// Why the text waits in the child's queue; `None` when it was typed
    /// before the send answered.
    pub queued: Option<QueuedSend>,
}

/// A send whose text waits in its child's queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct QueuedSend {
    /// The message's number, to take it back by.
    pub id: i64,
    /// How many messages sent to the child before it wait too.
    pub ahead: usize,
    /// Why the first of them cannot be typed now.
    pub why: Hold,
}

/// A child as its turn is typed: where the bytes go, and what the host has
/// seen of its turns.
pub(super) trait Child {
    /// Presses `bytes`.
    ///
    /// # Errors
    ///
    /// A sentence when the terminal takes no more.
    fn press(&self, bytes: &[u8]) -> Result<(), String>;

    /// Presses `bytes` unless a person has typed since its last turn and after
    /// `typed_until` ([`Queued::typed_until`]). Whether it did.
    ///
    /// # Errors
    ///
    /// A sentence when the terminal takes no more.
    fn press_over_nobody(&self, bytes: &[u8], typed_until: u64) -> Result<bool, String>;

    /// Now, on the clock its signs are timed by.
    fn now(&self) -> u64;

    /// Marks the turn the message gives as in hand ([`Session::give_a_turn`]),
    /// just before its submit key. The mark.
    fn give_a_turn(&self) -> u64;

    /// Takes back the mark `given`: its submit key was not pressed.
    fn gave_no_turn(&self, given: u64);

    /// Whether a turn a message gave is in hand ([`Session::given_a_turn`]).
    fn turn_in_hand(&self) -> bool;

    /// What the passes have seen of its turns.
    fn signs(&self) -> &TurnSigns;

    /// When its program last wrote, on the same clock as [`Self::now`], or 0.
    fn wrote_at(&self) -> u64;

    /// Its launch folder, where its agent's plugin takes orders.
    fn folder(&self) -> Option<&Path>;
}

impl Child for Session {
    fn press(&self, bytes: &[u8]) -> Result<(), String> {
        self.type_for_parent(bytes, Over::Anybody)
            .map(drop)
            .map_err(|err| err.to_string())
    }

    fn press_over_nobody(&self, bytes: &[u8], typed_until: u64) -> Result<bool, String> {
        self.type_for_parent(bytes, Over::NobodyAfter(typed_until))
            .map_err(|err| err.to_string())
    }

    fn now(&self) -> u64 {
        epoch_ms()
    }

    fn give_a_turn(&self) -> u64 {
        Session::give_a_turn(self)
    }

    fn gave_no_turn(&self, given: u64) {
        self.lapse_given_turn(given);
    }

    fn turn_in_hand(&self) -> bool {
        self.given_a_turn()
    }

    fn signs(&self) -> &TurnSigns {
        self.turn_signs()
    }

    fn wrote_at(&self) -> u64 {
        Session::wrote_at(self)
    }

    fn folder(&self) -> Option<&Path> {
        self.launch_folder()
    }
}

/// A message's submit key, pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Submitted {
    /// The mark of the turn it gave.
    given: u64,
    /// Whether the text names a command of the agent's own and the agent is
    /// known to have read the key apart from it ([`took_the_paste`]).
    apart: bool,
    /// Whether it was entered during the turn the agent was in.
    during_turn: bool,
}

/// Whether an agent that last wrote at `before` when it was sent a paste at
/// `pasted`, and at `now` when the submit key was due, has read the paste. It
/// draws what is pasted, so it wrote since; one that was still writing in the
/// `pause` before the paste may only have been finishing that.
fn took_the_paste(before: u64, pasted: u64, now: u64, pause: Duration) -> bool {
    let pause = u64::try_from(pause.as_millis()).unwrap_or(u64::MAX);
    now > pasted && before.saturating_add(pause) <= pasted
}

/// Types one turn: when `interrupt`, the stop, its pause and, unless the
/// child is plainly idle, the stopped turn's end (or the bound); then `text`
/// as one paste, the pause, and the submit key.
///
/// # Errors
///
/// A sentence when `interrupt` is asked of an agent with no stop key (before
/// any key is pressed), or when the terminal takes no more.
pub(super) async fn type_turn(
    child: &impl Child,
    input: &AgentInput,
    text: &str,
    interrupt: bool,
) -> Result<Submitted, String> {
    let stop = match (&input.stop, interrupt) {
        (Some(stop), true) => Some(stop),
        (None, true) => return Err(NO_STOP_KEY.to_owned()),
        (_, false) => None,
    };
    if let Some(stop) = stop {
        let stopped = child.now();
        let waits = stop_waits(child.turn_in_hand(), child.signs(), stopped);
        let ordered = match order_folder(child, input) {
            Some(folder) => off_runtime(move || Ok(orders::stop(&folder))).await?,
            None => false,
        };
        if !ordered {
            child.press(stop)?;
        }
        stop_taken(child, input, stopped, waits, ordered).await;
    }
    let (before, pasted) = (child.wrote_at(), child.now());
    child.press(&input.paste(text))?;
    sleep(input.pause).await;
    let apart = input.names_a_command(text)
        && took_the_paste(before, pasted, child.wrote_at(), input.pause);
    let given = child.give_a_turn();
    child.press(&input.submit)?;
    Ok(Submitted {
        given,
        apart,
        during_turn: false,
    })
}

/// What became of a message typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Typed {
    /// All of it was, and its submit key pressed.
    Whole(Submitted),
    /// Some of it was, and nothing more is to be.
    InPart,
    /// None of it was: a person typed first.
    NotBegun,
    /// None of it was, and none can be, for this reason. The session takes
    /// what waits behind it.
    Unsendable(String),
}

/// Types one turn of `parts`, each a paste with its pause after it, then the
/// submit key. Before each but the first, `may_go_on` says whether it may
/// follow; and nothing is typed once a person has, after `typed_until`. A
/// terminal that takes no more after the first part leaves it typed in part.
///
/// # Errors
///
/// A sentence when the terminal does not take the first part.
async fn type_parts<F>(
    child: &impl Child,
    input: &AgentInput,
    parts: &[(String, Duration)],
    typed_until: u64,
    may_go_on: impl Fn() -> F,
) -> Result<Typed, String>
where
    F: Future<Output = bool>,
{
    if let Some(broken_off) = paste_parts(child, input, parts, typed_until, may_go_on).await? {
        return Ok(broken_off);
    }
    // A message with pictures is no command.
    Ok(enter(child, &input.submit, typed_until, false, false))
}

/// Gives the agent `parts` during the turn it is in, each a paste with its
/// pause after it, then the keys that enter it then (`keys`). The gates are
/// [`type_parts`]'s. Where the turn has ended before the key that enters it
/// (`at_work` says no), it is an ordinary turn with its own submit key. Once it
/// is entered it is the agent's, whatever becomes of the key after that.
///
/// # Errors
///
/// A sentence when the terminal does not take the first part.
async fn type_during_turn<F>(
    child: &impl Child,
    input: &AgentInput,
    keys: &DuringTurn,
    parts: &[(String, Duration)],
    typed_until: u64,
    may_go_on: impl Fn() -> F,
    at_work: impl Fn() -> bool,
) -> Result<Typed, String>
where
    F: Future<Output = bool>,
{
    let (before, pasted) = (child.wrote_at(), child.now());
    if let Some(broken_off) = paste_parts(child, input, parts, typed_until, &may_go_on).await? {
        return Ok(broken_off);
    }
    if !at_work() {
        let command = matches!(parts, [(text, _)] if input.names_a_command(text));
        let apart = command && took_the_paste(before, pasted, child.wrote_at(), input.pause);
        return Ok(enter(child, &input.submit, typed_until, apart, false));
    }
    let entered = enter(child, &keys.enter, typed_until, false, true);
    if let (Typed::Whole(submitted), Some(chord)) = (&entered, &keys.read_now) {
        for (pressed, key) in chord.keys.iter().enumerate() {
            sleep(input.pause).await;
            // At a prompt it could be an answer, and in the next turn it has
            // nothing to do.
            if may_go_on().await
                && at_work()
                && !child.signs().rested_after(submitted.given)
                && child.press_over_nobody(key, typed_until) == Ok(true)
            {
                continue;
            }
            if pressed > 0 {
                // What the agent still waits for would be the next message.
                sleep(chord.lapses_after).await;
            }
            break;
        }
    }
    Ok(entered)
}

/// Presses `key`, which enters what was pasted, where no person has typed
/// after `typed_until`: a whole message, or one typed in part.
fn enter(
    child: &impl Child,
    key: &[u8],
    typed_until: u64,
    apart: bool,
    during_turn: bool,
) -> Typed {
    let given = child.give_a_turn();
    if child.press_over_nobody(key, typed_until) != Ok(true) {
        child.gave_no_turn(given);
        return Typed::InPart;
    }
    Typed::Whole(Submitted {
        given,
        apart,
        during_turn,
    })
}

/// Pastes `parts`, each with its pause after it. What became of a message that
/// ends there, or `None` for one whose key may be pressed.
///
/// # Errors
///
/// A sentence when the terminal does not take the first part.
async fn paste_parts<F>(
    child: &impl Child,
    input: &AgentInput,
    parts: &[(String, Duration)],
    typed_until: u64,
    may_go_on: impl Fn() -> F,
) -> Result<Option<Typed>, String>
where
    F: Future<Output = bool>,
{
    for (n, (part, pause)) in parts.iter().enumerate() {
        if n > 0 && !may_go_on().await {
            return Ok(Some(Typed::InPart));
        }
        match child.press_over_nobody(&input.paste(part), typed_until) {
            Ok(true) => {}
            Ok(false) if n == 0 => return Ok(Some(Typed::NotBegun)),
            Err(err) if n == 0 => return Err(err),
            Ok(false) | Err(_) => return Ok(Some(Typed::InPart)),
        }
        sleep(*pause).await;
    }
    Ok((!may_go_on().await).then_some(Typed::InPart))
}

/// Where `child`'s agent takes the order to stop, for one that does.
fn order_folder(child: &impl Child, input: &AgentInput) -> Option<PathBuf> {
    let folder = child.folder().filter(|_| input.takes_orders);
    folder.map(Path::to_owned)
}

/// Has the agent of the launch in `folder` stop every turn, and waits for that
/// as long as it may take. One that does not answer is ended all the same.
/// Blocking.
pub(in crate::server::hosted) fn stop_and_wait(folder: &Path) {
    if orders::stop(folder) {
        orders::stopped(folder);
    }
}

/// Has `child` stop its turn, by an order where its agent takes one and else
/// by `stop`, its stop key, and keeps `turn`, the lock on its typing, until the
/// stop has been taken. Whether it was given one: with no `stop`, as at a
/// prompt that the key would answer, only the order is. Call it from a blocking
/// thread of a Tokio runtime.
///
/// # Errors
///
/// A sentence when the terminal takes no more.
fn press_stop(
    child: Arc<impl Child + Send + Sync + 'static>,
    stop: Option<&[u8]>,
    input: AgentInput,
    turn: OwnedMutexGuard<()>,
) -> Result<bool, String> {
    let stopped = child.now();
    let ordered = order_folder(&*child, &input).is_some_and(|folder| orders::stop(&folder));
    if !ordered {
        let Some(stop) = stop else {
            return Ok(false);
        };
        child.press(stop)?;
    }
    tokio::spawn(async move {
        let _one_at_a_time = turn;
        stop_taken(&*child, &input, stopped, true, ordered).await;
    });
    Ok(true)
}

/// After a stop at `stopped`. One that was `ordered` is waited for until every
/// turn has ended; should that take too long, the stop key is pressed as well.
/// Then waits the pause, so that a key is read apart from what is typed next,
/// and, when `waits`, until the signs show the stopped turn's end or the bound
/// passes.
async fn stop_taken(
    child: &impl Child,
    input: &AgentInput,
    stopped: u64,
    waits: bool,
    ordered: bool,
) {
    let signs = child.signs();
    if let Some(folder) = order_folder(child, input).filter(|_| ordered) {
        let ended = off_runtime(move || Ok(orders::stopped(&folder))).await;
        if ended != Ok(true)
            && !signs.rested_after(stopped)
            && let Some(stop) = &input.stop
        {
            // A terminal that takes no more is one that ends.
            let _ = child.press(stop);
        }
    }
    let bound = input
        .turn_shows_within
        .filter(|_| waits)
        .map(|within| Instant::now() + within);
    sleep(input.pause).await;
    if let Some(bound) = bound {
        shows_by(signs, bound, |signs| signs.rested_after(stopped)).await;
    }
}

/// Whether a stop key pressed at `stopped` is followed by a wait for the
/// stopped turn's end. Not for a child plainly idle: no turn a message gave is
/// in hand (`in_hand`), its first turn has been seen to end, and the last sign
/// is a rest begun before the stop. Any other child may have a turn that has
/// not shown yet.
fn stop_waits(in_hand: bool, signs: &TurnSigns, stopped: u64) -> bool {
    in_hand || !signs.ended_a_turn() || !signs.resting_since_before(stopped)
}

/// Waits until `seen` holds of `signs`, looking again at each change, or
/// until `deadline`. Whether it held.
pub(super) async fn shows_by(
    signs: &TurnSigns,
    deadline: Instant,
    seen: impl Fn(&TurnSigns) -> bool,
) -> bool {
    let mut changes = signs.changes();
    loop {
        if seen(signs) {
            return true;
        }
        tokio::select! {
            changed = changes.changed() => {
                if changed.is_err() {
                    return seen(signs);
                }
            }
            () = sleep_until(deadline) => return seen(signs),
        }
    }
}

/// After the submit key of the turn marked `given`: waits until `deadline` for
/// that turn to show in `signs` and, with none shown, runs `again` (which
/// presses the key once more where the gates let it) once. Whether it ran.
async fn confirm_turn<F>(
    signs: &TurnSigns,
    given: u64,
    deadline: Instant,
    again: impl FnOnce() -> F,
) -> bool
where
    F: Future<Output = ()>,
{
    if shows_by(signs, deadline, |signs| signs.shown_after(given)).await {
        return false;
    }
    again().await;
    true
}

/// How long to watch for the turn a message's submit key began, or `None`
/// when it is not watched: it was a command whose key was read `apart`
/// ([`Submitted::apart`]), its input declares no bound (a plain command
/// line), or nothing tells its turns (`signals`, or a status `floti hook`
/// writes, `hook`).
fn confirm_within(input: &AgentInput, apart: bool, signals: bool, hook: bool) -> Option<Duration> {
    input
        .turn_shows_within
        .filter(|_| !apart && (signals || hook))
}

/// Whether anything tells the turns of a session whose backend's status comes
/// from `origin`: the backend's records, a report its program has made
/// (`reported`), or, for a program that reports from its start, the first
/// report still to come (`first_word_due`).
fn tells_its_turns(origin: StatusOrigin, reported: bool, first_word_due: bool) -> bool {
    match origin {
        StatusOrigin::Records => true,
        StatusOrigin::OwnReports => reported || first_word_due,
        StatusOrigin::Hook | StatusOrigin::Reports => reported,
    }
}

/// What a second look at a child found, once no turn showed for the message
/// typed into it: whether it has ended, the mark of the turn in hand, whether
/// that turn has shown after all, and where it stands for the queue's gates.
#[derive(Debug, Clone)]
struct SecondLook {
    ended: bool,
    given_mark: u64,
    shown: bool,
    moment: Moment,
}

/// Whether the submit key of the turn marked `given` is pressed once more at
/// `look`: the child runs, that turn is still the one in hand (no later
/// message was typed, and it has not ended or lapsed), it has still not shown,
/// and the queue's gates let it ([`queue::may_submit_again`]).
fn submit_again_due(given: u64, look: &SecondLook) -> bool {
    !look.ended && look.given_mark == given && !look.shown && queue::may_submit_again(&look.moment)
}

/// Reads the child's records afresh (`read_now`), then takes the second look
/// (`look`) and decides on it: a look from before the read can miss a turn
/// that has shown since the last pass.
async fn second_look_due<R>(
    given: u64,
    read_now: impl FnOnce() -> R,
    look: impl FnOnce() -> SecondLook,
) -> bool
where
    R: Future<Output = ()>,
{
    read_now().await;
    submit_again_due(given, &look())
}

/// What a send to a name that is none of the caller's children adds: a
/// session it did not start is reached another way.
const TO_A_PEER: &str = "To message a session you did not start, call sessions_send with its session number from sessions_list.";

/// The refusal of an interrupt to an agent that has no stop key.
pub(super) const NO_STOP_KEY: &str = "That agent has no key that stops a turn.";

/// How long the turn a message gave may go with no sign of it before it is
/// taken as over. An agent shows a turn it began within a moment of the
/// submit key; one that shows none in this long took the text without one.
pub(super) const UNSEEN_TURN_GRACE: Duration = Duration::from_secs(10);

/// After `grace`, takes the turn a message gave as over (`lapse`, which says
/// whether it was still in hand) and, when it was, marks the moment
/// (`moment`), so that the queue is tried again and a wait looks again.
async fn lapse_unseen_turn(grace: Duration, lapse: impl FnOnce() -> bool, moment: impl FnOnce()) {
    sleep(grace).await;
    if lapse() {
        moment();
    }
}

/// A child that can be sent to: its terminal, its name and how its backend
/// takes a turn.
struct Target {
    session: Arc<Session>,
    name: String,
    input: AgentInput,
}

/// A running child whose queue is being delivered: its terminal, its backend,
/// which reads what its program reports, how it takes a turn, whether its
/// backend keeps records of its sessions, whether anything tells its turns
/// yet, and whether its status is what `floti hook` writes, which tells them
/// once its hook has run.
pub(super) struct Recipient {
    session: Arc<Session>,
    backend: Arc<dyn AgentBackend>,
    input: AgentInput,
    records: bool,
    signals: bool,
    hook: bool,
}

/// What a look at a child's queue found.
enum Next {
    /// Nothing waits for it.
    Empty,
    /// It has ended or takes no turns: what waited for it was dropped.
    Gone,
    /// The first message waits, for this reason.
    Held(Hold),
    /// The first message can be typed now.
    Deliver(Box<Recipient>, Queued),
}

/// What one delivery of a child's queue did.
#[derive(Debug, Default)]
pub(super) struct Delivery {
    /// The messages typed, in order.
    pub delivered: Vec<i64>,
    /// Why the first message left waits, when one does.
    pub held: Option<Hold>,
    /// The message given now went to the turn the child was in.
    pub during_turn: bool,
}

/// What came of typing one message of a queue.
enum Gave {
    /// It was typed; whether during the turn the child was in.
    Given { during_turn: bool },
    /// It was not, and the queue is looked at again.
    LookAgain,
    /// It was not, and nothing more can be typed now.
    Failed,
}

impl Hosted {
    /// Queues `request.text` for the caller's child `request.child` and
    /// delivers its queue as far as it can be now.
    ///
    /// # Errors
    ///
    /// A sentence when the name is not one of the caller's children, the
    /// child has ended, is a command child, its backend takes no typed turns
    /// or has no stop key for an interrupt, or the text is empty.
    pub(crate) async fn send_to_child(
        self: &Arc<Self>,
        parent: SessionId,
        request: SendChild,
    ) -> Result<ChildSent, String> {
        if request.text.trim().is_empty() {
            return Err("Give the text to send: text is the child's next turn.".to_owned());
        }
        let target = {
            let hosted = Arc::clone(self);
            let child = request.child.clone();
            off_runtime(move || hosted.target_of(parent, &child)).await?
        };
        if request.interrupt && target.input.stop.is_none() {
            return Err(format!("{} {NO_STOP_KEY}", target.name));
        }
        let child = target.session.id();
        // Held from before the text is queued until the send has answered:
        // a pass that a moment starts meanwhile cannot type it, so the
        // answer says what became of it.
        let turn = self.children.typing_lock(child);
        let _one_at_a_time = turn.lock().await;
        let id = {
            let hosted = Arc::clone(self);
            let text = request.text.clone();
            off_runtime(move || {
                queue::push(
                    &hosted.ledger.store(),
                    child,
                    Sender::Parent(parent),
                    &text,
                    request.interrupt,
                )
                .map_err(|err| err.to_string())
            })
            .await?
        };
        self.children.news.message_settled();
        let delivery = if request.now {
            self.give_now_locked(child, id, Some(id)).await
        } else {
            self.deliver_locked(child, Some(id)).await
        };
        let queued = if delivery.delivered.contains(&id) {
            None
        } else {
            self.not_broken_off(id, &target.name).await?;
            let hosted = Arc::clone(self);
            let ahead = off_runtime(move || {
                queue::waiting(&hosted.ledger.store(), child)
                    .map(|waiting| waiting.iter().take_while(|queued| queued.id != id).count())
                    .map_err(|err| err.to_string())
            })
            .await?;
            Some(QueuedSend {
                id,
                ahead,
                why: delivery.held.unwrap_or(Hold::Working),
            })
        };
        Ok(ChildSent {
            name: target.name,
            interrupted: request.interrupt,
            during_turn: delivery.during_turn,
            queued,
        })
    }

    /// Refuses, with a sentence for its sender, message `id` to `name` where
    /// it was typed only in part.
    pub(super) async fn not_broken_off(
        self: &Arc<Self>,
        id: i64,
        name: &str,
    ) -> Result<(), String> {
        let hosted = Arc::clone(self);
        let outcome = off_runtime(move || {
            queue::outcome(&hosted.ledger.store(), id).map_err(|err| err.to_string())
        })
        .await?;
        if outcome == Some(queue::Outcome::BrokenOff) {
            return Err(format!(
                "A person typed into {name}'s terminal, or a prompt opened in it, while the text was \
                 being typed. It was not submitted, and is not typed again."
            ));
        }
        Ok(())
    }

    /// Gives child `child` message `id`, which waits for it, during the turn it
    /// is in, whatever waits before it. Where the turn is not all that holds
    /// it, or the child's agent takes no message during one, its queue is
    /// delivered as at any other moment. By a caller that holds the child's
    /// typing lock; `quiet` as for [`Self::deliver_to`].
    pub(super) async fn give_now_locked(
        self: &Arc<Self>,
        child: SessionId,
        id: i64,
        quiet: Option<i64>,
    ) -> Delivery {
        // As of now, as [`Self::deliver_locked`] reads them.
        self.read_activity_now().await;
        let given_now = {
            let hosted = Arc::clone(self);
            off_runtime(move || Ok(hosted.given_now(child, id))).await
        };
        if let Ok(Some((recipient, keys, message))) = given_now {
            match self
                .give(child, &recipient, message, Some(&keys), quiet)
                .await
            {
                Gave::Given { during_turn } => {
                    return Delivery {
                        delivered: vec![id],
                        held: None,
                        during_turn,
                    };
                }
                Gave::Failed => return Delivery::default(),
                Gave::LookAgain => {}
            }
        }
        self.deliver_locked(child, quiet).await
    }

    /// Message `id` with what types it during the turn child `child` is in, or
    /// `None` where that cannot be done now.
    fn given_now(&self, child: SessionId, id: i64) -> Option<(Recipient, DuringTurn, Queued)> {
        let waiting = queue::waiting(&self.ledger.store(), child)
            .inspect_err(|err| log_line!("floti host: {err}"))
            .ok()?;
        let message = waiting.into_iter().find(|message| message.id == id)?;
        let recipient = self.recipient_of(child)?;
        if !recipient.session.takes_messages() {
            return None;
        }
        let keys = self.now_keys(child, &recipient, &message)?.clone();
        Some((recipient, keys, message))
    }

    /// The keys that give `message` to `recipient`, child `child`, during the
    /// turn it is in, or `None` where something else holds it too or its agent
    /// takes none then.
    pub(super) fn now_keys<'a>(
        &self,
        child: SessionId,
        recipient: &'a Recipient,
        message: &Queued,
    ) -> Option<&'a DuringTurn> {
        let keys = recipient.input.during_turn.as_ref()?;
        let moment = self.moment_of(child, recipient, message.typed_until);
        queue::may_send_now(&moment).then_some(keys)
    }

    /// Stops the turn in progress of `parent`'s child `name`, with nothing
    /// said to it: the child's name, and whether there was a turn to stop.
    /// Call it from a blocking thread.
    ///
    /// # Errors
    ///
    /// A sentence when the name is not one of the caller's running agents, its
    /// backend has no stop key, or a person's keys or a prompt hold the stop,
    /// as they hold an interrupt with a text. With no text there is nothing to
    /// queue, so it is refused.
    pub(crate) fn stop_childs_turn(
        &self,
        parent: SessionId,
        name: &str,
    ) -> Result<(String, bool), String> {
        let target = self.target_of(parent, name)?;
        self.stop_turn_unless(target.session.id(), false, |moment| {
            queue::holds_a_stop(moment).map(|hold| {
                format!(
                    "{}'s turn was not stopped: {}.",
                    target.name,
                    hold.said(&target.name)
                )
            })
        })
        .map(|stopped| (target.name.clone(), stopped))
        .map_err(|why| {
            if why == NO_STOP_KEY {
                format!("{} {NO_STOP_KEY}", target.name)
            } else {
                why
            }
        })
    }

    /// Takes back message `message`, which `parent`'s child `name` was sent,
    /// if it still waits: the child's name, and what came of it. Call it from
    /// a blocking thread.
    ///
    /// # Errors
    ///
    /// A sentence when the name is not one of the caller's running agents.
    pub(crate) fn cancel_to_child(
        &self,
        parent: SessionId,
        name: &str,
        message: i64,
    ) -> Result<(String, TakeBack), String> {
        let target = self.target_of(parent, name)?;
        self.cancel_from_agent(target.session.id(), Sender::Parent(parent), message)
            .map(|became| (target.name, became))
    }

    /// Takes back message `message` of `sender`'s to `child`, if it still
    /// waits, or says where it stands.
    pub(super) fn cancel_from_agent(
        &self,
        child: SessionId,
        sender: Sender,
        message: i64,
    ) -> Result<TakeBack, String> {
        let turn = self.children.typing_lock(child);
        let _one_at_a_time = turn.blocking_lock();
        let cancelled = queue::cancel_from_agent(&self.ledger.store(), child, sender, message)
            .map_err(|err| err.to_string())?;
        if !cancelled {
            return queue::not_taken_back(&self.ledger.store(), child, sender, message)
                .map_err(|err| err.to_string());
        }
        self.children.news.message_settled();
        // A send that waits for its news waits for nothing now.
        self.children.news.bump();
        // The one behind it may be the next to go.
        self.children.news.queue_moment();
        Ok(TakeBack::Taken)
    }

    /// Delivers child `child`'s queue, in order, for as long as it can take
    /// the next message. The message `quiet` (the one a send is about to
    /// answer for) gives no delivered news when it is typed: its send says
    /// so. A child that has ended, or no longer takes turns, has what waited
    /// for it dropped.
    pub(super) async fn deliver_to(
        self: &Arc<Self>,
        child: SessionId,
        quiet: Option<i64>,
    ) -> Delivery {
        let turn = self.children.typing_lock(child);
        let _one_at_a_time = turn.lock().await;
        self.deliver_locked(child, quiet).await
    }

    /// [`Self::deliver_to`], by a caller that holds child `child`'s typing
    /// lock.
    pub(super) async fn deliver_locked(
        self: &Arc<Self>,
        child: SessionId,
        quiet: Option<i64>,
    ) -> Delivery {
        let mut delivery = Delivery::default();
        // The records as of now, not as of the last pass: a prompt that
        // appeared since is seen before anything is typed, and a pass that
        // saw a turn end has spent what it spent.
        self.read_activity_now().await;
        loop {
            let next = {
                let hosted = Arc::clone(self);
                off_runtime(move || Ok(hosted.next_delivery(child))).await
            };
            let (recipient, message) = match next {
                Ok(Next::Deliver(recipient, message)) => (recipient, message),
                Ok(Next::Held(hold)) => {
                    delivery.held = Some(hold);
                    return delivery;
                }
                Ok(Next::Empty | Next::Gone) => return delivery,
                Err(err) => {
                    log_line!("floti host: {err}");
                    return delivery;
                }
            };
            let id = message.id;
            match self.give(child, &recipient, message, None, quiet).await {
                Gave::Given { .. } => delivery.delivered.push(id),
                Gave::LookAgain => {}
                Gave::Failed => return delivery,
            }
        }
    }

    /// Types `message` into `recipient`, child `child`, during the turn it is
    /// in with `now` as the keys, and keeps what became of it.
    async fn give(
        self: &Arc<Self>,
        child: SessionId,
        recipient: &Recipient,
        message: Queued,
        now: Option<&DuringTurn>,
        quiet: Option<i64>,
    ) -> Gave {
        // Marked just before the submit key: an idle that began after this
        // moment is the end of the turn the message gives, and not the end of
        // a turn its stop key stopped.
        let typed = self.type_message(child, recipient, &message, now).await;
        let hosted = Arc::clone(self);
        let kept = match typed {
            Ok(Typed::Whole(submitted)) => {
                self.lapse_after_grace(&recipient.session, submitted.given);
                self.confirm_after_submit(child, recipient, submitted, message.typed_until);
                let news = quiet != Some(message.id);
                let _ = off_runtime(move || {
                    hosted.delivered_one(child, &message, None, news);
                    Ok(())
                })
                .await;
                return Gave::Given {
                    during_turn: submitted.during_turn,
                };
            }
            // The next look finds the person who typed.
            Ok(Typed::NotBegun) => return Gave::LookAgain,
            Ok(Typed::InPart) => off_runtime(move || hosted.broken_off(&message)).await,
            Ok(Typed::Unsendable(why)) => {
                off_runtime(move || hosted.unsendable(&message, &why)).await
            }
            Err(failed) => {
                let _ = off_runtime(move || {
                    hosted.delivered_one(child, &message, Some(failed.as_str()), false);
                    Ok(())
                })
                .await;
                return Gave::Failed;
            }
        };
        match kept {
            Ok(()) => Gave::LookAgain,
            Err(err) => {
                log_line!("floti host: {err}");
                Gave::Failed
            }
        }
    }

    /// Types `message` into `recipient`, child `child`, with the keys `now`
    /// where it is given during its turn.
    ///
    /// # Errors
    ///
    /// A sentence when it cannot be typed: the terminal takes no more, or that
    /// its typing begins cannot be kept.
    async fn type_message(
        self: &Arc<Self>,
        child: SessionId,
        recipient: &Recipient,
        message: &Queued,
        now: Option<&DuringTurn>,
    ) -> Result<Typed, String> {
        let (session, input) = (&*recipient.session, &recipient.input);
        let id = message.id;
        let mark = |mark: fn(&Store, i64) -> crate::Result<bool>| {
            let hosted = Arc::clone(self);
            off_runtime(move || mark(&hosted.ledger.store(), id).map_err(|err| err.to_string()))
        };
        if message.pictures.is_empty() && now.is_none() {
            if !mark(queue::begin_typing).await? {
                return Ok(Typed::InPart);
            }
            return type_turn(session, input, &message.text, message.interrupt)
                .await
                .map(Typed::Whole);
        }
        let none = || "the agent takes no pictures".to_owned();
        let parts = if message.pictures.is_empty() {
            Ok(vec![(message.text.clone(), input.pause)])
        } else {
            session
                .launch_folder()
                .ok_or_else(none)
                .and_then(|launch| pictures::paths(launch, &message.pictures))
                .and_then(|paths| {
                    input
                        .pastes(&paths, &message.text, NativePaths.style())
                        .ok_or_else(none)
                })
        };
        let parts = match parts {
            Ok(parts) => parts,
            Err(why) => return Ok(Typed::Unsendable(why)),
        };
        let typing = *session.typing().borrow();
        if !mark(queue::begin_typing).await? {
            return Ok(Typed::InPart);
        }
        let until = message.typed_until;
        let may_go_on = || async move {
            // A prompt that opened since the last pass is seen too.
            self.read_activity_now().await;
            let typed = *session.typing().borrow() != typing;
            queue::may_go_on(&self.moment_of(child, recipient, until), typed)
        };
        let typed = match now {
            None => type_parts(session, input, &parts, until, may_go_on).await,
            Some(keys) => {
                let at_work = || queue::may_send_now(&self.moment_of(child, recipient, until));
                type_during_turn(session, input, keys, &parts, until, may_go_on, at_work).await
            }
        };
        if typed == Ok(Typed::NotBegun) {
            mark(|store, id| queue::began_nothing(store, id).map(|()| true)).await?;
        }
        typed
    }

    /// `message` was typed in part and waits no more.
    ///
    /// # Errors
    ///
    /// A sentence when that cannot be kept.
    fn broken_off(&self, message: &Queued) -> Result<(), String> {
        log_line!(
            "floti host: a message was typed in part: a person typed, a prompt opened, or the session \
             or host ended"
        );
        queue::broken_off(&self.ledger.store(), message.id).map_err(|err| err.to_string())?;
        self.children.news.message_settled();
        Ok(())
    }

    /// `message` cannot be typed, for the reason `why`, and waits no more.
    ///
    /// # Errors
    ///
    /// A sentence when that cannot be kept.
    fn unsendable(&self, message: &Queued, why: &str) -> Result<(), String> {
        log_line!("floti host: a queued message is dropped: {why}");
        queue::dropped(&self.ledger.store(), message.id).map_err(|err| err.to_string())?;
        self.children.news.message_settled();
        Ok(())
    }

    /// Takes the turn marked `given` as over once [`UNSEEN_TURN_GRACE`] has
    /// passed with no sign of its end.
    fn lapse_after_grace(self: &Arc<Self>, session: &Arc<Session>, given: u64) {
        let session = Arc::downgrade(session);
        let hosted = Arc::downgrade(self);
        tokio::spawn(lapse_unseen_turn(
            UNSEEN_TURN_GRACE,
            move || {
                session
                    .upgrade()
                    .is_some_and(|session| session.lapse_given_turn(given))
            },
            move || {
                if let Some(hosted) = hosted.upgrade() {
                    // A wait counting the child as working looks again.
                    hosted.children.news.bump();
                    hosted.children.news.queue_moment();
                }
            },
        ));
    }

    /// Watches for the turn `submitted` gave to show in `recipient`'s signals,
    /// and presses its submit key once more if none does in time. What a person
    /// typed up to `typed_until` does not hold that back, as it did not hold
    /// the message. A child is not watched where [`confirm_within`] gives no
    /// bound, nor for a message given during its turn.
    fn confirm_after_submit(
        self: &Arc<Self>,
        child: SessionId,
        recipient: &Recipient,
        submitted: Submitted,
        typed_until: u64,
    ) {
        let Submitted {
            given,
            apart,
            during_turn,
        } = submitted;
        if during_turn {
            return;
        }
        let Some(within) =
            confirm_within(&recipient.input, apart, recipient.signals, recipient.hook)
        else {
            return;
        };
        let hosted = Arc::downgrade(self);
        let session = Arc::clone(&recipient.session);
        let backend = Arc::clone(&recipient.backend);
        let input = recipient.input.clone();
        let (records, signals, hook) = (recipient.records, recipient.signals, recipient.hook);
        let deadline = Instant::now() + within;
        tokio::spawn(async move {
            confirm_turn(session.turn_signs(), given, deadline, || async {
                if let Some(hosted) = hosted.upgrade() {
                    let recipient = Recipient {
                        session: Arc::clone(&session),
                        backend,
                        input,
                        records,
                        signals,
                        hook,
                    };
                    hosted
                        .submit_again(child, &recipient, given, typed_until)
                        .await;
                }
            })
            .await;
        });
    }

    /// Presses child `child`'s submit key once more for the turn marked
    /// `given`, which has not shown, where a second look after a fresh read of
    /// the records says so ([`second_look_due`]).
    async fn submit_again(
        self: &Arc<Self>,
        child: SessionId,
        recipient: &Recipient,
        given: u64,
        typed_until: u64,
    ) {
        let turn = self.children.typing_lock(child);
        let _one_at_a_time = turn.lock().await;
        let session = &recipient.session;
        let due = second_look_due(
            given,
            || self.read_activity_now(),
            || SecondLook {
                ended: session.exit().is_some(),
                given_mark: session.given_mark(),
                shown: session.turn_signs().shown_after(given),
                moment: self.moment_of(child, recipient, typed_until),
            },
        )
        .await;
        if !due {
            return;
        }
        match session.type_for_parent(&recipient.input.submit, Over::NobodyAfter(typed_until)) {
            Ok(false) => {}
            Ok(true) => log_line!(
                "floti host: no turn showed for a message typed into session {}; \
                 its submit key was pressed once more",
                child.0
            ),
            Err(err) => log_line!("floti host: {err}"),
        }
    }

    /// Stops session `id`'s turn, if it is in one with no prompt open
    /// ([`queue::may_stop`]) by its records as of now. Whether there was one
    /// to stop. Call it from a blocking thread of a Tokio runtime.
    ///
    /// A stop `by_person` refuses what an open prompt asks, where the agent
    /// takes an order for it: nobody but a person answers a prompt.
    ///
    /// The session's typing stays locked until the stop has been taken: a
    /// queued message is not read together with the key, and a second stop
    /// asked for meanwhile finds the turn over and presses nothing, where the
    /// key would reach the agent's own prompt.
    ///
    /// # Errors
    ///
    /// A sentence when the agent has no stop key or its terminal takes no
    /// more.
    pub(super) fn stop_turn(&self, id: SessionId, by_person: bool) -> Result<bool, String> {
        self.stop_turn_unless(id, by_person, |_| None)
    }

    /// [`Self::stop_turn`], unless `held` says why the moment holds it, which
    /// is the error then.
    fn stop_turn_unless(
        &self,
        id: SessionId,
        by_person: bool,
        held: impl FnOnce(&Moment) -> Option<String>,
    ) -> Result<bool, String> {
        let turn = self.children.typing_lock(id).blocking_lock_owned();
        if let Some(activity) = self.activity.get() {
            let _ = activity.read_now();
        }
        let Some(recipient) = self.recipient_of(id) else {
            // It ended while this waited.
            return Ok(false);
        };
        let Some(stop) = &recipient.input.stop else {
            return Err(NO_STOP_KEY.to_owned());
        };
        let moment = self.moment_of(id, &recipient, 0);
        if let Some(why) = held(&moment) {
            return Err(why);
        }
        let refusing = by_person && recipient.input.takes_orders;
        if !queue::may_stop(&moment, refusing) {
            return Ok(false);
        }
        press_stop(
            recipient.session,
            (!queue::waits_at_a_prompt(&moment)).then_some(stop.as_slice()),
            recipient.input.clone(),
            turn,
        )
    }

    /// Stops the turns of `ending`, which are ended next, where their agent
    /// takes the order for it ([`Self::to_stop_first`]). Blocking.
    pub(super) fn stop_before_end(&self, ending: &[Arc<Session>]) {
        let folders: Vec<PathBuf> = ending
            .iter()
            .filter_map(|session| self.to_stop_first(session))
            .collect();
        for session in ending {
            session.begin_ending();
        }
        std::thread::scope(|scope| {
            for folder in &folders {
                scope.spawn(|| stop_and_wait(folder));
            }
        });
    }

    /// The launch folder of `session` where it is to be ordered to stop
    /// ([`stop_and_wait`]) before it is ended: its agent takes the order, and
    /// it does not say that it rests. Another program of that agent may take up
    /// a turn that is cut off.
    pub(in crate::server::hosted) fn to_stop_first(&self, session: &Session) -> Option<PathBuf> {
        let rests = session
            .reported_status()
            .is_some_and(|status| activity_of_report(&status) == Some(SessionActivity::Idle));
        if rests {
            return None;
        }
        let recipient = self.recipient_of(session.id())?;
        order_folder(session, &recipient.input)
    }

    /// What child `child`'s queue holds first, and whether it can be typed.
    fn next_delivery(&self, child: SessionId) -> Next {
        let waiting = queue::waiting(&self.ledger.store(), child);
        let waiting = match waiting {
            Ok(waiting) => waiting,
            Err(err) => {
                log_line!("floti host: {err}");
                return Next::Empty;
            }
        };
        let Some(first) = waiting.into_iter().next() else {
            return Next::Empty;
        };
        let recipient = self.recipient_of(child);
        let Some(recipient) = recipient.filter(|one| one.session.takes_messages()) else {
            let dropped = {
                let store = self.ledger.store();
                if self.leaves_running(&store, child) {
                    // What waits goes to the session the next host reopens it
                    // as.
                    return Next::Gone;
                }
                queue::drop_waiting(&store, child)
            };
            match dropped {
                Ok(0) => {}
                Ok(_) => self.children.news.message_settled(),
                Err(err) => log_line!("floti host: {err}"),
            }
            return Next::Gone;
        };
        let moment = self.moment_of(child, &recipient, first.typed_until);
        match queue::hold(&moment, first.interrupt) {
            Some(hold) => Next::Held(hold),
            None => Next::Deliver(Box::new(recipient), first),
        }
    }

    /// Session `child`, while it runs and takes typed turns. It takes what is
    /// kept of the children, so not with the store held.
    pub(super) fn recipient_of(&self, child: SessionId) -> Option<Recipient> {
        let session = self.sessions.get(child)?;
        let record = crate::server::records::read_record(&self.ledger.store(), child).ok()?;
        let backend = self.find_backend(&record.backend)?;
        let input = backend.input()?;
        let records = backend.status().is_some();
        let origin = backend.status_origin();
        let signals = tells_its_turns(
            origin,
            session.reported_status().is_some(),
            self.children.news.first_word_due(child),
        );
        let hook = origin == StatusOrigin::Hook;
        Some(Recipient {
            session,
            backend: Arc::clone(backend),
            input,
            records,
            signals,
            hook,
        })
    }

    /// Where child `child` stands now, for the queue's gates on a message that
    /// what a person typed up to `typed_until` does not hold.
    pub(super) fn moment_of(
        &self,
        child: SessionId,
        recipient: &Recipient,
        typed_until: u64,
    ) -> Moment {
        let session = &recipient.session;
        let (reported, _) = signals_of(session, Some(&recipient.backend));
        // A backend's records are read by the pass, and win over a report, as
        // the pass has them. A program's own report is the session's as it
        // stands, newer than any pass, so it is read here.
        let activity = match &reported {
            Some(status) if !recipient.records => activity_of_report(status),
            _ => None,
        }
        .or_else(|| self.children.news.activity_of(child));
        Moment {
            person_typed: session.person_typed_after(typed_until),
            at_a_prompt: matches!(
                &reported,
                Some(status) if status.report.state == ReportState::Blocked
            ),
            ready: session
                .launch_folder()
                .is_none_or(|folder| recipient.backend.readiness(folder) == Readiness::Ready),
            activity,
            begun: activity.is_some() || self.children.news.has_begun(child),
            signals: recipient.signals || activity.is_some(),
            given_a_turn: session.given_a_turn(),
        }
    }

    /// Message `message` has been typed into child `child`, or typing it
    /// failed with `failed`: it waits no more, and unless the send that
    /// queued it is answering for it (`news` false) or its parent did not send it, its
    /// parent hears that it was delivered. One that could not be typed is
    /// dropped, since a terminal that takes no more keys is one that is
    /// ending. A send waiting for it looks again either way.
    fn delivered_one(&self, child: SessionId, message: &Queued, failed: Option<&str>, news: bool) {
        let store = self.ledger.store();
        if let Some(err) = failed {
            log_line!("floti host: a queued message could not be typed: {err}");
            if let Err(err) = queue::dropped(&store, message.id) {
                log_line!("floti host: {err}");
            }
            drop(store);
            self.children.news.message_settled();
            return;
        }
        if let Err(err) = queue::delivered(&store, message.id) {
            log_line!("floti host: {err}");
        }
        drop(store);
        // A peer's or a client's message is no news of the recipient's for
        // its parent, which did not send it.
        if news && message.from_parent {
            self.write_news(
                child,
                EventKind::Delivered,
                &Facts {
                    state: message.interrupt.then(|| inbox::INTERRUPTED.to_owned()),
                    detail: Some(message.text.trim().to_owned()),
                    exit_code: None,
                },
            );
        }
        self.children.news.message_settled();
    }

    /// Delivers every child's queue as far as it can be now, each child's on
    /// its own so that one being typed into holds up no other.
    pub(crate) async fn deliver_queued(self: &Arc<Self>) {
        let hosted = Arc::clone(self);
        let children = off_runtime(move || {
            queue::children_waiting(&hosted.ledger.store()).map_err(|err| err.to_string())
        })
        .await;
        match children {
            Ok(children) => {
                for child in children {
                    let hosted = Arc::clone(self);
                    tokio::spawn(async move {
                        hosted.deliver_to(child, None).await;
                    });
                }
            }
            Err(err) => log_line!("floti host: {err}"),
        }
    }

    /// The moments a queued message may have become deliverable.
    pub(crate) fn queue_moments(&self) -> watch::Receiver<u64> {
        self.children.news.queue_moments()
    }

    /// The running child of `parent` called `name`, with its backend's input.
    fn target_of(&self, parent: SessionId, name: &str) -> Result<Target, String> {
        let (child, session) = {
            let store = self.ledger.store();
            let facts = rows::parent_facts(&store, parent).map_err(|err| err.to_string())?;
            let children = rows::children_of(&store, parent, facts.conversation_id.as_deref())
                .map_err(|err| err.to_string())?;
            let asked = name.trim();
            let Some(found) = children
                .iter()
                .rev()
                .find(|child| child.name.eq_ignore_ascii_case(asked))
            else {
                let running: Vec<&rows::ChildRow> = children
                    .iter()
                    .filter(|child| child.running && self.sessions.get(child.id).is_some())
                    .collect();
                return Err(format!("{} {TO_A_PEER}", not_found(name, &running)));
            };
            if found.is_command() {
                return Err(format!(
                    "{} is a command child, and a command child takes no turns, so nothing was sent. \
                     Wait on it for its exit code and last lines, or stop it.",
                    found.name
                ));
            }
            let session = self.sessions.get(found.id);
            let session = session.filter(|session| found.running && session.takes_messages());
            (
                (found.name.clone(), found.backend.clone()),
                session.ok_or_else(|| {
                    format!(
                        "{} has ended, so it takes nothing more. Resume it with agents_start \
                         resume to give it another turn.",
                        found.name
                    )
                })?,
            )
        };
        let (name, backend) = child;
        let input = self
            .find_backend(&floti_protocol::BackendId::new(backend))
            .and_then(|backend| backend.input())
            .ok_or_else(|| format!("{name} takes no typed turns: it is not an agent."))?;
        Ok(Target {
            session,
            name,
            input,
        })
    }
}

/// Delivers the queues at each moment one may have become deliverable, and
/// once when it starts, for what was queued before a host restart. It ends
/// with the host.
pub(crate) async fn deliver_at_each_moment(
    mut moments: watch::Receiver<u64>,
    hosted: Weak<Hosted>,
) {
    moments.mark_changed();
    while moments.changed().await.is_ok() {
        let Some(hosted) = hosted.upgrade() else {
            return;
        };
        hosted.deliver_queued().await;
    }
}

/// Whether a child doing `activity` is still at work for a wait: anything but
/// at rest or waiting on a person, and at rest with a message waiting in its
/// queue (`queued`), which it is yet to be given, or with the turn a message
/// gave it in hand (`given`): one typed a moment ago may not show yet, and is
/// work until the host sees it end or it lapses unseen.
pub(super) fn still_working(activity: Option<SessionActivity>, queued: bool, given: bool) -> bool {
    match activity {
        Some(SessionActivity::Waiting) => false,
        Some(SessionActivity::Idle | SessionActivity::Error) => queued || given,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use crate::agent::Chord;

    use super::*;

    /// A child as the tests see it: the keys pressed, each with the instant
    /// of the clock it was pressed at, its signs, and a clock of its own for
    /// them.
    #[derive(Default)]
    struct Fake {
        pressed: Mutex<Vec<(Instant, Vec<u8>)>>,
        signs: TurnSigns,
        clock: std::sync::atomic::AtomicU64,
        in_hand: std::sync::atomic::AtomicBool,
        gave_none: std::sync::atomic::AtomicBool,
        /// When a person last typed, or 0.
        person_typed: std::sync::atomic::AtomicU64,
        /// How many parts its terminal takes before it takes no more; none
        /// for one that takes all.
        takes: Option<usize>,
        /// How long after a key or a paste it draws it, where it does, and
        /// since when its clock runs.
        draws: Option<(Instant, Duration)>,
    }

    /// A clock that moves with Tokio's, a millisecond for each.
    fn ms(since: Duration) -> u64 {
        u64::try_from(since.as_millis()).unwrap()
    }

    impl Fake {
        fn sent(&self) -> Vec<Vec<u8>> {
            self.pressed
                .lock()
                .unwrap()
                .iter()
                .map(|(_, bytes)| bytes.clone())
                .collect()
        }

        fn at(&self, n: usize) -> Instant {
            self.pressed.lock().unwrap()[n].0
        }

        /// Its clock moves on, and a pass at that moment finds it doing
        /// `activity` (idle since that moment).
        fn pass(&self, activity: SessionActivity) {
            let now = self.clock.fetch_add(10, Ordering::SeqCst) + 10;
            self.signs.saw(Some(activity), Some(now), now);
        }
    }

    impl Child for Fake {
        fn press(&self, bytes: &[u8]) -> Result<(), String> {
            self.pressed
                .lock()
                .unwrap()
                .push((Instant::now(), bytes.to_vec()));
            Ok(())
        }

        fn press_over_nobody(&self, bytes: &[u8], typed_until: u64) -> Result<bool, String> {
            if self.person_typed.load(Ordering::SeqCst) > typed_until {
                return Ok(false);
            }
            if self.takes == Some(self.sent().len()) {
                return Err("it has ended".to_owned());
            }
            self.press(bytes).map(|()| true)
        }

        fn now(&self) -> u64 {
            let runs = self.draws.map_or(0, |(since, _)| ms(since.elapsed()));
            self.clock.load(Ordering::SeqCst) + runs
        }

        fn give_a_turn(&self) -> u64 {
            self.clock.fetch_add(1, Ordering::SeqCst) + 1
        }

        fn gave_no_turn(&self, _: u64) {
            self.gave_none.store(true, Ordering::SeqCst);
        }

        fn turn_in_hand(&self) -> bool {
            self.in_hand.load(Ordering::SeqCst)
        }

        fn signs(&self) -> &TurnSigns {
            &self.signs
        }

        fn wrote_at(&self) -> u64 {
            let Some((since, after)) = self.draws else {
                return 0;
            };
            let pressed = self.pressed.lock().unwrap();
            let drawn = pressed.iter().rev().map(|(at, _)| *at + after);
            drawn
                .filter(|drawn| *drawn <= Instant::now())
                .map(|drawn| self.clock.load(Ordering::SeqCst) + ms(drawn - since))
                .next()
                .unwrap_or(0)
        }

        fn folder(&self) -> Option<&Path> {
            None
        }
    }

    const PAUSE: Duration = Duration::from_millis(250);
    const WITHIN: Duration = Duration::from_secs(2);

    fn input() -> AgentInput {
        AgentInput::bracketed(b"\r", Some(b"\x1b"), PAUSE, WITHIN).with_commands('/')
    }

    /// Lets every task that can run, run.
    async fn settle() {
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
    }

    const PICTURE_PAUSE: Duration = Duration::from_secs(1);

    /// Two pictures and a text, for an agent that attaches a pasted path.
    fn parts() -> [(String, Duration); 3] {
        [
            ("/a.png".to_owned(), PICTURE_PAUSE),
            ("/b.png".to_owned(), PICTURE_PAUSE),
            ("look".to_owned(), PAUSE),
        ]
    }

    /// When the message with [`parts`] was sent.
    const SENT: u64 = 100;

    /// Types [`parts`], with `may_go_on` asked before each but the first.
    async fn with_pictures<F: Future<Output = bool>>(
        child: &Fake,
        may_go_on: impl Fn() -> F,
    ) -> Typed {
        type_parts(child, &input(), &parts(), SENT, may_go_on)
            .await
            .unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn each_part_is_a_paste_with_its_pause_after_it_and_one_submit_key_follows() {
        let child = Fake::default();
        let typed = with_pictures(&child, || async { true }).await;
        assert!(matches!(typed, Typed::Whole(_)));
        assert_eq!(
            child.sent(),
            [
                input().paste("/a.png"),
                input().paste("/b.png"),
                input().paste("look"),
                b"\r".to_vec()
            ]
        );
        assert_eq!(child.at(1) - child.at(0), PICTURE_PAUSE);
        assert_eq!(child.at(2) - child.at(1), PICTURE_PAUSE);
        assert_eq!(child.at(3) - child.at(2), PAUSE);
    }

    #[tokio::test(start_paused = true)]
    async fn a_person_typing_or_a_prompt_between_two_parts_ends_the_typing_there() {
        // The parts are two pictures, the text and the submit key: `before`
        // is the first that something comes before.
        for before in 1..4 {
            for person in [true, false] {
                let child = Fake::default();
                let asked = std::sync::atomic::AtomicUsize::new(0);
                let typed = with_pictures(&child, || async {
                    let here = asked.fetch_add(1, Ordering::SeqCst) + 1 == before;
                    // Their key lands after the look and before the bytes; a
                    // prompt is what the look finds.
                    if here && person {
                        child.person_typed.store(SENT + 1, Ordering::SeqCst);
                    }
                    person || !here
                })
                .await;
                assert_eq!(typed, Typed::InPart, "before part {before}");
                assert_eq!(child.sent().len(), before);
                // The turn is marked just before the submit key, and taken
                // back where that is not pressed.
                let taken_back = child.gave_none.load(Ordering::SeqCst);
                assert_eq!(taken_back, person && before == 3);
            }
        }
        let child = Fake::default();
        child.person_typed.store(SENT + 1, Ordering::SeqCst);
        let typed = with_pictures(&child, || async { true }).await;
        assert_eq!((typed, child.sent().len()), (Typed::NotBegun, 0));
        // What they typed before they sent the message holds none of it.
        let child = Fake::default();
        child.person_typed.store(SENT, Ordering::SeqCst);
        let typed = with_pictures(&child, || async { true }).await;
        assert!(matches!(typed, Typed::Whole(_)));
    }

    /// How long the agent of [`during_a_turn`] waits for the rest of a chord.
    const LAPSES: Duration = Duration::from_secs(3);

    /// Gives [`parts`] during a turn, entered by `e` and read at once by `n`
    /// and then `o`.
    async fn during_a_turn<F: Future<Output = bool>>(
        child: &Fake,
        may_go_on: impl Fn() -> F,
        at_work: impl Fn() -> bool,
    ) -> Typed {
        let chord = Chord {
            keys: vec![b"n".to_vec(), b"o".to_vec()],
            lapses_after: LAPSES,
        };
        let input = input().during_a_turn(b"e", Some(chord));
        let keys = input.during_turn.clone().unwrap();
        type_during_turn(child, &input, &keys, &parts(), SENT, may_go_on, at_work)
            .await
            .unwrap()
    }

    fn during(typed: &Typed) -> Option<bool> {
        match typed {
            Typed::Whole(submitted) => Some(submitted.during_turn),
            _ => None,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_message_given_during_a_turn_is_its_parts_the_key_that_enters_it_and_each_one_after()
    {
        let child = Fake::default();
        let typed = during_a_turn(&child, || async { true }, || true).await;
        assert_eq!(during(&typed), Some(true));
        assert_eq!(
            child.sent()[2..],
            [
                input().paste("look"),
                b"e".to_vec(),
                b"n".to_vec(),
                b"o".to_vec()
            ]
        );
        assert_eq!(child.at(4) - child.at(3), PAUSE);
        assert_eq!(child.at(5) - child.at(4), PAUSE);
    }

    #[tokio::test(start_paused = true)]
    async fn a_message_whose_turn_ended_as_it_was_pasted_is_an_ordinary_turn() {
        let child = Fake::default();
        let typed = during_a_turn(&child, || async { true }, || false).await;
        assert_eq!(
            during(&typed),
            Some(false),
            "it may get the second submit key"
        );
        assert_eq!(child.sent()[3..], [b"\r".to_vec()]);
    }

    #[tokio::test(start_paused = true)]
    async fn what_comes_before_the_key_that_enters_a_message_ends_it_and_after_it_only_the_next_key()
     {
        // The looks are before the second and third parts, before the key that
        // enters it, and before each after that.
        for before in 1..6 {
            for person in [true, false] {
                let child = Fake::default();
                let asked = std::sync::atomic::AtomicUsize::new(0);
                let look = || async {
                    let here = asked.fetch_add(1, Ordering::SeqCst) + 1 == before;
                    if here && person {
                        child.person_typed.store(SENT + 1, Ordering::SeqCst);
                    }
                    person || !here
                };
                let typed = during_a_turn(&child, look, || true).await;
                assert_eq!(during(&typed), (before >= 4).then_some(true));
                assert_eq!(child.sent().len(), before);
            }
        }
        // The turn ends once it is entered: a key would meet the next one.
        // What may be read as the rest of a chord waits until that has lapsed.
        for (entered, last, held) in [(4, b"e", PAUSE), (5, b"n", PAUSE + LAPSES)] {
            let child = Fake::default();
            let look = || async {
                if child.sent().len() == entered {
                    child.pass(SessionActivity::Idle);
                }
                true
            };
            let typed = during_a_turn(&child, look, || true).await;
            assert_eq!(during(&typed), Some(true));
            assert_eq!(child.sent().last(), Some(&last.to_vec()));
            assert_eq!(Instant::now() - child.at(entered - 1), held);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_terminal_that_takes_no_more_after_the_first_part_leaves_it_typed_in_part() {
        for takes in 0..4 {
            let child = Fake {
                takes: Some(takes),
                ..Fake::default()
            };
            let typed = type_parts(&child, &input(), &parts(), SENT, || async { true }).await;
            assert_eq!(typed.ok(), (takes > 0).then_some(Typed::InPart), "{takes}");
            assert_eq!(child.sent().len(), takes);
            assert_eq!(child.gave_none.load(Ordering::SeqCst), takes == 3);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_text_is_one_paste_and_the_submit_key_comes_only_after_the_pause() {
        let child = Fake::default();
        let started = Instant::now();
        let input = input();
        let turn = type_turn(&child, &input, "one\ntwo", false);
        tokio::pin!(turn);

        // Nothing but the paste has been pressed while the pause runs.
        tokio::select! {
            biased;
            result = &mut turn => panic!("finished before the pause: {result:?}"),
            () = tokio::time::sleep(PAUSE - Duration::from_millis(1)) => {}
        }
        assert_eq!(child.sent(), [b"\x1b[200~one\ntwo\x1b[201~".to_vec()]);
        assert_eq!(child.at(0), started);

        let given = turn.await.unwrap().given;
        assert_eq!(child.sent()[1], b"\r".to_vec());
        assert_eq!(child.at(1) - child.at(0), PAUSE);
        // The turn is marked just before its submit key.
        assert_eq!(given, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupt_presses_the_stop_key_first_and_pastes_once_the_stopped_turn_ends_then_submits_after_the_pause()
     {
        let child = Arc::new(Fake::default());
        let typing = tokio::spawn({
            let child = Arc::clone(&child);
            async move { type_turn(&*child, &input(), "instead", true).await }
        });
        // The pause passes; no pass has seen the turn the stop key stops end,
        // nor even begin: a turn begun a moment ago may not have shown yet.
        tokio::time::sleep(PAUSE).await;
        settle().await;
        assert_eq!(child.sent(), [b"\x1b".to_vec()]);
        child.pass(SessionActivity::Idle);
        typing.await.unwrap().unwrap();
        assert_eq!(
            child.sent(),
            [
                b"\x1b".to_vec(),
                b"\x1b[200~instead\x1b[201~".to_vec(),
                b"\r".to_vec()
            ]
        );
        assert_eq!(child.at(1) - child.at(0), PAUSE);
        assert_eq!(child.at(2) - child.at(1), PAUSE);
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupt_of_a_child_at_work_pastes_once_its_signals_show_the_stopped_turn_ended() {
        let child = Arc::new(Fake::default());
        child.pass(SessionActivity::Busy);
        let typing = tokio::spawn({
            let child = Arc::clone(&child);
            async move { type_turn(&*child, &input(), "instead", true).await }
        });
        tokio::time::sleep(WITHIN / 2).await;
        settle().await;
        // Only the stop key, though the pause has long passed.
        assert_eq!(child.sent(), [b"\x1b".to_vec()]);

        // Still at work at the next pass; then at rest, since after the stop.
        child.pass(SessionActivity::Busy);
        settle().await;
        assert_eq!(child.sent().len(), 1);
        child.pass(SessionActivity::Idle);
        settle().await;
        assert_eq!(
            child.sent().len(),
            2,
            "the paste follows the stopped turn's end"
        );
        assert_eq!(child.at(1) - child.at(0), WITHIN / 2);
        typing.await.unwrap().unwrap();
        assert_eq!(child.sent()[2], b"\r".to_vec());
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupt_pastes_as_before_once_the_bound_passes_with_no_end_shown() {
        let child = Fake::default();
        child.pass(SessionActivity::Busy);
        type_turn(&child, &input(), "instead", true).await.unwrap();
        assert_eq!(child.sent().len(), 3);
        assert_eq!(child.at(1) - child.at(0), WITHIN);
        assert_eq!(child.at(2) - child.at(1), PAUSE);
    }

    #[tokio::test(start_paused = true)]
    async fn a_second_stop_waits_until_the_first_has_ended_the_turn() {
        let child = Arc::new(Fake::default());
        child.pass(SessionActivity::Busy);
        let typing = Arc::new(tokio::sync::Mutex::new(()));
        let turn = Arc::clone(&typing).lock_owned().await;
        press_stop(Arc::clone(&child), Some(b"\x1b"), input(), turn).unwrap();
        assert_eq!(child.sent(), [b"\x1b".to_vec()]);

        // The key's pause has passed, and the turn has not been seen to end:
        // a second stop looking now would find it still going.
        tokio::time::sleep(PAUSE * 2).await;
        settle().await;
        assert!(typing.try_lock().is_err());
        child.pass(SessionActivity::Idle);
        settle().await;
        assert!(typing.try_lock().is_ok());
        assert_eq!(child.sent().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupt_of_an_agent_with_no_stop_key_is_refused_before_any_key_is_pressed() {
        let child = Fake::default();
        let mut input = input();
        input.stop = None;
        let refused = type_turn(&child, &input, "instead", true)
            .await
            .unwrap_err();
        assert!(refused.contains("no key that stops a turn"), "{refused}");
        assert!(child.sent().is_empty());
        // The same agent takes the text without an interrupt.
        type_turn(&child, &input, "instead", false).await.unwrap();
        assert_eq!(child.sent().len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_turn_that_shows_within_the_bound_gets_no_second_submit_key() {
        use std::sync::atomic::AtomicUsize;

        for shows in [
            SessionActivity::Busy,
            SessionActivity::Waiting,
            SessionActivity::Idle,
        ] {
            let child = Arc::new(Fake::default());
            child.pass(SessionActivity::Idle);
            let given = type_turn(&*child, &input(), "go", false)
                .await
                .unwrap()
                .given;
            let again = Arc::new(AtomicUsize::new(0));
            let confirming = tokio::spawn({
                let (child, again) = (Arc::clone(&child), Arc::clone(&again));
                async move {
                    confirm_turn(
                        &child.signs,
                        given,
                        Instant::now() + WITHIN,
                        || async move {
                            again.fetch_add(1, Ordering::SeqCst);
                        },
                    )
                    .await
                }
            });
            tokio::time::sleep(WITHIN - Duration::from_millis(1)).await;
            settle().await;
            assert!(!confirming.is_finished());
            // A pass finds it at work or asking, or at rest since after the
            // key: a turn too short to see at work.
            child.pass(shows);
            assert!(!confirming.await.unwrap(), "{shows:?}");
            assert_eq!(again.load(Ordering::SeqCst), 0, "{shows:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_turn_that_does_not_show_gets_the_submit_key_once_more_at_the_bound_and_never_again()
    {
        use std::sync::atomic::AtomicUsize;

        let child = Arc::new(Fake::default());
        child.pass(SessionActivity::Idle);
        let given = type_turn(&*child, &input(), "go", false)
            .await
            .unwrap()
            .given;
        let submitted = Instant::now();
        let again = Arc::new(AtomicUsize::new(0));
        let confirming = tokio::spawn({
            let (child, again) = (Arc::clone(&child), Arc::clone(&again));
            async move {
                confirm_turn(
                    &child.signs,
                    given,
                    Instant::now() + WITHIN,
                    || async move {
                        again.fetch_add(1, Ordering::SeqCst);
                        assert_eq!(Instant::now() - submitted, WITHIN);
                    },
                )
                .await
            }
        });
        // Passes that find it still at rest since before the key are no turn.
        tokio::time::sleep(WITHIN / 2).await;
        child
            .signs
            .saw(Some(SessionActivity::Idle), Some(0), given + 5);
        settle().await;
        assert_eq!(again.load(Ordering::SeqCst), 0);
        assert!(confirming.await.unwrap());
        assert_eq!(again.load(Ordering::SeqCst), 1);
        // Long after, nothing more: the confirmation is done.
        tokio::time::sleep(WITHIN * 10).await;
        assert_eq!(again.load(Ordering::SeqCst), 1);
    }

    /// A child whose first turn has been seen to end and that is at rest
    /// since: two rests, a turn too short to see between them.
    fn plainly_idle() -> Fake {
        let child = Fake::default();
        child.pass(SessionActivity::Idle);
        child.pass(SessionActivity::Idle);
        // Time goes on before anything is sent.
        child.clock.fetch_add(5, Ordering::SeqCst);
        child
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupt_of_a_plainly_idle_child_pastes_after_the_pause_without_waiting_the_bound()
    {
        let child = plainly_idle();
        type_turn(&child, &input(), "instead", true).await.unwrap();
        assert_eq!(child.sent().len(), 3);
        assert_eq!(child.at(1) - child.at(0), PAUSE);
        assert_eq!(child.at(2) - child.at(1), PAUSE);
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupt_waits_for_a_turn_a_message_gave_that_has_not_shown() {
        // Idle as far as any pass saw, but a message's turn is in hand: it may
        // have begun a moment ago, unseen.
        let child = plainly_idle();
        child.in_hand.store(true, Ordering::SeqCst);
        type_turn(&child, &input(), "instead", true).await.unwrap();
        assert_eq!(child.at(1) - child.at(0), WITHIN);
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupt_waits_for_a_child_whose_opening_task_has_not_been_seen_to_end() {
        // One rest only: the one it began at, before its opening task.
        let child = Fake::default();
        child.pass(SessionActivity::Idle);
        type_turn(&child, &input(), "instead", true).await.unwrap();
        assert_eq!(child.at(1) - child.at(0), WITHIN);
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupt_waits_for_a_child_last_seen_at_work() {
        let child = plainly_idle();
        child.pass(SessionActivity::Busy);
        type_turn(&child, &input(), "instead", true).await.unwrap();
        assert_eq!(child.at(1) - child.at(0), WITHIN);
    }

    #[tokio::test(start_paused = true)]
    async fn an_interrupt_of_a_plain_command_line_never_waits_on_signals() {
        let child = Fake::default();
        child.pass(SessionActivity::Busy);
        let plain = AgentInput::from_words(Some("enter"), Some("ctrl-c"))
            .unwrap()
            .expect("it takes turns");
        type_turn(&child, &plain, "instead", true).await.unwrap();
        assert_eq!(child.at(1) - child.at(0), plain.pause);
    }

    #[test]
    fn only_a_program_that_reports_from_its_start_is_waited_for_before_it_has_reported() {
        assert!(tells_its_turns(StatusOrigin::OwnReports, false, true));
        // Taken back from the keeper: it is not waited for until it reports.
        assert!(!tells_its_turns(StatusOrigin::OwnReports, false, false));
        assert!(tells_its_turns(StatusOrigin::OwnReports, true, false));
        assert!(tells_its_turns(StatusOrigin::Records, false, false));
        // A program that may never report is waited for only once it has.
        for origin in [StatusOrigin::Hook, StatusOrigin::Reports] {
            assert!(!tells_its_turns(origin, false, true), "{origin:?}");
            assert!(tells_its_turns(origin, true, false), "{origin:?}");
        }
    }

    #[test]
    fn a_plain_command_line_is_never_watched_for_its_turn_whatever_it_reports() {
        let plain = AgentInput::from_words(Some("enter"), None)
            .unwrap()
            .expect("it takes turns");
        for (signals, hook) in [(true, false), (false, true), (true, true), (false, false)] {
            assert_eq!(
                confirm_within(&plain, false, signals, hook),
                None,
                "{signals} {hook}"
            );
        }
        // An agent that declares a bound is watched when anything tells its
        // turns, and not otherwise.
        assert_eq!(confirm_within(&input(), false, true, false), Some(WITHIN));
        assert_eq!(confirm_within(&input(), false, false, true), Some(WITHIN));
        assert_eq!(confirm_within(&input(), false, false, false), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_command_drawn_before_the_key_never_gets_a_second_one_and_any_other_text_may() {
        // It draws at once, as late as the pause allows, or not in time: read
        // late, the key may have been read with the paste.
        for (after, apart) in [
            (Duration::from_millis(10), true),
            (PAUSE, true),
            (PAUSE + Duration::from_millis(1), false),
        ] {
            let child = || {
                let child = Fake {
                    draws: Some((Instant::now(), after)),
                    ..Fake::default()
                };
                child.clock.store(10_000, Ordering::SeqCst);
                child
            };
            let submitted = type_turn(&child(), &input(), "/model", false).await;
            assert_eq!(submitted.unwrap().apart, apart, "{after:?}");
            // Whatever was drawn, a message is never left unsent.
            let submitted = type_turn(&child(), &input(), "look at /model", false).await;
            assert!(!submitted.unwrap().apart, "{after:?}");
            let typed = type_parts(&child(), &input(), &parts(), 10_000, || async { true }).await;
            assert!(matches!(typed, Ok(Typed::Whole(submitted)) if !submitted.apart));
            for (signals, hook) in [(true, false), (false, true)] {
                let watched = confirm_within(&input(), apart, signals, hook);
                assert_eq!(watched, (!apart).then_some(WITHIN), "{after:?}");
            }
        }
    }

    #[test]
    fn what_an_agent_wrote_says_it_read_the_paste_only_where_it_was_still_before() {
        let pause = ms(PAUSE);
        assert!(took_the_paste(0, 1_000, 1_001, PAUSE));
        assert!(took_the_paste(1_000 - pause, 1_000, 1_200, PAUSE));
        // It has written nothing since.
        assert!(!took_the_paste(0, 1_000, 1_000, PAUSE));
        // It may be drawing the end of the turn before.
        assert!(!took_the_paste(1_001 - pause, 1_000, 1_200, PAUSE));
    }

    const GIVEN: u64 = 40;

    /// A second look at which every gate lets the key be pressed again.
    fn due() -> SecondLook {
        SecondLook {
            ended: false,
            given_mark: GIVEN,
            shown: false,
            moment: Moment {
                person_typed: false,
                at_a_prompt: false,
                ready: true,
                activity: Some(SessionActivity::Idle),
                begun: true,
                signals: true,
                given_a_turn: true,
            },
        }
    }

    #[test]
    fn the_submit_key_is_pressed_again_when_every_gate_lets_it() {
        assert!(submit_again_due(GIVEN, &due()));
    }

    #[test]
    fn the_submit_key_is_not_pressed_again_for_a_child_that_ended() {
        assert!(!submit_again_due(
            GIVEN,
            &SecondLook {
                ended: true,
                ..due()
            }
        ));
    }

    #[test]
    fn the_submit_key_is_not_pressed_again_once_another_message_was_typed_or_the_turn_ended() {
        // A second message's mark.
        assert!(!submit_again_due(
            GIVEN,
            &SecondLook {
                given_mark: GIVEN + 7,
                ..due()
            }
        ));
        // Its end seen, or lapsed.
        assert!(!submit_again_due(
            GIVEN,
            &SecondLook {
                given_mark: 0,
                ..due()
            }
        ));
    }

    #[test]
    fn the_submit_key_is_not_pressed_again_for_a_turn_that_showed_after_all() {
        assert!(!submit_again_due(
            GIVEN,
            &SecondLook {
                shown: true,
                ..due()
            }
        ));
    }

    #[test]
    fn the_submit_key_is_not_pressed_again_where_the_queues_gates_hold_it() {
        let gated = |moment: Moment| SecondLook { moment, ..due() };
        let base = due().moment;
        // Blocked on a permission prompt or any dialog: Enter would answer it.
        assert!(!submit_again_due(
            GIVEN,
            &gated(Moment {
                at_a_prompt: true,
                ..base
            })
        ));
        assert!(!submit_again_due(
            GIVEN,
            &gated(Moment {
                activity: Some(SessionActivity::Waiting),
                ..base
            })
        ));
        assert!(!submit_again_due(
            GIVEN,
            &gated(Moment {
                person_typed: true,
                ..base
            })
        ));
        assert!(!submit_again_due(
            GIVEN,
            &gated(Moment {
                signals: false,
                activity: None,
                ..base
            })
        ));
    }

    #[tokio::test]
    async fn the_second_look_is_taken_after_a_fresh_read_of_the_records() {
        // The fresh read finds the turn: a look taken before it would not.
        let signs = TurnSigns::default();
        let due_now = second_look_due(
            GIVEN,
            || async { signs.saw(Some(SessionActivity::Busy), None, GIVEN + 1) },
            || SecondLook {
                shown: signs.shown_after(GIVEN),
                ..due()
            },
        )
        .await;
        assert!(!due_now);
        // A read that finds nothing new leaves it due.
        let quiet = TurnSigns::default();
        assert!(
            second_look_due(
                GIVEN,
                || async {},
                || SecondLook {
                    shown: quiet.shown_after(GIVEN),
                    ..due()
                },
            )
            .await
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_turn_a_message_gave_lapses_after_the_grace_and_marks_a_moment_only_if_still_in_hand()
     {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let moments = Arc::new(AtomicUsize::new(0));
        let lapse = |in_hand: bool| {
            let moments = Arc::clone(&moments);
            tokio::spawn(lapse_unseen_turn(
                UNSEEN_TURN_GRACE,
                move || in_hand,
                move || {
                    moments.fetch_add(1, Ordering::SeqCst);
                },
            ))
        };
        let still = lapse(true);
        let seen = lapse(false);
        tokio::time::advance(UNSEEN_TURN_GRACE - Duration::from_millis(1)).await;
        tokio::task::yield_now().await;
        assert_eq!(moments.load(Ordering::SeqCst), 0);
        assert!(!still.is_finished());
        tokio::time::advance(Duration::from_millis(1)).await;
        still.await.unwrap();
        seen.await.unwrap();
        // The turn whose end was seen, or that a later message replaced,
        // marks nothing.
        assert_eq!(moments.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_child_at_rest_with_a_message_queued_is_still_at_work_for_a_wait() {
        assert!(!still_working(Some(SessionActivity::Idle), false, false));
        assert!(!still_working(Some(SessionActivity::Waiting), false, false));
        assert!(still_working(Some(SessionActivity::Busy), false, false));
        assert!(still_working(None, false, false));
        assert!(still_working(Some(SessionActivity::Idle), true, false));
        assert!(still_working(Some(SessionActivity::Error), true, false));
        // One that needs a person is the user's, queued message or not.
        assert!(!still_working(Some(SessionActivity::Waiting), true, false));
    }

    #[test]
    fn a_child_at_rest_with_the_turn_a_message_gave_in_hand_is_still_at_work_for_a_wait() {
        // Typed a moment ago, before the host saw the turn begin.
        assert!(still_working(Some(SessionActivity::Idle), false, true));
        assert!(still_working(Some(SessionActivity::Error), false, true));
        // Asking a person is theirs, turn given or not.
        assert!(!still_working(Some(SessionActivity::Waiting), false, true));
    }
}
