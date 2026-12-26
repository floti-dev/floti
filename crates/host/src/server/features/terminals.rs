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
//!
//! What a program reports about itself (OSC 7501) is listed while that program
//! runs. A shell back at its prompt says nothing, so the program's process is
//! what tells: a report is listed once a look has found who made it
//! ([`Reports`]), and let go once they have ended.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Weak};
use std::time::Duration;

use floti_protocol::channels::sessions::{PlainTerminal, PtermList, SessionActivity};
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

/// What each terminal's shell runs, by terminal: none where that is not known.
type Running = HashMap<u64, Programs>;

/// The programs a shell started that still run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Programs {
    /// Their names, as the list has them.
    names: Vec<String>,
    /// Their processes. A script run by a shell of the same name is one here,
    /// though it is not among the names.
    pids: Vec<u32>,
    /// Processes in the terminal whose parent has gone, so nothing says which
    /// of them started which, or whether the shell did.
    strays: Vec<u32>,
}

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
        let first = listed(
            hosted.terminals().describe(),
            &Running::new(),
            &Reports::default(),
        );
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
    let mut reports = Reports::default();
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
        let watched = !watching.borrow().is_empty();
        let due = look && looks.due(&now);
        if due || (watched && reports.unsettled(&now)) {
            running = look_at(&now, &table).await;
            for (id, heard) in reports.look(&now, &running) {
                let terminal = hosted
                    .upgrade()
                    .and_then(|hosted| hosted.terminals().get(id));
                if let Some(terminal) = terminal {
                    terminal.forget_report(heard);
                }
            }
        }
        // Whoever subscribes next must not first be told an old report.
        let next = if watched {
            listed(now, &running, &reports)
        } else {
            listed(now, &running, &Reports::default())
        };
        if next != last {
            if let Err(err) = events.set_state::<PtermList, _>(&next) {
                log_line!("floti host: {err}");
            }
            last = next;
        }
        tokio::time::sleep(APART).await;
    }
}

fn listed(terminals: Vec<Described>, running: &Running, reports: &Reports) -> Vec<PlainTerminal> {
    terminals
        .into_iter()
        .map(|Described { terminal, .. }| PlainTerminal {
            running: running
                .get(&terminal.id)
                .map(|programs| programs.names.clone()),
            report: terminal.report.filter(|_| reports.held(terminal.id)),
            ..terminal
        })
        .collect()
}

/// Whose each terminal's report is: a report names no process, so it is taken
/// for the program the shell started last, which has the terminal, and not
/// for one that has run beside it for longer. Where that one is a stray, it is
/// taken for all of them ([`Programs::strays`]).
#[derive(Default)]
struct Reports {
    /// How many looks there have been.
    looks: u64,
    by_terminal: HashMap<u64, Holding>,
}

#[derive(Default)]
struct Holding {
    /// The look each program still running was first seen at, by process.
    seen: HashMap<u32, u64>,
    /// [`Described::heard`] at the last look.
    heard: Option<u64>,
    /// What was reported then.
    activity: Option<SessionActivity>,
    /// The programs the report stands with. It goes with the last of them.
    holders: Vec<u32>,
}

impl Reports {
    /// Whether a terminal has a report whose program is to be looked for now:
    /// the first of a program's, or one of another state. One that only says
    /// how far it has come waits for the next look.
    fn unsettled(&self, now: &[Described]) -> bool {
        now.iter().any(
            |Described {
                 terminal, heard, ..
             }| {
                let Some(report) = &terminal.report else {
                    return false;
                };
                self.by_terminal.get(&terminal.id).is_none_or(|holding| {
                    holding.heard != Some(*heard)
                        && (holding.holders.is_empty() || holding.activity != Some(report.activity))
                })
            },
        )
    }

