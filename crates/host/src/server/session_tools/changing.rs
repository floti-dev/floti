//! What an agent does to a session, whoever started it: `session_stop`,
//! `session_level` and the renaming of a running one.
//!
//! Each does what the user's own End session, Stop, notification menu and
//! Rename do, and the user's window shows it with what undoes it. A stop key
//! is not pressed into a prompt, which the user answers.

use std::sync::Arc;

use floti_protocol::channels::common::{NotifyLevel, SessionNotifyLevel};
use floti_protocol::channels::sessions::{BackgroundSessionRequest, LiveSession};
use serde_json::Value;

use super::reading::{Which, session_given};
use super::{
    HANDLES, NO_LIVE_SESSION, STILL_STARTING, SessionsWorld, describe_handle_gone, problem, text,
};
use crate::agent_tools::{CallToolResult, JsonObject};

/// What `session_stop` stops of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Session,
    Turn,
    Background,
}

impl What {
    fn of(arguments: &JsonObject) -> Result<Self, String> {
        match arguments.get("what") {
            None | Some(Value::Null) => Ok(Self::Session),
            Some(Value::String(what)) if what == "session" => Ok(Self::Session),
            Some(Value::String(what)) if what == "turn" => Ok(Self::Turn),
            Some(Value::String(what)) if what == "background" => Ok(Self::Background),
            Some(_) => Err("what is session, turn or background.".to_owned()),
        }
    }
}

/// `session_stop`: the session given is ended, its turn is stopped, or it is
/// ended in its agent's background.
pub(super) async fn stop(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
) -> CallToolResult {
    let Some(me) = me else {
        return problem(NO_LIVE_SESSION);
    };
    let asked = What::of(arguments).and_then(|what| Ok((what, session_given(arguments)?)));
    let (what, which) = match asked {
        Ok(asked) => asked,
        Err(why) => return problem(&why),
    };
    answer(tokio::task::spawn_blocking(move || stopped(world.as_ref(), me, what, &which)).await)
}

fn stopped(
    world: &dyn SessionsWorld,
    me: u64,
    what: What,
    which: &Which,
) -> Result<String, String> {
    let (number, listed) = found(world, which)?;
    match (what, number) {
        (What::Session, Some(number)) => {
            let (name, ended) = world.end(me, number)?;
            Ok(if ended {
                format!("Ended {name} (session {number}).")
            } else {
                format!("{name} (session {number}) had ended already.")
            })
        }
        (What::Turn, Some(number)) => {
            let (name, was) = world.stop_turn(me, number)?;
            Ok(if was {
                format!("Stopped the turn of {name} (session {number}).")
            } else {
                format!(
                    "Nothing was stopped: {name} (session {number}) is in no turn, or waits on a prompt that the user answers."
                )
            })
        }
        (What::Turn, None) => {
            Err("Floti did not start that session, so it cannot stop its turn.".to_owned())
        }
        (What::Session | What::Background, _) => {
            let background = listed.and_then(|session| {
                let job_id = session.background?.job_id;
                let name = session.name.unwrap_or_else(|| "the session".to_owned());
                let backend = session.backend;
                Some((name, BackgroundSessionRequest { backend, job_id }))
            });
            match background {
                Some((name, request)) => {
                    world.stop_background(me, &name, &request)?;
                    Ok(format!("Ended {name}, which ran in the background."))
                }
                None if number.is_some() => {
                    Err("Its agent does not run that session in the background.".to_owned())
                }
                None => Err("Floti did not start that session, so it cannot end it.".to_owned()),
            }
        }
    }
}

/// The number of the session `which` names, if this host has it, and how it is
/// listed now, if it is.
fn found(
    world: &dyn SessionsWorld,
    which: &Which,
) -> Result<(Option<u64>, Option<LiveSession>), String> {
    let mut sessions = world.overview().ok_or(STILL_STARTING)?.sessions.into_iter();
    match which {
        Which::Number(number) => Ok((
            Some(*number),
            sessions.find(|session| session.host_session_id == Some(*number)),
        )),
        Which::Listed(handle) => {
            let listed = sessions
                .find(|session| HANDLES.of(session) == *handle)
                .ok_or_else(|| describe_handle_gone(handle))?;
            Ok((listed.host_session_id, Some(listed)))
        }
        Which::Past(_) => Err("Give session: a number or handle from sessions_list.".to_owned()),
    }
}

/// The number of the session `which` names, which this host has to have.
pub(super) fn numbered(world: &dyn SessionsWorld, which: &Which) -> Result<u64, String> {
    found(world, which)?
        .0
        .ok_or_else(|| "Floti did not start that session.".to_owned())
}

/// `session_level`: what phones are told of a session, chosen first where a
/// level is given.
pub(super) async fn level(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
) -> CallToolResult {
    let Some(me) = me else {
        return problem(NO_LIVE_SESSION);
    };
    let which = match arguments.get("session").filter(|given| !given.is_null()) {
        None => Ok(Which::Number(me)),
        Some(_) => session_given(arguments),
    };
    let asked = which.and_then(|which| Ok((which, level_given(arguments)?)));
    let (which, level) = match asked {
        Ok(asked) => asked,
        Err(why) => return problem(&why),
    };
    let done = tokio::task::spawn_blocking(move || {
        let number = numbered(world.as_ref(), &which)?;
        let (name, now) = match level {
            Some(level) => world.set_level(me, number, level)?,
            None => world.level(number)?,
        };
        let by = if now.is_default { ", the default" } else { "" };
        Ok(format!(
            "{name} (session {number}): {}{by}.",
            level_name(now.level)
        ))
    });
    answer(done.await)
}

/// The level given, `Some(None)` for the default, or none.
fn level_given(arguments: &JsonObject) -> Result<Option<Option<NotifyLevel>>, String> {
    match arguments.get("level") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(level)) if level == "default" => Ok(Some(None)),
        Some(level) => serde_json::from_value(level.clone())
            .map(|level| Some(Some(level)))
            .map_err(|_| "level is every, needsMe, off or default.".to_owned()),
    }
}

fn level_name(level: NotifyLevel) -> &'static str {
    match level {
        NotifyLevel::Every => "every",
        NotifyLevel::NeedsMe => "needsMe",
        NotifyLevel::Off => "off",
    }
}

pub(super) fn answer(
    done: Result<Result<String, String>, tokio::task::JoinError>,
) -> CallToolResult {
    match done {
        Ok(Ok(said)) => text(said),
        Ok(Err(why)) => problem(&why),
        Err(_) => problem(STILL_STARTING),
    }
}

/// The level somebody chose, or none where the default holds.
pub(super) fn chosen(now: Option<SessionNotifyLevel>) -> Option<NotifyLevel> {
    now.filter(|now| !now.is_default).map(|now| now.level)
}
