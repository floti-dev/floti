//! The list of the host's plain terminals (`pterm:list`): every one that is
//! open, whichever device opened it, sent whole whenever it changes.
//!
//! A terminal starting, ending or changing its title is heard of as it
//! happens; several changes close together go out as one. What runs in a
//! terminal is told by nothing, so the machine's processes are read for it
//! only while a client is subscribed: every [`POLL`] while something is
//! written to a terminal, as a program that starts or ends there mostly
//! leaves the line that ran it or the prompt after it, and every
//! [`STILL_POLLS`]th otherwise, for one that comes or goes in silence.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Weak};
use std::time::Duration;

use floti_protocol::channels::sessions::{PlainTerminal, PtermList};
use tokio::sync::watch;
use tokio::time::MissedTickBehavior;

use crate::platform::process_table::{ProcessRow, ProcessTable};
use crate::server::events::Events;
use crate::server::hosted::Hosted;
use crate::session::{ClientId, Described};

/// How often what runs in the terminals is looked at.
const POLL: Duration = Duration::from_secs(2);

/// Every how many polls the machine is read while nothing is written.
const STILL_POLLS: u32 = 5;

/// The least time between two lists sent: a program may change its title many
/// times a second.
const APART: Duration = Duration::from_millis(200);

/// Shells one inside another by the same name that are taken for one, as
/// Git's `bash.exe` starts another.
const SAME_SHELL_DEPTH: usize = 4;

/// The names of the programs each terminal's shell runs, by terminal: `None`
/// where that is not known.
type Running = HashMap<u64, Option<Vec<String>>>;

pub(super) struct TerminalList {
    /// The clients subscribed to the list.
    watching: watch::Sender<BTreeSet<ClientId>>,
}

impl TerminalList {
    /// Serves the list of `hosted`'s terminals on `events` until it goes,
    /// looking at what runs in them through `table`.
    pub fn serve(
        hosted: &Arc<Hosted>,
        events: &Arc<Events>,
        table: Arc<dyn ProcessTable>,
    ) -> crate::Result<Self> {
        let changes = hosted.terminals().changes();
        let first = listed(hosted.terminals().describe(), &Running::new());
        events.serve_state::<PtermList, _>(&first)?;
        let watching = watch::Sender::new(BTreeSet::new());
        tokio::spawn(publish(
            Arc::downgrade(hosted),
            Arc::clone(events),
            table,
            changes,
            watching.subscribe(),
            first,
        ));
        Ok(Self { watching })
    }

    /// `client` is subscribed to the list, or is no longer.
    pub fn watched_by(&self, client: ClientId, listens: bool) {
        self.watching.send_if_modified(|watching| {
            if listens {
                watching.insert(client)
            } else {
                watching.remove(&client)
            }
        });
    }
}

async fn publish(
    hosted: Weak<Hosted>,
    events: Arc<Events>,
    table: Arc<dyn ProcessTable>,
    mut changes: watch::Receiver<()>,
    mut watching: watch::Receiver<BTreeSet<ClientId>>,
    mut last: Vec<PlainTerminal>,
) {
    let mut looks = Looks::default();
    let mut running = Running::new();
    let mut poll = tokio::time::interval(POLL);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let watched = !watching.borrow().is_empty();
        let look = tokio::select! {
            changed = changes.changed() => {
                if changed.is_err() {
                    return;
                }
                false
            }
            changed = watching.changed() => {
                if changed.is_err() {
                    return;
                }
                // A client that has just subscribed is not kept waiting.
                looks = Looks::default();
                !watching.borrow().is_empty()
            }
            _ = poll.tick(), if watched => true,
        };
        let Some(now) = hosted.upgrade().map(|hosted| hosted.terminals().describe()) else {
            return;
        };
        if look && looks.due(&now) {
            running = look_at(&now, &table).await;
        }
        let next = listed(now, &running);
        if next != last {
            if let Err(err) = events.set_state::<PtermList, _>(&next) {
                log_line!("floti host: {err}");
            }
            last = next;
        }
        tokio::time::sleep(APART).await;
    }
}

fn listed(terminals: Vec<Described>, running: &Running) -> Vec<PlainTerminal> {
    terminals
        .into_iter()
        .map(|described| PlainTerminal {
            running: running.get(&described.terminal.id).cloned().flatten(),
            ..described.terminal
        })
        .collect()
}

/// Whether what runs in the terminals is worth reading the machine for.
#[derive(Default)]
struct Looks {
    /// How far each terminal's output had come at the last look asked for.
    seen: Option<Vec<(u64, u64)>>,
    /// Whether it had moved then.
    moved: bool,
    /// How many polls have passed since the machine was read.
    passed: u32,
}

