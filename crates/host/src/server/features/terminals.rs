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
//! ([`Reports`]), and let go once they have ended. A report nobody is found
//! for is looked for as it comes, while its program is most likely there.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Weak};
use std::time::Duration;

use floti_protocol::channels::sessions::{PlainTerminal, PtermList, SessionActivity};
use tokio::sync::watch;
use tokio::time::MissedTickBehavior;

use crate::platform::process_table::{ProcessRow, ProcessTable};
use crate::server::events::Events;
use crate::server::hosted::Hosted;
use crate::session::{ClientId, Described, Heard};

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

/// How near a program's start is known: Linux counts it in hundredths of a
/// second.
const START_WITHIN_MS: u64 = 20;

/// How long a report may take from its program to the host. One read sooner
/// than this after a program started may be of the program before it.
const ON_ITS_WAY_MS: u64 = 250;

/// What each terminal's shell runs, by terminal: none where that is not known.
type Running = HashMap<u64, Programs>;

/// The programs a shell started that still run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Programs {
    /// Their names, as the list has them.
    names: Vec<String>,
    /// Their processes. A script run by a shell of the same name is one here,
    /// though it is not among the names.
    processes: Vec<Program>,
}

/// One process in a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Program {
    pid: u32,
    /// When it started, in milliseconds since the epoch, where the OS says.
    started_ms: Option<u64>,
    /// Whether its parent has gone, so nothing says which of the strays
    /// started which, or whether the shell did.
    stray: bool,
}

impl Program {
    /// Whether it is one of `programs`, and not a later one under its id. Its
    /// start may read a little apart from one look to the next.
    fn is_in(&self, programs: &[Self]) -> bool {
        programs.iter().any(|other| {
            other.pid == self.pid
                && match (self.started_ms, other.started_ms) {
                    (Some(one), Some(another)) => one.abs_diff(another) <= START_WITHIN_MS,
                    _ => true,
                }
        })
    }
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

/// Whose each terminal's report is. A report names no process, so it is told
/// by when each program started and when a line was last entered in the
/// terminal, as a line is what starts one ([`Holding::made_by`]). Where that
/// does not tell, the report is nobody's and is let go: a state not shown is
/// better than a wrong one.
#[derive(Default)]
struct Reports {
    by_terminal: HashMap<u64, Holding>,
}

#[derive(Default)]
struct Holding {
    /// What ran at the last look.
    ran: Vec<Program>,
    /// [`Described::heard`] at the last look.
    heard: Option<Heard>,
    /// What was reported then.
    activity: Option<SessionActivity>,
    /// The programs the report stands with. It goes with the last of them.
    holders: Vec<Program>,
    /// The line after which a report came with nothing running that the line
    /// can have started, by [`Heard::entered_ms`].
    alone_since: Option<u64>,
    /// The last look could not be made, so nothing is shown.
    unread: bool,
}

impl Holding {
    /// The programs of `running` that made the report `heard`, or none where
    /// that cannot be told.
    ///
    /// One that started after the report was read never did. Of the others it
    /// is, in this order:
    /// 1. the last started since a line was entered;
    /// 2. the one that made those before, while it runs;
    /// 3. the last started, once a report before this one came after the same
    ///    line with nothing else there. The first such may be of a program
    ///    that came and went unseen beside it.
    ///
    /// Nobody made it where a program that ended since the last look may have.
    /// Of strays it is all there are to choose from, as the last may be a step
    /// of another.
    fn made_by(&self, heard: Heard, running: &[Program]) -> Vec<Program> {
        let before = |program: &Program| program.started_ms.is_some_and(|at| at <= heard.at_ms);
        let since_the_line = |program: &Program| {
            program
                .started_ms
                .is_some_and(|at| at + START_WITHIN_MS >= heard.entered_ms)
        };
        let there: Vec<Program> = running.iter().copied().filter(before).collect();
        let held = there.iter().filter(|each| each.is_in(&self.holders));
        let new: Vec<Program> = there.iter().copied().filter(since_the_line).collect();
        let among: Vec<Program> = if !new.is_empty() {
            // A line entered while a script waits for the user is its answer.
            let answered = self.activity == Some(SessionActivity::Waiting);
            let asked = held.filter(|each| answered && each.stray && !each.is_in(&new));
            new.iter().chain(asked).copied().collect()
        } else if held.clone().next().is_some() {
            held.copied().collect()
        } else if self.alone_since == Some(heard.entered_ms) {
            there
        } else {
            return Vec::new();
        };
        let Some(last) = among
            .iter()
            .max_by_key(|each| (each.started_ms, !each.stray))
            .copied()
        else {
            return Vec::new();
        };
        let makers: Vec<Program> = if last.stray {
            among.into_iter().filter(|each| each.stray).collect()
        } else {
            vec![last]
        };
        let first_ms = makers.iter().filter_map(|each| each.started_ms).min();
        let may_have_made_it = |ended: &Program| match (ended.started_ms, first_ms) {
            (Some(at), _) if at > heard.at_ms => false,
            // A step of the script that still runs.
            (Some(at), Some(first)) if at >= first => !(ended.stray && last.stray),
            (Some(_), Some(first)) => first + ON_ITS_WAY_MS > heard.at_ms,
            _ => true,
        };
        let mut ended = self.ran.iter().filter(|each| !each.is_in(running));
        if ended.any(may_have_made_it) {
            return Vec::new();
        }
        makers
    }

