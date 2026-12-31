//! Which backend an agent's start runs on, among the ones the agent allows
//! on this host, from what each can do and whether it can run here now
//! ([`availability`](crate::agent::availability)).
//!
//! Whether a backend can run here now is read only when the choice comes to
//! it, since its sign-in check may be a process of its own (Antigravity's
//! `agy login --status`): a start reads the backends it can take in the
//! agent's order and stops at the first that is Ready, so a child start
//! pays for no check of a backend it does not start.

use std::cell::OnceCell;
use std::sync::Arc;

use crate::agent::AgentBackend;
use crate::agent::availability::{Availability, BackendAvailability};

/// Who a start is for, which decides what a backend that cannot run here
/// now does to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Starter {
    /// An agent's child: nobody is at its terminal to install or sign in,
    /// so a backend that is missing or signed out is refused when named and
    /// never chosen.
    Child,
    /// A person's launch or reopen: a backend it names runs whatever its
    /// state, and its terminal says what is missing or asks the person to
    /// sign in; one chosen for it is the first that can run, else the first
    /// that is there, else the first.
    Person,
}

/// How a candidate's availability is read, the first time it is asked for.
pub(super) type ReadAvailability<'a> = &'a dyn Fn(&dyn AgentBackend) -> BackendAvailability;

/// One backend the agent allows, with why it cannot run the agent
/// (`refusal`, from its capabilities and the agent's policy) and whether it
/// can run here now, read the first time it is asked for.
pub(super) struct Candidate<'a> {
    pub backend: &'a Arc<dyn AgentBackend>,
    pub refusal: Option<String>,
    read: ReadAvailability<'a>,
    availability: OnceCell<BackendAvailability>,
}

impl<'a> Candidate<'a> {
    /// `backend`, refused for `refusal` or not, whose availability `read`
    /// reads when it is first asked for.
    pub fn new(
        backend: &'a Arc<dyn AgentBackend>,
        refusal: Option<String>,
        read: ReadAvailability<'a>,
    ) -> Self {
        Self {
            backend,
            refusal,
            read,
            availability: OnceCell::new(),
        }
    }

    /// Whether it can run here now, read once, the first time it is asked.
    pub fn availability(&self) -> &BackendAvailability {
        self.availability
            .get_or_init(|| (self.read)(self.backend.as_ref()))
    }

    fn capable(&self) -> bool {
        self.refusal.is_none()
    }

    fn state(&self) -> Availability {
        self.availability().state
    }

    /// Why it cannot run here now, naming its CLI: `None` when it can.
    pub fn unavailable(&self) -> Option<String> {
        self.availability().reason(self.backend.name())
    }
}

/// The candidates that can run the agent and can run here now, in the order
/// a start takes them: every Ready one in the agent's order, then every
/// Unknown one. The first is what a start that names no backend runs on.
pub(super) fn runnable<'a, 'b>(candidates: &'b [Candidate<'a>]) -> Vec<&'b Candidate<'a>> {
    let capable = || candidates.iter().filter(|each| each.capable());
    capable()
        .filter(|each| each.state() == Availability::Ready)
        .chain(capable().filter(|each| each.state() == Availability::Unknown))
        .collect()
}

/// The backend a start that names none runs on, among `candidates` in the
/// agent's order, or why none can: for a child the first [`runnable`]; for a
/// person that, else the first capable one that is installed, else the first
/// capable one.
///
/// # Errors
///
/// A sentence ending ", so no agent was started.": the reasons the capable
/// backends cannot run here now, or, where none is capable, the first one's
/// refusal. `None` when there are no candidates, which the caller words.
pub(super) fn automatic(
    candidates: &[Candidate<'_>],
    starter: Starter,
) -> Option<Result<Arc<dyn AgentBackend>, String>> {
    let capable: Vec<&Candidate<'_>> = candidates.iter().filter(|each| each.capable()).collect();
    // Read in order, and only until one is Ready: what [`runnable`] would
    // put first, without reading a backend after it.
    let mut unknown = None;
    for each in &capable {
        match each.state() {
            Availability::Ready => return Some(Ok(Arc::clone(each.backend))),
            Availability::Unknown => {
                unknown.get_or_insert(each.backend);
            }
            Availability::SignedOut
            | Availability::NotSetUp
            | Availability::TooOld
            | Availability::Missing => {}
        }
    }
    if let Some(backend) = unknown {
        return Some(Ok(Arc::clone(backend)));
    }
    if starter == Starter::Person
        && let Some(first) = capable
            .iter()
            .find(|each| each.state() != Availability::Missing)
            .or_else(|| capable.first())
    {
        return Some(Ok(Arc::clone(first.backend)));
    }
    if !capable.is_empty() {
        let reasons: Vec<String> = capable
            .iter()
            .filter_map(|each| each.unavailable())
            .collect();
        return Some(Err(format!(
            "No backend that can run it can run here now: {}, so no agent was started.",
            reasons.join("; ")
        )));
    }
    let first = candidates.first()?;
    Some(Err(format!(
        "{}, so no agent was started.",
        first
            .refusal
            .clone()
            .unwrap_or_else(|| "The agent cannot run".to_owned())
    )))
}

/// Refuses `backend`, named for a child's start, when `availability` says
/// it cannot run here now, with that reason: a start never moves to another
/// backend in its place.
///
/// # Errors
///
/// One sentence naming the CLI and what is wrong with it.
pub(super) fn named(
    backend: &dyn AgentBackend,
    availability: &BackendAvailability,
) -> Result<(), String> {
    match availability.reason(backend.name()) {
        Some(reason) => Err(format!(
            "{reason}, so no agent was started on {}.",
            backend.id()
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
