//! `piSetup:*`: Pi's own configuration, for the Pi page and the agents' tools.
//!
//! The work is [`crate::agent::pi::setup`]'s. This keeps what undoes a change
//! while the host runs, runs the commands a person watches in a plain
//! terminal, and tells the clients when something changed. What undoes a
//! change may hold a key, so a client gets a number for it and nothing more.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use floti_protocol::channel::Router;
use floti_protocol::channels::pi_setup::{
    PiProbeRequest, PiProbed, PiProvider, PiRan, PiRun, PiRunRequest, PiServerDraft,
    PiSettingsPatch, PiSetup, PiSetupChange, PiSetupChanged, PiSetupGet, PiSetupProbe,
    PiSetupProviders, PiSetupRemoveServer, PiSetupRun, PiSetupSaveServer, PiSetupUndo,
    PiSetupWrote, PiTerminal,
};
use tokio::runtime::Handle;
use tokio::sync::broadcast::error::RecvError;

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::agent::PiBackend;
use crate::agent::ask::Asked;
use crate::agent::pi::extension::llama;
use crate::agent::pi::setup::own::Beside;
use crate::agent::pi::setup::{PackageEntry, Written, commands, given_key, probe, resolved_key};
use crate::plugins::net::transport::Transport;
use crate::server::events::Events;
use crate::server::hosted::Hosted;
use crate::session::{ClientId, ShownCommand, TermSize};
use crate::shown_command;

/// How long a command nobody watches may take: a package is fetched and
/// installed in it.
const COMMAND_WITHIN: Duration = Duration::from_secs(10 * 60);

/// How many changes can still be undone.
const UNDOS: usize = 50;

pub(super) struct PiSetupFeature {
    shared: PiSetupHandle,
    /// The changes to Pi's files, in the order they were routed.
    changes: Ordered,
}

/// Pi's configuration, for whoever inside the host changes it.
#[derive(Clone)]
pub(crate) struct PiSetupHandle(Arc<Shared>);

struct Shared {
    /// Weakly: a terminal being watched outlives nothing.
    hosted: Weak<Hosted>,
    events: Arc<Events>,
    runtime: Handle,
    transport: Transport,
    /// Floti's data folder, which holds the extension that sets up llama.cpp.
    data: PathBuf,
    /// Held while one of Pi's files is changed.
    writing: Mutex<()>,
    undos: Mutex<Undos>,
    /// The providers as last read, and the files they were read beside.
    providers: Mutex<Option<(Beside, Vec<PiProvider>)>>,
}

#[derive(Default)]
struct Undos {
    last: u64,
    kept: VecDeque<(u64, Undo)>,
}

#[derive(Clone)]
enum Undo {
    File(Written),
    /// The package `source` names, and its entries before: none where it was
    /// new.
    Package {
        source: String,
        before: Vec<PackageEntry>,
    },
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PiSetupFeature {
    pub fn new(context: &FeatureContext) -> Self {
        context.events.serve_events::<PiSetupChanged>();
        Self {
            shared: PiSetupHandle(Arc::new(Shared {
                hosted: Arc::downgrade(&context.hosted),
                events: Arc::clone(&context.events),
                runtime: Handle::current(),
                transport: Transport::new(),
                data: context.workspace.folders.data.clone(),
                writing: Mutex::new(()),
                undos: Mutex::default(),
                providers: Mutex::new(None),
            })),
            changes: Ordered::default(),
        }
    }

    /// The same, for the agents' tools.
    pub fn handle(&self) -> PiSetupHandle {
        self.shared.clone()
    }
}

impl PiSetupHandle {
    /// Does `work` with the Pi installed here.
    fn with<T>(
        &self,
        work: impl FnOnce(&Arc<Hosted>, &PiBackend) -> Result<T, String>,
    ) -> Result<T, String> {
        let hosted = self.0.hosted.upgrade().ok_or("The host is stopping.")?;
        let backends = hosted.backends().iter();
        let pi = backends
            .filter_map(|backend| backend.as_pi())
            .find(|pi| pi.is_installed())
            .ok_or("Pi is not installed on this computer.")?;
        work(&hosted, pi)
    }

    pub fn read(&self) -> Result<PiSetup, String> {
        self.with(|_, pi| pi.setup_files().read())
    }

    pub fn providers(&self) -> Result<Vec<PiProvider>, String> {
        self.with(|_, pi| {
            let beside = pi.beside();
            let kept = lock(&self.0.providers).clone();
            if let Some((read_beside, providers)) = kept
                && read_beside == beside
            {
                return Ok(providers);
            }
            let llama = llama::write(&self.0.data).ok();
            let providers = pi.providers(llama.as_deref());
            // What Pi could not say is asked again.
            if providers
                .iter()
                .all(|provider| provider.signed_in.is_some())
            {
                *lock(&self.0.providers) = Some((beside, providers.clone()));
            }
            Ok(providers)
        })
    }

