//! The past sessions and the projects: `sessions_history`, `sessions_resume`,
//! `sessions_rename` and `projects_list`.
//!
//! **A past session is named by a handle**, ten hex digits the host derives
//! from its conversation id under a secret of its own
//! ([`SessionHandles::of_past`]). A handle is good for as long as the host
//! runs.
//!
//! **A past session is called what History calls it**, and is found by that,
//! by its folder and date, and by what was said in it, as History finds it.
//! `session_read` ([`super::reading`]) then reads it.
//!
//! **What is resumed is the user's** (`hosted/children/own.rs`), and what was
//! resumed or renamed is shown in their window.

use std::sync::Arc;

use floti_protocol::channels::workspace::{CachedProject, ProjectKind};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::Value;

use super::changing::{answer, numbered};
use super::reading::{Which, session_given};
use super::{HANDLES, NO_LIVE_SESSION, STILL_STARTING, SessionsWorld, problem, text};
use crate::agent::transcript::parse_instant;
use crate::agent_config::time::iso;
use crate::agent_tools::{CallToolResult, JsonObject};
use crate::history::index::{PastQuery, PastSession};

/// How many past sessions a look answers when it does not say.
const LISTED: u32 = 20;

/// The most it answers.
const LISTED_MOST: u32 = 100;

/// The answer to a handle no past session has.
const NO_SUCH_PAST: &str = "No past session has that handle: call sessions_history again and use the one it gives after \"past\".";

/// `sessions_history`: the past sessions the arguments ask for, newest first.
pub(super) async fn history(
    world: Arc<dyn SessionsWorld>,
    arguments: &JsonObject,
) -> CallToolResult {
    let query = match query(arguments, &TimeZone::system()) {
        Ok(query) => query,
        Err(why) => return problem(&why),
    };
    let found = tokio::task::spawn_blocking(move || {
        let (sessions, total) = world.past(&query)?;
        let lines: Vec<String> = sessions
            .iter()
            .map(|session| Ok(line(session, world.runs_as(&session.conversation)?)))
            .collect::<Result<_, String>>()?;
        Ok::<_, String>((lines, total))
    });
    match found.await {
        Ok(Ok((lines, _))) if lines.is_empty() => text("No past session matches.".to_owned()),
        Ok(Ok((lines, total))) => {
            let shown = lines.len();
            let head = if u32::try_from(shown).is_ok_and(|shown| shown < total) {
                format!("The newest {shown} of {total} past sessions:")
            } else {
                format!("Past sessions, newest first ({shown}):")
            };
            text(format!("{head}\n{}", lines.join("\n")))
        }
        Ok(Err(why)) => problem(&why),
        Err(_) => problem(STILL_STARTING),
    }
}

/// `sessions_resume`: the past session of the handle given, as the user's own.
pub(super) async fn resume(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
) -> CallToolResult {
    let Some(me) = me else {
        return problem(NO_LIVE_SESSION);
    };
    let past = match handle(arguments) {
        Ok(past) => past,
        Err(why) => return problem(why),
    };
    let resumed = tokio::task::spawn_blocking(move || {
        let conversation = conversation_of(world.as_ref(), &past)?;
        world.resume(me, &conversation)
    });
    match resumed.await {
        Ok(Ok(resumed)) if resumed.already_running => text(format!(
            "It runs already, as session number {}, so nothing was started.",
            resumed.session
        )),
        Ok(Ok(resumed)) => text(format!(
            "Resumed as the user's own session, session number {}, in {}. Tell it something with sessions_send.",
            resumed.session, resumed.folder
        )),
        Ok(Err(why)) => problem(&why),
        Err(_) => problem(STILL_STARTING),
    }
}