impl Looks {
    /// It is once something was written, and the time after as well: a program
    /// may start just after the line that ran it was echoed, and say nothing.
    /// Otherwise it is every [`STILL_POLLS`]th time.
    fn due(&mut self, now: &[Described]) -> bool {
        let written: Vec<(u64, u64)> = now
            .iter()
            .map(|described| (described.terminal.id, described.written))
            .collect();
        let before = self.moved;
        self.moved = self.seen.as_ref() != Some(&written);
        self.seen = Some(written);
        self.passed += 1;
        let due = !now.is_empty() && (self.moved || before || self.passed >= STILL_POLLS);
        if due {
            self.passed = 0;
        }
        due
    }
}

async fn look_at(terminals: &[Described], table: &Arc<dyn ProcessTable>) -> Running {
    let shells: Vec<(u64, u32)> = terminals
        .iter()
        .map(|described| (described.terminal.id, described.pid))
        .collect();
    let table = Arc::clone(table);
    // A read that fails, or panics, leaves what runs unknown.
    tokio::task::spawn_blocking(move || {
        let rows = table.processes().ok()?;
        Some(
            shells
                .into_iter()
                .map(|(id, pid)| (id, programs_of(pid, &rows)))
                .collect(),
        )
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default()
}

/// The names of the programs the shell with process `shell` started and that
/// still run, or `None` when the shell is not among `rows`.
fn programs_of(shell: u32, rows: &[ProcessRow]) -> Option<Vec<String>> {
    let mut shell = rows.iter().find(|row| row.pid == shell && row.pid != 0)?;
    for _ in 0..SAME_SHELL_DEPTH {
        let mut started = children_of(shell, rows);
        match (started.next(), started.next()) {
            (Some(only), None) if only.name.eq_ignore_ascii_case(&shell.name) => shell = only,
            _ => break,
        }
    }
    let mut names: Vec<String> = Vec::new();
    for row in children_of(shell, rows) {
        if !names.contains(&row.name) {
            names.push(row.name.clone());
        }
    }
    names.sort();
    Some(names)
}

fn children_of<'a>(
    parent: &'a ProcessRow,
    rows: &'a [ProcessRow],
) -> impl Iterator<Item = &'a ProcessRow> {
    rows.iter()
        .filter(|row| row.parent_pid == parent.pid && row.pid != parent.pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, parent_pid: u32, name: &str) -> ProcessRow {
        ProcessRow {
            pid,
            parent_pid,
            name: name.to_owned(),
            command_line: None,
        }
    }

    fn described(id: u64, written: u64) -> Described {
        Described {
            terminal: PlainTerminal {
                id,
                folder: "a project".to_owned(),
                shell: "a shell".to_owned(),
                title: None,
                running: None,
                started_at_ms: None,
                opened_by: None,
            },
            pid: 10,
            written,
        }
    }

    #[test]
    fn what_runs_is_what_the_shell_itself_started() {
        let mut rows = vec![row(1, 0, "keeper"), row(10, 1, "pwsh.exe")];
        assert_eq!(programs_of(10, &rows), Some(vec![]), "at its prompt");
        rows.extend([
            row(12, 10, "node.exe"),
            row(13, 12, "esbuild.exe"),
            row(14, 10, "git.exe"),
            row(15, 10, "node.exe"),
        ]);
        assert_eq!(
            programs_of(10, &rows),
            Some(vec!["git.exe".to_owned(), "node.exe".to_owned()])
        );
        assert_eq!(programs_of(99, &rows), None, "the shell was not seen");
    }

    #[test]
    fn a_shell_that_starts_itself_again_is_one_shell() {
        let mut rows = vec![row(10, 1, "bash.exe"), row(11, 10, "Bash.exe")];
        assert_eq!(programs_of(10, &rows), Some(vec![]));
        rows.push(row(12, 11, "vim.exe"));
        assert_eq!(programs_of(10, &rows), Some(vec!["vim.exe".to_owned()]));
        // A table read while it changed may hold a cycle.
        let cycle = [row(10, 11, "sh"), row(11, 10, "sh")];
        assert!(programs_of(10, &cycle).is_some());
    }

    #[test]
    fn the_machine_is_read_once_something_was_written_and_the_time_after() {
        let mut looks = Looks::default();
        assert!(looks.due(&[described(1, 5)]), "the first look");
        assert!(looks.due(&[described(1, 5)]), "the time after");
        assert!(!looks.due(&[described(1, 5)]));
        assert!(looks.due(&[described(1, 6)]), "something was written");
        assert!(looks.due(&[described(1, 6)]));
        assert!(!looks.due(&[described(1, 6)]));
        assert!(looks.due(&[described(1, 6), described(2, 0)]), "a new one");
        // A job in the background may end and write nothing.
        let still = [described(1, 6), described(2, 0)];
        assert!(looks.due(&still));
        for _ in 0..2 {
            for _ in 1..STILL_POLLS {
                assert!(!looks.due(&still));
            }
            assert!(looks.due(&still), "read again by itself");
        }
        assert!(!looks.due(&[]), "nothing runs");
    }
}