    /// Takes in what `running` found with the last report `heard`.
    fn look(&mut self, heard: Heard, running: &[Program]) {
        if self.heard == Some(heard) {
            self.holders.retain(|each| each.is_in(running));
        } else {
            self.holders = self.made_by(heard, running);
            let may_have_started = |each: &Program| {
                each.started_ms
                    .is_none_or(|at| at + START_WITHIN_MS >= heard.entered_ms)
            };
            if !running.iter().any(may_have_started) {
                self.alone_since = Some(heard.entered_ms);
            }
        }
        self.heard = Some(heard);
        self.ran = running.to_vec();
        self.unread = false;
    }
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
    fn look(&mut self, now: &[Described], running: &Running) -> Vec<(u64, Heard)> {
        self.by_terminal
            .retain(|id, _| now.iter().any(|each| each.terminal.id == *id));
        let mut over = Vec::new();
        for Described {
            terminal, heard, ..
        } in now
        {
            let holding = self.by_terminal.entry(terminal.id).or_default();
            let Some(programs) = running.get(&terminal.id) else {
                // Nothing is over, and the next look goes on from the last.
                holding.unread = true;
                continue;
            };
            holding.look(*heard, &programs.processes);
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
            .is_some_and(|holding| !holding.unread && !holding.holders.is_empty())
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
                    let strays = strays_of(pid, &rows, |pid| table.console(pid));
                    programs.processes.extend(strays);
                    for program in &mut programs.processes {
                        program.started_ms = table.started_at_ms(program.pid);
                    }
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
    let processes = children_of(innermost(shell, rows, same_run), rows)
        .map(|row| Program {
            pid: row.pid,
            started_ms: None,
            stray: false,
        })
        .collect();
    Some(Programs { names, processes })
}

/// The processes with no parent left that run in the `console` of `shell`.
fn strays_of(
    shell: u32,
    rows: &[ProcessRow],
    console: impl Fn(u32) -> Option<u32>,
) -> Vec<Program> {
    let Some(own) = console(shell) else {
        return Vec::new();
    };
    let there: HashSet<u32> = rows.iter().map(|row| row.pid).collect();
    rows.iter()
        .filter(|row| row.parent_pid == 0 || !there.contains(&row.parent_pid))
        .map(|row| row.pid)
        .filter(|pid| *pid != shell && *pid != own && console(*pid) == Some(own))
        .map(|pid| Program {
            pid,
            started_ms: None,
            stray: true,
        })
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
            heard: Heard::default(),
        }
    }

    /// Terminal 1 once `count` reports were read, the last of them `activity`,
    /// at `at_ms`, with a line last entered at `entered_ms`.
    fn reporting(
        count: u64,
        activity: SessionActivity,
        entered_ms: u64,
        at_ms: u64,
    ) -> [Described; 1] {
        let mut described = described(1, 0);
        described.heard = Heard {
            count,
            at_ms,
            entered_ms,
        };
        described.terminal.report = Some(TerminalReport {
            activity,
            progress: None,
            waiting_for: None,
            message: None,
            since_ms: 1,
        });
        [described]
    }

    /// Terminal 1's shell running `started`, each a process and when it
    /// started, with `strays` in its terminal.
    fn runs_beside(started: &[(u32, u64)], strays: &[(u32, u64)]) -> Running {
        let program = |stray| {
            move |(pid, at): &(u32, u64)| Program {
                pid: *pid,
                started_ms: Some(*at),
                stray,
            }
        };
        let of_the_shell = started.iter().map(program(false));
        let processes = of_the_shell
            .chain(strays.iter().map(program(true)))
            .collect();
        Running::from([(
            1,
            Programs {
                names: Vec::new(),
                processes,
            },
        )])
    }