/// `sessions_rename`: the session given, running or past, by a new name.
pub(super) async fn rename(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
) -> CallToolResult {
    let Some(me) = me else {
        return problem(NO_LIVE_SESSION);
    };
    let running = arguments
        .get("session")
        .is_some_and(|given| !given.is_null());
    let asked = if running {
        session_given(arguments).map(Err)
    } else {
        handle(arguments).map(Ok).map_err(str::to_owned)
    };
    let asked = match asked {
        Ok(asked) => asked,
        Err(why) => return problem(&why),
    };
    let name = arguments.get("name").and_then(Value::as_str).map(str::trim);
    let Some(name) = name.filter(|name| !name.is_empty()).map(str::to_owned) else {
        return problem("Give the new name in name.");
    };
    let done = tokio::task::spawn_blocking(move || {
        let world = world.as_ref();
        let which = match asked {
            Ok(past) => return rename_past(world, me, &conversation_of(world, &past)?, &name),
            Err(which) => which,
        };
        match (numbered(world, &which), &which) {
            (Ok(number), _) => rename_running(world, me, number, &name),
            // A handle alone may be a past session's.
            (Err(why), Which::Listed(handle)) => match conversation_of(world, handle) {
                Ok(conversation) => rename_past(world, me, &conversation, &name),
                Err(_) => Err(why),
            },
            (Err(why), _) => Err(why),
        }
    });
    answer(done.await)
}

fn rename_running(
    world: &dyn SessionsWorld,
    me: u64,
    number: u64,
    name: &str,
) -> Result<String, String> {
    world
        .rename_running(me, number, name)
        .map(|name| format!("Renamed session {number} to {name}."))
}

/// Renames `conversation` where it runs, or else in History.
fn rename_past(
    world: &dyn SessionsWorld,
    me: u64,
    conversation: &str,
    name: &str,
) -> Result<String, String> {
    match world.runs_as(conversation)? {
        Some(number) => rename_running(world, me, number, name),
        None => world
            .rename_past(me, conversation, name)
            .map(|name| format!("Renamed to {name}, in History.")),
    }
}

/// `projects_list`: the projects and workspaces the host knows, once it has
/// looked for new ones where asked to.
pub(super) async fn projects(
    world: Arc<dyn SessionsWorld>,
    arguments: &JsonObject,
) -> CallToolResult {
    let rescan = match arguments.get("rescan") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(rescan)) => *rescan,
        Some(_) => return problem("rescan is true or false."),
    };
    match tokio::task::spawn_blocking(move || world.projects(rescan)).await {
        Ok(Ok(projects)) => text(describe_projects(&projects)),
        Ok(Err(why)) => problem(&why),
        Err(_) => problem(STILL_STARTING),
    }
}

/// The handle in `past`.
pub(super) fn handle(arguments: &JsonObject) -> Result<String, &'static str> {
    arguments
        .get("past")
        .and_then(Value::as_str)
        .map(|past| past.trim().trim_start_matches("past ").to_ascii_lowercase())
        .filter(|past| !past.is_empty())
        .ok_or("Give the past session in past: the handle sessions_history shows after \"past\".")
}

/// The conversation of the past session with handle `past`.
fn conversation_of(world: &dyn SessionsWorld, past: &str) -> Result<String, String> {
    past_named(world.past_conversations(true)?, past)
}

/// The one of `conversations` whose handle is `past`.
pub(crate) fn past_named(conversations: Vec<String>, past: &str) -> Result<String, String> {
    conversations
        .into_iter()
        .find(|conversation| HANDLES.of_past(conversation) == past)
        .ok_or_else(|| NO_SUCH_PAST.to_owned())
}

/// What `sessions_history` is asked, a day read as the user's own in `zone`.
fn query(arguments: &JsonObject, zone: &TimeZone) -> Result<PastQuery, String> {
    let words = |key: &str| match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(given)) => {
            Ok(Some(given.trim().to_owned()).filter(|given| !given.is_empty()))
        }
        Some(_) => Err(format!("{key} is text.")),
    };
    let moment = |key: &str, ends: bool| {
        words(key)?
            .map(|given| {
                moment(&given, zone, ends).ok_or_else(|| {
                    format!(
                        "{key} is a day such as 2026-12-24, or a time such as 2026-12-24T09:00:00Z."
                    )
                })
            })
            .transpose()
    };
    let limit = match arguments.get("limit") {
        None | Some(Value::Null) => LISTED,
        Some(limit) => limit
            .as_u64()
            .filter(|limit| *limit > 0)
            .map(|limit| u32::try_from(limit).unwrap_or(u32::MAX).min(LISTED_MOST))
            .ok_or_else(|| "limit is a whole number, 1 to 100.".to_owned())?,
    };
    Ok(PastQuery {
        title: words("title")?,
        search: words("search")?,
        folder: words("folder")?,
        since: moment("since", false)?,
        before: moment("until", true)?,
        limit,
    })
}