    pub fn probe(&self, request: &PiProbeRequest) -> Result<PiProbed, String> {
        let address = probe::address(&request.base_url)?;
        let key = self.with(|hosted, pi| {
            let key = match (&request.key, &request.id) {
                (Some(key), _) => Some(given_key(key)?.to_owned()),
                (None, Some(id)) => pi.setup_files().key_of(id, &address)?,
                (None, None) => None,
            };
            let variable = |name: &str| hosted.variable(name);
            key.map_or(Ok(None), |key| resolved_key(&key, variable))
        })?;
        self.0.runtime.block_on(probe::models(
            &self.0.transport,
            &address,
            request.api.trim(),
            key.as_deref(),
            probe::WITHIN,
        ))
    }

    /// Adds or changes a server, and answers its id too.
    pub fn save_server(&self, draft: &PiServerDraft) -> Result<(String, PiSetupWrote), String> {
        let mut saved = String::new();
        let wrote = self.write(|pi| {
            let (id, written) = pi.setup_files().save_server(draft)?;
            saved = id;
            Ok(written)
        })?;
        Ok((saved, wrote))
    }

    pub fn remove_server(&self, id: &str) -> Result<PiSetupWrote, String> {
        self.write(|pi| pi.setup_files().remove_server(id))
    }

    pub fn change(&self, patch: &PiSettingsPatch) -> Result<PiSetupWrote, String> {
        self.write(|pi| pi.setup_files().change(patch))
    }

    fn write(
        &self,
        change: impl FnOnce(&PiBackend) -> Result<Option<Written>, String>,
    ) -> Result<PiSetupWrote, String> {
        self.with(|_, pi| {
            let writing = lock(&self.0.writing);
            let written = change(pi)?;
            let setup = pi.setup_files().read()?;
            drop(writing);
            let undo = written.map(|written| self.keep(Undo::File(written)));
            if undo.is_some() {
                self.0.changed();
            }
            Ok(PiSetupWrote { setup, undo })
        })
    }

    fn keep(&self, undo: Undo) -> u64 {
        let mut undos = lock(&self.0.undos);
        undos.last += 1;
        let number = undos.last;
        undos.kept.push_back((number, undo));
        if undos.kept.len() > UNDOS {
            undos.kept.pop_front();
        }
        number
    }

    pub fn undo(&self, number: u64) -> Result<PiSetup, String> {
        let undo = {
            let undos = lock(&self.0.undos);
            let kept = undos.kept.iter().find(|(kept, _)| *kept == number);
            kept.map(|(_, undo)| undo.clone())
        };
        match undo.ok_or("That can no longer be undone.")? {
            Undo::File(written) => self.with(|_, pi| {
                let _writing = lock(&self.0.writing);
                pi.setup_files().undo(&written)
            })?,
            Undo::Package { source, before } if before.is_empty() => {
                self.with(|_, pi| self.run_to_its_end(pi, &PiRun::Remove { source }))?;
            }
            Undo::Package { before, .. } => self.with(|_, pi| {
                for entry in &before {
                    let source = pi.package_from_anywhere(&entry.source);
                    self.run_to_its_end(pi, &PiRun::Install { source })?;
                }
                let _writing = lock(&self.0.writing);
                pi.setup_files().put_back(&before)
            })?,
        }
        lock(&self.0.undos).kept.retain(|(kept, _)| *kept != number);
        self.0.changed();
        self.read()
    }

    /// Runs one of Pi's commands to its end, with no window, and answers what
    /// undoes it.
    pub fn run(&self, run: &PiRun) -> Result<Option<u64>, String> {
        self.with(|_, pi| {
            let run = named_anywhere(pi, run)?;
            let entries = || match &run {
                PiRun::Install { source } | PiRun::Remove { source } => pi
                    .setup_files()
                    .entries_of(&commands::package_from_home(source, pi.home()), pi.home()),
                _ => Ok(Vec::new()),
            };
            let before = entries()?;
            self.run_to_its_end(pi, &run)?;
            if run == PiRun::RefreshModels {
                pi.forget_models();
            }
            let after = entries();
            self.0.changed();
            let after = after?;
            let undo = match &run {
                // One that was there already was only fetched again.
                PiRun::Install { source } | PiRun::Remove { source } if after != before => {
                    Some(Undo::Package {
                        source: source.clone(),
                        before,
                    })
                }
                _ => None,
            };
            Ok(undo.map(|undo| self.keep(undo)))
        })
    }

    fn arguments(&self, run: &PiRun) -> Result<Vec<OsString>, String> {
        let llama = llama::write(&self.0.data).map_err(|err| err.to_string())?;
        commands::arguments(run, &llama)
    }