    /// Takes in what `running` found, and answers the terminals whose report
    /// is over, each with the [`Described::heard`] it is over as of.
    fn look(&mut self, now: &[Described], running: &Running) -> Vec<(u64, u64)> {
        self.looks += 1;
        let look = self.looks;
        self.by_terminal
            .retain(|id, _| now.iter().any(|each| each.terminal.id == *id));
        let mut over = Vec::new();
        for Described {
            terminal, heard, ..
        } in now
        {
            let holding = self.by_terminal.entry(terminal.id).or_default();
            let Some(Programs { pids, strays, .. }) = running.get(&terminal.id) else {
                // Could not look: nothing is shown, and nothing is over. The
                // next look finds who made it anew.
                holding.heard = None;
                holding.holders.clear();
                continue;
            };
            let runs = |pid: &u32| pids.contains(pid) || strays.contains(pid);
            holding.seen.retain(|pid, _| runs(pid));
            for pid in pids.iter().chain(strays) {
                holding.seen.entry(*pid).or_insert(look);
            }
            if holding.heard != Some(*heard) {
                let last = holding.seen.values().max().copied();
                holding.holders = holding
                    .seen
                    .iter()
                    .filter(|(_, seen)| Some(**seen) == last)
                    .map(|(pid, _)| *pid)
                    .collect();
                // The last may be a step of a script that is a stray too.
                if holding.holders.iter().all(|pid| strays.contains(pid)) {
                    holding.holders.clone_from(strays);
                }
            } else {
                holding.holders.retain(runs);
            }
            holding.heard = Some(*heard);
            holding.activity = terminal.report.as_ref().map(|report| report.activity);
            if terminal.report.is_some() && holding.holders.is_empty() {
                over.push((terminal.id, *heard));
            }
        }
        over
    }

    /// Whether the program that made terminal `id`'s report was running at
    /// the last look.
    fn held(&self, id: u64) -> bool {
        self.by_terminal
            .get(&id)
            .is_some_and(|holding| !holding.holders.is_empty())
    }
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
                .filter_map(|(id, pid)| {
                    let mut programs = programs_of(pid, &rows)?;
                    programs.strays = strays_of(pid, &rows, |pid| table.console(pid));
                    Some((id, programs))
                })
                .collect(),
        )
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default()
}

/// The programs the shell with process `shell` started and that still run, or
/// `None` when the shell is not among `rows`.
fn programs_of(shell: u32, rows: &[ProcessRow]) -> Option<Programs> {
    let shell = rows.iter().find(|row| row.pid == shell && row.pid != 0)?;
    let same_name =
        |outer: &ProcessRow, inner: &ProcessRow| inner.name.eq_ignore_ascii_case(&outer.name);
    let mut names: Vec<String> = Vec::new();
    for row in children_of(innermost(shell, rows, same_name), rows) {
        if !names.contains(&row.name) {
            names.push(row.name.clone());
        }
    }
    names.sort();
    // `bash build.sh` in bash is a program, though its name is the shell's.
    let same_run = |outer: &ProcessRow, inner: &ProcessRow| {
        same_name(outer, inner)
            && match (&outer.command_line, &inner.command_line) {
                (Some(ran), Some(runs)) => {
                    arguments(ran, &outer.name) == arguments(runs, &inner.name)
                }
                _ => true,
            }
    };
    let pids = children_of(innermost(shell, rows, same_run), rows)
        .map(|row| row.pid)
        .collect();
    Some(Programs {
        names,
        pids,
        strays: Vec::new(),
    })
}

/// The processes with no parent left that run in the `console` of `shell`.
fn strays_of(shell: u32, rows: &[ProcessRow], console: impl Fn(u32) -> Option<u32>) -> Vec<u32> {
    let Some(own) = console(shell) else {
        return Vec::new();
    };
    let there: HashSet<u32> = rows.iter().map(|row| row.pid).collect();
    rows.iter()
        .filter(|row| row.parent_pid == 0 || !there.contains(&row.parent_pid))
        .map(|row| row.pid)
        .filter(|pid| *pid != shell && *pid != own && console(*pid) == Some(own))
        .collect()
}

/// The shell at the end of those that run nothing but one shell each, the
/// `same` as themselves.
fn innermost<'a>(
    mut shell: &'a ProcessRow,
    rows: &'a [ProcessRow],
    same: impl Fn(&ProcessRow, &ProcessRow) -> bool,
) -> &'a ProcessRow {
    for _ in 0..SAME_SHELL_DEPTH {
        let mut started = children_of(shell, rows);
        match (started.next(), started.next()) {
            (Some(only), None) if same(shell, only) => shell = only,
            _ => break,
        }
    }
    shell
}