/// The moment `given` names, in milliseconds since the epoch: a time as it
/// is, a day as its start in `zone`, or with `ends` as the start of the next.
fn moment(given: &str, zone: &TimeZone, ends: bool) -> Option<u64> {
    if let Ok(day) = given.parse::<Date>()
        && given.len() == "2026-12-24".len()
    {
        let day = if ends { day.tomorrow().ok()? } else { day };
        let start = day.to_zoned(zone.clone()).ok()?;
        return u64::try_from(start.timestamp().as_millisecond()).ok();
    }
    parse_instant(given)
}

/// One past session as `sessions_history` says it; `running` is the number of
/// the session it is in now.
fn line(session: &PastSession, running: Option<u64>) -> String {
    let state = match running {
        Some(number) => format!("runs now, session number {number}"),
        None if session.resumable => "can be resumed".to_owned(),
        None => "cannot be resumed: its conversation or folder is gone".to_owned(),
    };
    let state = if session.parent.is_some() {
        format!("another session's agent, {state}")
    } else {
        state
    };
    let agent = session
        .agent
        .as_deref()
        .map(|agent| format!("{agent} on "))
        .unwrap_or_default();
    let mut said: String = session
        .matches
        .iter()
        .map(|found| {
            let words: Vec<&str> = found.text.split_whitespace().collect();
            format!("\n    {}  {}", iso(found.at), words.join(" "))
        })
        .collect();
    let more = session
        .match_count
        .saturating_sub(u32::try_from(session.matches.len()).unwrap_or(u32::MAX));
    if more > 0 {
        said.push_str(&format!("\n    and {more} more"));
    }
    format!(
        "past {}  \"{}\"\n  {}  {agent}{}  last active {}  {state}{said}",
        HANDLES.of_past(&session.conversation),
        session.title,
        if session.folder.is_empty() {
            "folder unknown"
        } else {
            &session.folder
        },
        session.backend,
        iso(session.last_at),
    )
}

/// The projects, one to a line, as `projects_list` says them.
fn describe_projects(projects: &[CachedProject]) -> String {
    if projects.is_empty() {
        return "Floti knows no projects. The user adds the folders it looks in, in Settings."
            .to_owned();
    }
    projects
        .iter()
        .map(|project| {
            let kind = match (&project.kind, &project.workspace_path) {
                (ProjectKind::Workspace, _) => "workspace".to_owned(),
                (_, Some(workspace)) => format!("project in {workspace}"),
                _ => "project".to_owned(),
            };
            format!("{}  {kind}\n  {}", project.name, project.path)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn asked(arguments: Value) -> Result<PastQuery, String> {
        query(arguments.as_object().expect("an object"), &TimeZone::UTC)
    }

    #[test]
    fn a_day_runs_from_its_start_to_the_start_of_the_next_and_a_time_is_itself() {
        let day = asked(json!({ "since": "2026-12-24", "until": "2026-12-24" })).expect("a day");
        assert_eq!(
            day.before.zip(day.since).map(|(end, start)| end - start),
            Some(86_400_000)
        );
        let time = asked(json!({ "since": "1970-01-01T00:00:05Z" })).expect("a time");
        assert_eq!(time.since, Some(5_000));
        assert_eq!((time.title, time.folder, time.before), (None, None, None));
        assert_eq!(time.limit, LISTED);
    }

    #[test]
    fn a_look_that_cannot_be_read_says_what_to_give() {
        for (arguments, says) in [
            (json!({ "since": "yesterday" }), "since is a day"),
            (json!({ "title": 5 }), "title is text"),
            (json!({ "limit": 0 }), "limit is a whole number"),
        ] {
            let why = asked(arguments).expect_err("refused");
            assert!(why.contains(says), "{why}");
        }
        assert_eq!(
            asked(json!({ "limit": 5000 })).expect("capped").limit,
            LISTED_MOST
        );
    }
}
