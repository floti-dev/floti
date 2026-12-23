//! How much each of an agent's commands is used: how often and how lately a
//! person typed it, from the prompts the index has of that agent and the
//! texts sent through Floti.
//!
//! **Only a command's name leaves here, and only one the caller already
//! knows.** What else a prompt says is dropped where it is read: it is in no
//! answer, error or log.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use floti_protocol::BackendId;
use rusqlite::{Connection, params};

use super::sql;
use crate::Result;
use crate::agent::commands::Remembered;
use crate::store::{Store, reader};

/// After how long a use counts for half of one made now, in milliseconds.
const HALF_AS_MUCH: f64 = 30.0 * 24.0 * 60.0 * 60.0 * 1000.0;

/// How near a text's delivery its agent records the same one.
const SAME_USE_MS: u64 = 60 * 1000;

/// The most of a prompt that is read for its command's name.
const NAME_CHARS: u32 = 128;

const READING: &str = "count the commands used";

/// Each backend's uses, counted once: what is read again is only what has been
/// added since, on a connection of its own, so nothing waits on it for the
/// store.
pub struct CommandUses {
    file: PathBuf,
    prompts_taken: Arc<AtomicU64>,
    counted: Mutex<HashMap<BackendId, Counted>>,
}

impl CommandUses {
    /// The uses in `store`, none of them read yet.
    pub fn of(store: &Store) -> Self {
        Self {
            file: store.file().to_owned(),
            prompts_taken: store.prompts_taken(),
            counted: Mutex::default(),
        }
    }

    /// How much each of `names` was typed to `backend`'s sessions, as a number
    /// that is larger the more often and the more lately it was, by the place
    /// `names` gives it. One never typed has none.
    pub fn used(
        &self,
        backend: &BackendId,
        names: &HashMap<&str, usize>,
        remembered: Option<&Remembered>,
        now_ms: u64,
    ) -> Result<HashMap<usize, f64>> {
        let mut all = self.counted.lock().unwrap_or_else(PoisonError::into_inner);
        // Before the rows are read: prompts taken out meanwhile are counted anew next time.
        let taken = self.prompts_taken.load(Ordering::SeqCst);
        // Out of the map until it is whole, so one that failed is begun again.
        let mut counted = match all.remove(backend) {
            Some(kept)
                if kept.taken == taken && names.keys().all(|name| kept.names.contains(*name)) =>
            {
                kept
            }
            before => {
                let mut asked = before.map(|kept| kept.names).unwrap_or_default();
                asked.extend(names.keys().map(|&name| name.to_owned()));
                Counted::new(taken, asked)
            }
        };
        counted.read_on(&mut reader(&self.file)?, backend)?;
        let used = counted.used(names, remembered, now_ms);
        all.insert(backend.clone(), counted);
        Ok(used)
    }
}

/// When a backend's commands were typed, by the name typed.
type Uses = HashMap<String, Vec<u64>>;

/// One backend's uses up to the rows read so far.
struct Counted {
    /// The names looked for. No other is kept, and one asked for later is
    /// looked for from the start.
    names: HashSet<String>,
    /// How many times prompts had been taken out of the index.
    taken: u64,
    /// The last row read of each table.
    prompts_to: i64,
    messages_to: i64,
    /// In the agent's own history.
    typed: Uses,
    /// Sent through Floti and delivered.
    sent: Uses,
    /// The messages read before they were delivered.
    waiting: Vec<i64>,
}

impl Counted {
    fn new(taken: u64, names: HashSet<String>) -> Self {
        Self {
            names,
            taken,
            prompts_to: -1,
            messages_to: -1,
            typed: Uses::new(),
            sent: Uses::new(),
            waiting: Vec::new(),
        }
    }

    /// Reads the rows added since the last time, and the messages that waited.
    fn read_on(&mut self, conn: &mut Connection, backend: &BackendId) -> Result<()> {
        // One view of both tables.
        let tx = conn.transaction().map_err(sql(READING))?;
        self.read_rows(&tx, backend).map_err(sql(READING))
    }