/// What follows the program in the command line of the process `name`. The
/// program may be a path with spaces that nothing quotes.
fn arguments<'a>(line: &'a str, name: &str) -> &'a str {
    let line = line.trim();
    let rest = if let Some(quoted) = line.strip_prefix('"') {
        quoted.split_once('"').map(|(_, rest)| rest)
    } else {
        line.match_indices(name)
            .map(|(at, _)| &line[at + name.len()..])
            .find(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
            .or_else(|| line.split_once(char::is_whitespace).map(|(_, rest)| rest))
    };
    rest.unwrap_or_default().trim()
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
    use floti_protocol::channels::sessions::TerminalReport;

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
                report: None,
            },
            pid: 10,
            written,
            heard: 0,
        }
    }

    /// Terminal 1 once `heard` reports were read, the last of them `activity`.
    fn reporting(heard: u64, activity: SessionActivity) -> [Described; 1] {
        let mut described = described(1, 0);
        described.heard = heard;
        described.terminal.report = Some(TerminalReport {
            activity,
            progress: None,
            waiting_for: None,
            message: None,
            since_ms: 1,
        });
        [described]
    }

    /// Terminal 1's shell running `pids`.
    fn runs(pids: &[u32]) -> Running {
        Running::from([(
            1,
            Programs {
                names: Vec::new(),
                pids: pids.to_vec(),
                strays: Vec::new(),
            },
        )])
    }

    /// Terminal 1's shell running `pids`, with `strays` in its terminal.
    fn runs_beside(pids: &[u32], strays: &[u32]) -> Running {
        let mut running = runs(pids);
        running.get_mut(&1).unwrap().strays = strays.to_vec();
        running
    }

    fn names(shell: u32, rows: &[ProcessRow]) -> Option<Vec<String>> {
        programs_of(shell, rows).map(|programs| programs.names)
    }

    fn with_line(row: ProcessRow, line: &str) -> ProcessRow {
        ProcessRow {
            command_line: Some(line.to_owned()),
            ..row
        }
    }

    #[test]
    fn what_runs_is_what_the_shell_itself_started() {
        let mut rows = vec![row(1, 0, "keeper"), row(10, 1, "pwsh.exe")];
        assert_eq!(names(10, &rows), Some(vec![]), "at its prompt");
        rows.extend([
            row(12, 10, "node.exe"),
            row(13, 12, "esbuild.exe"),
            row(14, 10, "git.exe"),
            row(15, 10, "node.exe"),
        ]);
        assert_eq!(
            names(10, &rows),
            Some(vec!["git.exe".to_owned(), "node.exe".to_owned()])
        );
        assert_eq!(names(99, &rows), None, "the shell was not seen");
    }

    #[test]
    fn a_shell_that_starts_itself_again_is_one_shell() {
        let mut rows = vec![row(10, 1, "bash.exe"), row(11, 10, "Bash.exe")];
        assert_eq!(names(10, &rows), Some(vec![]));
        rows.push(row(12, 11, "vim.exe"));
        assert_eq!(names(10, &rows), Some(vec!["vim.exe".to_owned()]));
        // A table read while it changed may hold a cycle.
        let cycle = [row(10, 11, "sh"), row(11, 10, "sh")];
        assert!(programs_of(10, &cycle).is_some());
    }

    #[test]
    fn a_script_a_shell_runs_in_another_of_itself_is_a_program() {
        let shell = with_line(
            row(10, 1, "bash.exe"),
            r#""C:\Program Files\Git\bin\bash.exe""#,
        );
        let inner = with_line(
            row(11, 10, "bash.exe"),
            r"C:\Program Files\Git\usr\bin\bash.exe",
        );
        let pids = |rows: &[ProcessRow]| programs_of(10, rows).unwrap().pids;
        let mut rows = vec![shell, inner];
        assert_eq!(pids(&rows), [0; 0], "one shell, started again");
        rows.push(with_line(row(12, 11, "bash.exe"), "bash build.sh"));
        assert_eq!(pids(&rows), [12]);
        assert_eq!(names(10, &rows), Some(vec![]), "its name says nothing");
        // On Linux, a login shell and a script of the same shell's.
        let rows = [
            with_line(row(10, 1, "bash"), "-bash"),
            with_line(row(11, 10, "bash"), "/usr/bin/bash /home/a b/run.sh"),
        ];
        assert_eq!(pids(&rows), [11]);
    }

    #[test]
    fn a_report_is_listed_while_the_program_that_made_it_runs() {
        use SessionActivity::{Busy, Error, Waiting};
        let mut reports = Reports::default();
        let first = reporting(1, Busy);
        assert!(reports.unsettled(&first), "nobody has been found yet");
        assert!(!reports.held(1));
        assert_eq!(reports.look(&first, &runs(&[20])), []);
        assert!(reports.held(1));
        // Progress is no reason to read the machine; another state is.
        assert!(!reports.unsettled(&reporting(2, Busy)));
        assert!(reports.unsettled(&reporting(2, Waiting)));
        // It ends, with another started since that has said nothing.
        assert_eq!(reports.look(&first, &runs(&[21])), [(1, 1)]);
        assert!(!reports.held(1));
        // That one reports too, the very same.
        assert!(reports.unsettled(&reporting(2, Busy)));
        assert_eq!(reports.look(&reporting(2, Busy), &runs(&[21])), []);
        assert!(reports.held(1));
        // One written with nothing running is nobody's.
        assert_eq!(reports.look(&reporting(3, Error), &runs(&[])), [(1, 3)]);
        assert!(!reports.held(1));
    }

    #[test]
    fn a_report_is_not_held_by_a_program_that_ran_before_it() {
        use SessionActivity::Busy;
        let mut reports = Reports::default();
        // A server in the background, then a build that reports and ends.
        reports.look(&[described(1, 0)], &runs(&[30]));
        reports.look(&reporting(1, Busy), &runs(&[30, 31]));
        assert!(reports.held(1));
        assert_eq!(reports.look(&reporting(1, Busy), &runs(&[30])), [(1, 1)]);
        // With nothing else there, a new one is the server's.
        assert_eq!(reports.look(&reporting(2, Busy), &runs(&[30])), []);
        assert!(reports.held(1));
    }

    #[test]
    fn a_script_whose_parent_has_gone_holds_its_report_through_its_steps() {
        use SessionActivity::Busy;
        let mut reports = Reports::default();
        // The script (20) is one, and each step it runs.
        reports.look(&[described(1, 0)], &runs_beside(&[], &[20, 21]));
        reports.look(&reporting(1, Busy), &runs_beside(&[], &[20, 22]));
        assert_eq!(
            reports.look(&reporting(1, Busy), &runs_beside(&[], &[20, 23])),
            []
        );
        assert!(reports.held(1));
        assert_eq!(reports.look(&reporting(1, Busy), &runs(&[])), [(1, 1)]);
        // A program the shell is known to have started is told from them.
        reports.look(&[described(1, 1)], &runs_beside(&[], &[20]));
        reports.look(&reporting(2, Busy), &runs_beside(&[30], &[20]));
        assert_eq!(
            reports.look(&reporting(2, Busy), &runs_beside(&[], &[20])),
            [(1, 2)]
        );
    }

    #[test]
    fn a_stray_is_a_parentless_process_in_the_shells_own_console() {
        let rows = [
            row(10, 1, "bash.exe"),
            row(1, 0, "keeper.exe"),
            row(11, 10, "bash.exe"),
            row(12, 99, "bash.exe"),
            row(13, 0, "sleep.exe"),
            row(14, 99, "bash.exe"),
            row(15, 99, "window.exe"),
        ];
        let console = |pid| match pid {
            10..=13 => Some(50),
            14 => Some(60),
            _ => None,
        };
        assert_eq!(strays_of(10, &rows, console), [12, 13]);
        assert_eq!(strays_of(10, &rows, |_| None), [0; 0], "no such thing here");
    }

    #[test]
    fn a_machine_that_cannot_be_read_shows_no_report_and_ends_none() {
        let mut reports = Reports::default();
        let now = reporting(1, SessionActivity::Waiting);
        reports.look(&now, &runs(&[20]));
        assert_eq!(reports.look(&now, &Running::new()), []);
        assert!(!reports.held(1));
        assert_eq!(
            listed(now.to_vec(), &Running::new(), &reports)[0].report,
            None
        );
        assert_eq!(reports.look(&now, &runs(&[20])), []);
        assert!(reports.held(1), "found again");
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