    fn run_to_its_end(&self, pi: &PiBackend, run: &PiRun) -> Result<(), String> {
        let asked = pi
            .ask_own(&self.arguments(run)?, COMMAND_WITHIN)
            .map_err(|err| err.to_string())?;
        match asked {
            Asked::Answered(answer) if answer.succeeded => Ok(()),
            Asked::Answered(answer) => Err(commands::failure(&answer.stdout, &answer.stderr)),
            Asked::TimedOut => Err("Pi did not finish in 10 minutes and was stopped.".to_owned()),
            Asked::NotStarted => Err("Pi did not start.".to_owned()),
        }
    }

    /// Runs one in a plain terminal for `client`, and has everything read
    /// again once it ends.
    fn show(&self, client: ClientId, run: &PiRun, size: TermSize) -> Result<PiTerminal, String> {
        self.with(|hosted, pi| {
            let args = self.arguments(run)?;
            let command = pi.own_command(&args).map_err(|err| err.to_string())?;
            let mut shown = ShownCommand {
                name: "pi".to_owned(),
                program: command.program,
                args: command.args,
                env: command.env,
                folder: pi.home().to_path_buf(),
                size,
            };
            // Through `floti`, what a command that failed said stays to read.
            if let Some(floti) = hosted.floti_program().filter(|floti| floti.is_file()) {
                let program = std::mem::replace(&mut shown.program, floti.into_os_string());
                shown
                    .args
                    .splice(0..0, [shown_command::SUBCOMMAND.into(), program]);
            }
            let mut exits = hosted.terminals().exits();
            let terminal = hosted.show_command(client, shown)?;
            let shared = Arc::clone(&self.0);
            let id = terminal.id;
            self.0.runtime.spawn(async move {
                loop {
                    let ended = match exits.recv().await {
                        Ok(exit) => u64::try_from(exit.id.0) == Ok(id),
                        // Ones missed may have been this one.
                        Err(RecvError::Lagged(_)) => shared
                            .hosted
                            .upgrade()
                            .is_none_or(|hosted| hosted.terminals().get(id).is_none()),
                        Err(RecvError::Closed) => true,
                    };
                    if ended {
                        break;
                    }
                }
                let _ = tokio::task::spawn_blocking(move || {
                    let handle = Self(shared);
                    let _ = handle.with(|_, pi| {
                        pi.forget_models();
                        Ok(())
                    });
                    lock(&handle.0.providers).take();
                    handle.0.changed();
                })
                .await;
            });
            Ok(terminal)
        })
    }
}

/// `run` with a package named as Pi takes it from any folder.
fn named_anywhere(pi: &PiBackend, run: &PiRun) -> Result<PiRun, String> {
    Ok(match run {
        PiRun::Remove { source } => PiRun::Remove {
            source: pi.package_from_anywhere(&pi.setup_files().package_shown_as(source)?),
        },
        run => run.clone(),
    })
}

impl Shared {
    fn changed(&self) {
        if let Err(err) = self.events.emit::<PiSetupChanged>(&()) {
            log_line!("floti host: a change of Pi's setup could not be told: {err}");
        }
    }
}

impl Feature for PiSetupFeature {
    fn requests<'a>(&'a self, Caller { client, .. }: Caller, router: &mut Router<'a>) {
        let handle = || self.shared.clone();
        router
            .handle_blocking::<PiSetupGet, _>(move |()| {
                let pi = handle();
                move || pi.read()
            })
            .handle_blocking::<PiSetupProviders, _>(move |()| {
                let pi = handle();
                move || pi.providers()
            })
            .handle_blocking::<PiSetupProbe, _>(move |request| {
                let pi = handle();
                move || pi.probe(&request)
            })
            .handle_ordered::<PiSetupSaveServer, _>(&self.changes, move |draft| {
                let pi = handle();
                move || pi.save_server(&draft).map(|(_, wrote)| wrote)
            })
            .handle_ordered::<PiSetupRemoveServer, _>(&self.changes, move |named| {
                let pi = handle();
                move || pi.remove_server(&named.id)
            })
            .handle_ordered::<PiSetupChange, _>(&self.changes, move |patch| {
                let pi = handle();
                move || pi.change(&patch)
            })
            .handle_blocking::<PiSetupUndo, _>(move |undo| {
                let pi = handle();
                move || pi.undo(undo.undo)
            })
            .handle_blocking::<PiSetupRun, _>(move |PiRunRequest { run, cols, rows }| {
                let pi = handle();
                move || {
                    if commands::is_watched(&run) {
                        let terminal = pi.show(client, &run, TermSize::new(cols, rows))?;
                        return Ok(PiRan {
                            terminal: Some(terminal),
                            undo: None,
                        });
                    }
                    Ok(PiRan {
                        terminal: None,
                        undo: pi.run(&run)?,
                    })
                }
            });
    }
}
