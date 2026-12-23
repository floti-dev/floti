//! How much each of an agent's commands is used: how often and how lately a
//! person typed it, from the prompts the index has of that agent and the
//! texts sent through Floti.
//!
//! **Only a command's name leaves here, and only one the caller already
//! knows.** What else a prompt says is dropped where it is read: it is in no
//! answer, error or log.

use std::collections::HashMap;

use floti_protocol::BackendId;
use rusqlite::{Connection, Params};

use super::sql;
use crate::Result;
use crate::agent::commands::Remembered;

/// After how long a use counts for half of one made now, in milliseconds.
const HALF_AS_MUCH: f64 = 30.0 * 24.0 * 60.0 * 60.0 * 1000.0;

/// How near a text's delivery its agent records the same one.
const SAME_USE_MS: u64 = 60 * 1000;

/// The most of a prompt that is read for its command's name.
const NAME_CHARS: u32 = 128;

/// When each of `names` was typed to `backend`'s sessions, as a number that
/// is larger the more often and the more lately it was, by the place `names`
/// gives it. One never typed has none.
pub fn used(
    conn: &Connection,
    backend: &BackendId,
    names: &HashMap<&str, usize>,
    remembered: Option<&Remembered>,
    now_ms: u64,
) -> Result<HashMap<usize, f64>> {
    let mut typed = uses(
        conn,
        &format!(
            "SELECT substr(text, 2, {NAME_CHARS}), at FROM history_prompts \
             WHERE backend = ?1 AND substr(text, 1, 1) = '/'"
        ),
        [backend.as_str()],
        names,
    )?;
    // A row with no backend is Claude Code's, as the ledger reads it.
    let sent = uses(
        conn,
        &format!(
            "SELECT substr(message.text, 2, {NAME_CHARS}), \
                    CAST(round((julianday(message.delivered_at) - 2440587.5) * 86400000) AS INTEGER) \
             FROM agent_messages AS message \
             JOIN sessions ON sessions.id = message.child_session_id \
             WHERE message.parent_session_id IS NULL AND message.delivered_at IS NOT NULL \
               AND substr(message.text, 1, 1) = '/' \
               AND coalesce(nullif(trim(sessions.backend), ''), ?2) = ?1"
        ),
        [backend.as_str(), BackendId::claude_code().as_str()],
        names,
    )?;
    for (place, times) in sent {
        let recorded = typed.entry(place).or_default();
        let own = recorded.clone();
        recorded.extend(
            times
                .into_iter()
                .filter(|at| !own.iter().any(|own| own.abs_diff(*at) <= SAME_USE_MS)),
        );
    }
    let mut used: HashMap<usize, f64> = typed
        .into_iter()
        .map(|(place, times)| (place, worth(&times, now_ms)))
        .collect();
    for (place, times) in remembered
        .map(|kept| in_turn(kept, names))
        .into_iter()
        .flatten()
    {
        // What was sent may be remembered too, so the two are not added up.
        let known = used.entry(place).or_default();
        *known = known.max(worth(&times, now_ms));
    }
    Ok(used)
}

/// The times `query` gives of each command, by its place in `names`.
fn uses(
    conn: &Connection,
    query: &str,
    params: impl Params,
    names: &HashMap<&str, usize>,
) -> Result<HashMap<usize, Vec<u64>>> {
    const READING: &str = "count the commands used";
    let mut statement = conn.prepare(query).map_err(sql(READING))?;
    let mut rows = statement.query(params).map_err(sql(READING))?;
    let mut uses: HashMap<usize, Vec<u64>> = HashMap::new();
    while let Some(row) = rows.next().map_err(sql(READING))? {
        let start: String = row.get(0).map_err(sql(READING))?;
        let at: i64 = row.get(1).map_err(sql(READING))?;
        let name = start.split(char::is_whitespace).next().unwrap_or_default();
        if let Some(place) = names.get(name) {
            uses.entry(*place)
                .or_default()
                .push(u64::try_from(at).unwrap_or(0));
        }
    }
    Ok(uses)
}

/// What an agent remembers with no times, as if each use were a minute after
/// the one before it: their order is all that is known of when they were.
fn in_turn(kept: &Remembered, names: &HashMap<&str, usize>) -> HashMap<usize, Vec<u64>> {
    let mut uses: HashMap<usize, Vec<u64>> = HashMap::new();
    for (name, back) in kept.names.iter().rev().zip(0u64..) {
        if let Some(place) = names.get(name.as_str()) {
            uses.entry(*place)
                .or_default()
                .push(kept.at_ms.saturating_sub(back * 60_000));
        }
    }
    uses
}