    fn runs(started: &[(u32, u64)]) -> Running {
        runs_beside(started, &[])
    }

    /// What is over once `now` is looked at with `running`.
    fn over(reports: &mut Reports, now: &[Described], running: &Running) -> bool {
        let over = reports.look(now, running);
        assert!(over.iter().all(|each| *each == (1, now[0].heard)));
        !over.is_empty()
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
        let pids = |rows: &[ProcessRow]| -> Vec<u32> {
            let programs = programs_of(10, rows).unwrap().processes;
            programs.iter().map(|program| program.pid).collect()
        };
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
        let build = runs(&[(20, 1_010)]);
        let first = reporting(1, Busy, 1_000, 2_000);
        assert!(reports.unsettled(&first), "nobody has been found yet");
        assert!(!reports.held(1));
        assert!(!over(&mut reports, &first, &build));
        assert!(reports.held(1));
        // Progress is no reason to read the machine; another state is.
        assert!(!reports.unsettled(&reporting(2, Busy, 1_000, 2_100)));
        assert!(reports.unsettled(&reporting(2, Waiting, 1_000, 2_100)));
        // It ends, with another started since that has said nothing.
        let next = runs(&[(21, 3_000)]);
        assert!(over(&mut reports, &first, &next));
        assert!(!reports.held(1));
        // That one reports too, the very same.
        let second = reporting(2, Busy, 1_000, 3_100);
        assert!(reports.unsettled(&second));
        assert!(!over(&mut reports, &second, &next));
        assert!(reports.held(1));
        // One written with nothing running is nobody's.
        let last = reporting(3, Error, 1_000, 5_000);
        assert!(over(&mut reports, &last, &runs(&[])));
        assert!(!reports.held(1));
    }

    #[test]
    fn a_last_report_is_not_passed_to_what_started_after_it() {
        use SessionActivity::{Busy, Error};
        // `build && server`, the build seen before it ended.
        let mut reports = Reports::default();
        let working = reporting(1, Busy, 1_000, 2_000);
        reports.look(&working, &runs(&[(20, 1_010)]));
        let failed = reporting(2, Error, 1_000, 4_000);
        let server = runs(&[(21, 4_020)]);
        assert!(over(&mut reports, &failed, &server));
        // Read late, once the server had started.
        let mut reports = Reports::default();
        reports.look(&working, &runs(&[(20, 1_010)]));
        let late = reporting(2, Error, 1_000, 4_050);
        assert!(over(&mut reports, &late, &server));
        // What the server reports later is its own.
        let own = reporting(3, Busy, 1_000, 9_000);
        assert!(!over(&mut reports, &own, &server));
        assert!(reports.held(1));
        // The build came and went unseen.
        let mut reports = Reports::default();
        assert!(over(&mut reports, &failed, &server));
    }

    #[test]
    fn a_last_report_is_not_passed_to_what_ran_before_it() {
        use SessionActivity::{Busy, Waiting};
        // A server in the background, and a script beside it.
        let server = runs(&[(30, 1_010)]);
        let both = runs(&[(30, 1_010), (31, 5_010)]);
        let working = reporting(1, Busy, 5_000, 6_000);
        let blocked = reporting(2, Waiting, 5_000, 8_000);
        let mut reports = Reports::default();
        reports.look(&working, &both);
        assert!(reports.held(1));
        assert!(over(&mut reports, &blocked, &server), "as it ended");
        // The same where the server had reported before.
        let mut reports = Reports::default();
        reports.look(&reporting(1, Busy, 1_000, 2_000), &server);
        assert!(reports.held(1));
        reports.look(&reporting(1, Busy, 1_000, 2_000), &both);
        assert!(over(&mut reports, &blocked, &server));
        // The script came and went unseen.
        let mut reports = Reports::default();
        assert!(over(&mut reports, &blocked, &server));
        // Another with nothing beside it can only be the server's.
        let own = reporting(3, Busy, 5_000, 9_000);
        assert!(!over(&mut reports, &own, &server));
        assert!(reports.held(1));
    }

    #[test]
    fn of_two_programs_first_seen_together_the_later_started_holds_the_report() {
        use SessionActivity::Busy;
        let working = reporting(1, Busy, 1_000, 2_000);
        for newer_first in [true, false] {
            let mut both = [(20, 1_010), (21, 1_500)];
            if newer_first {
                both.reverse();
            }
            let mut reports = Reports::default();
            assert!(!over(&mut reports, &working, &runs(&both)));
            assert!(!over(&mut reports, &working, &runs(&[(21, 1_500)])));
            assert!(over(&mut reports, &working, &runs(&[(20, 1_010)])));
        }
    }