    fn read_rows(&mut self, conn: &Connection, backend: &BackendId) -> rusqlite::Result<()> {
        let last = |query: &str| conn.query_row(query, [], |row| row.get::<_, i64>(0));
        let prompts_to = last("SELECT coalesce(max(seq), -1) FROM history_prompts")?;
        let messages_to = last("SELECT coalesce(max(id), -1) FROM agent_messages")?;

        let mut prompts = conn.prepare(&format!(
            "SELECT substr(text, 2, {NAME_CHARS}), at FROM history_prompts \
             WHERE seq > ?1 AND backend = ?2 AND substr(text, 1, 1) = '/'"
        ))?;
        let mut rows = prompts.query(params![self.prompts_to, backend.as_str()])?;
        while let Some(row) = rows.next()? {
            keep(
                &self.names,
                &mut self.typed,
                &row.get::<_, String>(0)?,
                row.get(1)?,
            );
        }

        // A session's row with no backend is Claude Code's, as the ledger reads it.
        let mut messages = conn.prepare(&format!(
            "SELECT message.id, substr(message.text, 2, {NAME_CHARS}), \
                    CAST(round((julianday(message.delivered_at) - 2440587.5) * 86400000) AS INTEGER), \
                    coalesce(message.dropped_at, message.cancelled_at) IS NOT NULL \
             FROM agent_messages AS message \
             JOIN sessions ON sessions.id = message.child_session_id \
             WHERE message.id BETWEEN ?1 AND ?2 AND message.parent_session_id IS NULL \
               AND substr(message.text, 1, 1) = '/' \
               AND coalesce(nullif(trim(sessions.backend), ''), ?4) = ?3"
        ))?;
        let waited = std::mem::take(&mut self.waiting);
        let ranges = waited
            .into_iter()
            .map(|id| (id, id))
            .chain([(self.messages_to + 1, messages_to)]);
        for (from, to) in ranges {
            let mut rows = messages.query(params![
                from,
                to,
                backend.as_str(),
                BackendId::claude_code().as_str()
            ])?;
            while let Some(row) = rows.next()? {
                match row.get::<_, Option<i64>>(2)? {
                    Some(at) => keep(&self.names, &mut self.sent, &row.get::<_, String>(1)?, at),
                    None if row.get(3)? => {}
                    None => self.waiting.push(row.get(0)?),
                }
            }
        }
        self.prompts_to = prompts_to;
        self.messages_to = messages_to;
        Ok(())
    }

    fn used(
        &self,
        names: &HashMap<&str, usize>,
        remembered: Option<&Remembered>,
        now_ms: u64,
    ) -> HashMap<usize, f64> {
        let mut typed = by_place(&self.typed, names);
        for (place, times) in by_place(&self.sent, names) {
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
        used
    }
}

/// Keeps a use at `at` of the command that `start`, a prompt's, names, if it is
/// one of `names`.
fn keep(names: &HashSet<String>, uses: &mut Uses, start: &str, at: i64) {
    let name = start.split(char::is_whitespace).next().unwrap_or_default();
    if names.contains(name) {
        uses.entry(name.to_owned())
            .or_default()
            .push(u64::try_from(at).unwrap_or(0));
    }
}

/// `uses` by the place `names` gives each, a command's aliases with it.
fn by_place(uses: &Uses, names: &HashMap<&str, usize>) -> HashMap<usize, Vec<u64>> {
    let mut placed: HashMap<usize, Vec<u64>> = HashMap::new();
    for (&name, &place) in names {
        if let Some(times) = uses.get(name) {
            placed.entry(place).or_default().extend(times);
        }
    }
    placed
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
    use crate::testkit::TestDirs;

    const DAY: u64 = 24 * 60 * 60 * 1000;
    /// 2026-06-01T12:00:00Z.
    const NOW: u64 = 1_780_315_200_000;

    struct World {
        uses: CommandUses,
        store: Store,
        /// Last: fields drop in order, and the folder goes only once nothing in it is open.
        _dirs: TestDirs,
    }

    impl World {
        fn new() -> Self {
            let dirs = TestDirs::new();
            let store = Store::open(&dirs.data).expect("open the store");
            Self {
                uses: CommandUses::of(&store),
                store,
                _dirs: dirs,
            }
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
            self.uses
                .used(&BackendId::new(backend), &names, remembered, NOW)
                .unwrap()
        }

        fn run(&self, statement: &str) {
            self.store.connection().execute(statement, []).unwrap();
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
    fn a_second_opening_reads_only_what_came_since() {
        let world = World::new();
        world.prompt("claude-code", NOW, "/clear");
        near(&world.used("claude-code", None), 0, 1.0);

        // Changed where it was read: read again, it would be another's use.
        world.run("UPDATE history_prompts SET text = '/ship'");
        world.prompt("claude-code", NOW, "/model");
        let used = world.used("claude-code", None);
        near(&used, 0, 1.0);
        near(&used, 1, 1.0);
        assert_eq!(used.len(), 2);

        // Once prompts were taken out, all there are now count.
        world.store.took_prompts();
        let used = world.used("claude-code", None);
        near(&used, 1, 1.0);
        near(&used, 2, 1.0);
        assert_eq!(used.len(), 2);
    }

    #[test]
    fn a_message_counts_once_it_is_delivered_and_a_name_asked_for_later_from_the_start() {
        let world = World::new();
        let session = world.session(None);
        world.sent(session, None, None, "/model");
        world.sent(session, None, None, "/ship");
        assert!(world.used("claude-code", None).is_empty());
        world.run("UPDATE agent_messages SET cancelled_at = 'then' WHERE text = '/ship'");
        world.run(
            "UPDATE agent_messages SET delivered_at = '2026-06-01T12:00:00.000Z' \
             WHERE text = '/model'",
        );
        for _ in 0..2 {
            let used = world.used("claude-code", None);
            near(&used, 1, 1.0);
            assert_eq!(used.len(), 1);
        }

        world.prompt("claude-code", NOW, "/brand-new");
        world.used("claude-code", None);
        let later = world
            .uses
            .used(
                &BackendId::claude_code(),
                &HashMap::from([("brand-new", 0)]),
                None,
                NOW,
            )
            .unwrap();
        near(&later, 0, 1.0);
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