fn worth(times: &[u64], now_ms: u64) -> f64 {
    times
        .iter()
        .map(|at| 0.5_f64.powf(now_ms.saturating_sub(*at) as f64 / HALF_AS_MUCH))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use crate::testkit::TestDirs;

    const DAY: u64 = 24 * 60 * 60 * 1000;
    /// 2026-06-01T12:00:00Z.
    const NOW: u64 = 1_780_315_200_000;

    struct World {
        store: Store,
        /// Last: fields drop in order, and the folder goes only once nothing in it is open.
        _dirs: TestDirs,
    }

    impl World {
        fn new() -> Self {
            let dirs = TestDirs::new();
            let store = Store::open(&dirs.data).expect("open the store");
            Self { store, _dirs: dirs }
        }

        fn prompt(&self, backend: &str, at: u64, text: &str) {
            self.store
                .connection()
                .execute(
                    "INSERT INTO history_prompts (session_id, backend, project, at, text) \
                     VALUES ('a', ?1, '/work', ?2, ?3)",
                    rusqlite::params![backend, i64::try_from(at).unwrap(), text],
                )
                .unwrap();
        }

        /// A session on `backend`, or in a row that names none.
        fn session(&self, backend: Option<&str>) -> i64 {
            let connection = self.store.connection();
            connection
                .execute(
                    "INSERT INTO sessions (name, cwd, argv, status, backend) \
                     VALUES ('s', '/work', '[]', 'exited', ?1)",
                    [backend],
                )
                .unwrap();
            connection.last_insert_rowid()
        }

        /// A text sent to `session`, by the user or by another session.
        fn sent(&self, session: i64, from: Option<i64>, delivered: Option<&str>, text: &str) {
            self.store
                .connection()
                .execute(
                    "INSERT INTO agent_messages \
                     (child_session_id, parent_session_id, text, delivered_at) \
                     VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![session, from, text, delivered],
                )
                .unwrap();
        }

        fn used(&self, backend: &str, remembered: Option<&Remembered>) -> HashMap<usize, f64> {
            let names = HashMap::from([("clear", 0), ("new", 0), ("model", 1), ("ship", 2)]);
            used(
                self.store.connection(),
                &BackendId::new(backend),
                &names,
                remembered,
                NOW,
            )
            .unwrap()
        }
    }

    fn near(used: &HashMap<usize, f64>, place: usize, expected: f64) {
        let got = used.get(&place).copied().unwrap_or(0.0);
        assert!(
            (got - expected).abs() < 0.01,
            "{place}: {got}, not {expected}"
        );
    }

    #[test]
    fn a_use_counts_by_its_name_and_for_less_the_older_it_is() {
        let world = World::new();
        world.prompt("claude-code", NOW, "/clear");
        world.prompt("claude-code", NOW - 30 * DAY, "/new\nand then this");
        world.prompt("claude-code", NOW - 60 * DAY, "/ship it now");
        // None of these is a use of a command there is, or of this agent's.
        world.prompt("claude-code", NOW, "/home/me is where");
        world.prompt("claude-code", NOW, "run /ship");
        world.prompt("claude-code", NOW, "/clearly");
        world.prompt("codex", NOW, "/model");
        let used = world.used("claude-code", None);
        near(&used, 0, 1.5);
        near(&used, 2, 0.25);
        assert_eq!(used.len(), 2);
    }

    #[test]
    fn what_the_user_sent_through_floti_counts_once_beside_the_agents_own_record() {
        let world = World::new();
        let session = world.session(None);
        let other = world.session(Some("codex"));
        world.prompt("claude-code", NOW, "/clear");
        // The one recorded a moment later, and one the agent has no record of.
        world.sent(session, None, Some("2026-06-01T11:59:58.500Z"), "/clear");
        world.sent(session, None, Some("2026-06-01T11:00:00.000Z"), "/clear");
        // Never typed in, sent by an agent, and another agent's.
        world.sent(session, None, None, "/model");
        world.sent(
            session,
            Some(other),
            Some("2026-06-01T12:00:00.000Z"),
            "/model",
        );
        world.sent(other, None, Some("2026-06-01T12:00:00.000Z"), "/ship");
        let used = world.used("claude-code", None);
        near(&used, 0, 2.0);
        assert_eq!(used.len(), 1);
        near(&world.used("codex", None), 2, 1.0);
    }

    #[test]
    fn what_an_agent_remembers_counts_and_the_later_of_two_for_more() {
        let world = World::new();
        let session = world.session(Some("codex"));
        world.sent(session, None, Some("2026-06-01T12:00:00.000Z"), "/ship");
        let remembered = Remembered {
            names: ["model", "gone", "clear", "ship"]
                .map(str::to_owned)
                .to_vec(),
            at_ms: NOW,
        };
        let used = world.used("codex", Some(&remembered));
        near(&used, 2, 1.0);
        assert!(used[&0] > used[&1], "{used:?}");
        assert_eq!(used.len(), 3);
    }
}