    #[test]
    fn a_program_the_user_answers_goes_on_holding_its_reports() {
        use SessionActivity::{Busy, Idle, Waiting};
        for before in [Waiting, Idle, Busy] {
            let mut reports = Reports::default();
            let program = runs(&[(20, 1_010)]);
            reports.look(&reporting(1, before, 1_000, 2_000), &program);
            let after = reporting(2, Busy, 7_000, 7_100);
            assert!(!over(&mut reports, &after, &program), "{before:?}");
            assert!(reports.held(1));
        }
        // A script of Git Bash's, which runs a step once it is answered.
        let mut reports = Reports::default();
        let asks = reporting(1, Waiting, 1_000, 2_000);
        reports.look(&asks, &runs_beside(&[], &[(20, 1_010)]));
        let answered = reporting(2, Busy, 7_000, 7_100);
        let step = runs_beside(&[], &[(20, 1_010), (21, 7_010)]);
        assert!(!over(&mut reports, &answered, &step));
        let script = runs_beside(&[], &[(20, 1_010)]);
        assert!(!over(&mut reports, &answered, &script));
    }

    #[test]
    fn a_program_is_told_by_its_id_and_its_start_which_may_read_a_little_apart() {
        use SessionActivity::Busy;
        let mut reports = Reports::default();
        let working = reporting(1, Busy, 1_000, 2_000);
        assert!(!over(&mut reports, &working, &runs(&[(20, 1_010)])));
        assert!(!over(&mut reports, &working, &runs(&[(20, 1_011)])));
        let further = reporting(2, Busy, 1_500, 2_100);
        assert!(!over(&mut reports, &further, &runs(&[(20, 1_009)])));
        // Its id given to another.
        assert!(over(&mut reports, &further, &runs(&[(20, 3_000)])));
    }

    #[test]
    fn a_program_whose_start_is_not_known_holds_no_report() {
        let mut running = runs(&[(20, 0)]);
        running.get_mut(&1).unwrap().processes[0].started_ms = None;
        let mut reports = Reports::default();
        for count in 1..=2 {
            let now = reporting(count, SessionActivity::Busy, 0, 100 * count);
            assert!(over(&mut reports, &now, &running));
        }
    }

    #[test]
    fn a_script_whose_parent_has_gone_holds_its_report_through_its_steps() {
        use SessionActivity::{Busy, Waiting};
        let mut reports = Reports::default();
        // The script (20) is one, and each step it runs, and a server in the
        // background (10) that an earlier line started is not.
        let server = (10, 500);
        let with = |step| runs_beside(&[], &[server, (20, 1_010), step]);
        reports.look(&[described(1, 0)], &with((21, 1_100)));
        let working = reporting(1, Busy, 1_000, 2_000);
        assert!(!over(&mut reports, &working, &with((22, 1_900))));
        assert!(!over(&mut reports, &working, &with((23, 2_500))));
        assert!(reports.held(1));
        let blocked = reporting(2, Waiting, 1_000, 3_000);
        let left = runs_beside(&[], &[server]);
        assert!(over(&mut reports, &blocked, &left));
        // A program the shell is known to have started is told from them.
        let mut reports = Reports::default();
        let beside = runs_beside(&[(30, 1_500)], &[(20, 1_010)]);
        assert!(!over(&mut reports, &working, &beside));
        let script = runs_beside(&[], &[(20, 1_010)]);
        assert!(over(&mut reports, &working, &script));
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
        let strays: Vec<u32> = strays_of(10, &rows, console)
            .iter()
            .map(|program| program.pid)
            .collect();
        assert_eq!(strays, [12, 13]);
        assert!(strays_of(10, &rows, |_| None).is_empty(), "no such thing");
    }

    #[test]
    fn a_machine_that_cannot_be_read_shows_no_report_and_ends_none() {
        let mut reports = Reports::default();
        let now = reporting(1, SessionActivity::Waiting, 1_000, 2_000);
        reports.look(&now, &runs(&[(20, 1_010)]));
        assert_eq!(reports.look(&now, &Running::new()), []);
        assert!(!reports.held(1));
        assert_eq!(
            listed(now.to_vec(), &Running::new(), &reports)[0].report,
            None
        );
        assert_eq!(reports.look(&now, &runs(&[(20, 1_010)])), []);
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
