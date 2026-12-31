//! The host's agents, for its clients: `agents:list`, `agents:read`,
//! `agents:write`, `agents:delete`, `agents:restore`, `agents:addShipped`,
//! `agents:render`, `agents:changed` and `agents:connectProvider`, which opens
//! the sign-in of an agent's own program in a plain terminal of the client.
//!
//! The agents are the files the host's starts read afresh
//! ([`FolderDefinitions`]), so a client sees the host it asks, and a change a
//! client makes reaches the next start with nothing cached in between. The
//! files are read and written by [`AgentEditor`], which keeps what it
//! replaces in floti.db. A host whose config folder is another host's to
//! write lists, reads and watches, and changes nothing there.
//!
//! `agents:render` renders instructions a client is editing as a note's
//! draft is rendered, with no notes to link to, reading and writing nothing.
//!
//! The folder is watched only while a client listens on `agents:changed`,
//! and every listening client is told each change, the host's own and an
//! outside editor's alike ([`AgentsWatch`]).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use floti_protocol::channel::Router;
use floti_protocol::channels::agents::{
    AddShippedAgent, AgentChange, AgentSummary, AgentUnusedLine, AgentsChange, AgentsChanged,
    AgentsListing, BadAgentFile, ConnectProvider, ConnectProviderRequest, DeleteAgent, ListAgents,
    ProviderConnect, ReadAgent, RenderAgentInstructions, RestoreAgent, ShippedAgent, WriteAgent,
};
use floti_protocol::{BackendDescriptor, ClientChannels, EventChannel as _};

use super::blocking::{BlockingRoutes, Keyed, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::agent_definitions::editing::{
    self, AgentEditor, FileState, READ_ONLY, canonical, unused_lines,
};
use crate::agent_definitions::folder::NOT_TEXT;
use crate::agent_definitions::parse::{DefinitionProblem, parse_agent, read_agent_file};
use crate::agent_definitions::seed::SHIPPED_AGENTS;
use crate::agent_definitions::watch::{AgentsWatch, Listening};
use crate::agent_definitions::{
    AgentDefinition, DEFAULT_AGENT_NAME, FolderDefinitions, is_default_name,
};
use crate::server::events::Events;
use crate::server::hosted::Hosted;
use crate::session::{ClientId, ShownCommand, TermSize};
use crate::store::Store;
use crate::workspace::render::render_markdown;

/// What a host that runs no tasks says to a sign-in: only a test's host is one.
const NO_RUNTIME: &str = "This host cannot open a sign-in.";

/// What a host whose agents come from no folder says: only a test's host is
/// one.
const NO_FOLDER: &str = "This host has no agents folder.";

/// Who listens on `agents:changed`, and the watch kept while anyone does.
type Watching = Listening<ClientId, AgentsWatch>;

pub(crate) struct Agents {
    state: Arc<AgentsState>,
    /// Every change to the agents folder, in the order it was asked for.
    changes: Ordered,
    /// Each client's start and end of listening, in the order they came, by
    /// client: a watch starts by reading the folder, off the connection's
    /// task. A client's listing waits for its listening before it, so an
    /// answer to a listing asked after a subscription means the watch is on.
    listens: Keyed<ClientId>,
}

/// What every agents request reads, and the watch kept for listeners.
struct AgentsState {
    hosted: Arc<Hosted>,
    store: Arc<Mutex<Store>>,
    events: Arc<Events>,
    /// Whether the host's config folder is another host's to write.
    read_only: bool,
    /// Where the watch runs; `None` outside a runtime, where nothing is
    /// watched.
    runtime: Option<tokio::runtime::Handle>,
    watching: Mutex<Watching>,
}

impl Agents {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        context.events.serve_events::<AgentsChanged>();
        // What an agent's own program answered after a list was given: the
        // agents are not others, what they can be started with is.
        for backend in context.hosted.backends() {
            let events = Arc::downgrade(&context.events);
            backend.tell_choices_read(Arc::new(move || {
                if let Some(events) = events.upgrade()
                    && let Err(err) =
                        events.emit::<AgentsChanged>(&AgentsChange { names: Vec::new() })
                {
                    log_line!("floti host: {err}");
                }
            }));
        }
        Ok(Self {
            state: Arc::new(AgentsState {
                hosted: Arc::clone(&context.hosted),
                store: context.hosted.ledger().shared_store(),
                events: Arc::clone(&context.events),
                read_only: context.workspace.run.config_read_only,
                runtime: tokio::runtime::Handle::try_current().ok(),
                watching: Mutex::new(Watching::default()),
            }),
            changes: Ordered::default(),
            listens: Keyed::default(),
        })
    }
}

impl AgentsState {
    /// `work` on the folder the host reads its agents from now.
    fn with_folder<T>(
        &self,
        work: impl FnOnce(&FolderDefinitions) -> Result<T, String>,
    ) -> Result<T, String> {
        let source = self.hosted.agent_source();
        let folder = source.folder().ok_or_else(|| NO_FOLDER.to_owned())?;
        work(folder)
    }

    /// `work` with the folder's editor, which keeps what it replaces in the
    /// store. A change made is measured at once by a watch that is on.
    fn edit<T>(
        &self,
        work: impl FnOnce(&AgentEditor<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        self.with_folder(|folder| {
            let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            work(&AgentEditor::new(
                folder,
                store.connection(),
                self.read_only,
            ))
        })
    }

    fn change(
        &self,
        work: impl FnOnce(&AgentEditor<'_>) -> Result<AgentChange, String>,
    ) -> Result<AgentChange, String> {
        let change = self.edit(work)?;
        if change.changed
            && let Some(watch) = self.watching().watch()
        {
            watch.poke();
        }
        Ok(change)
    }

    fn watching(&self) -> MutexGuard<'_, Watching> {
        self.watching.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens `request`'s backend's sign-in for `client`, and has what its
    /// program offers read again once that ends.
    fn connect(
        &self,
        client: ClientId,
        request: &ConnectProviderRequest,
    ) -> Result<ProviderConnect, String> {
        let none = || format!("No provider can be connected in {}.", request.backend);
        let backend = self
            .hosted
            .backends()
            .iter()
            .find(|backend| *backend.id() == request.backend)
            .map(Arc::clone)
            .ok_or_else(none)?;
        let sign_in = backend.provider_sign_in().ok_or_else(none)?;
        let runtime = self.runtime.clone().ok_or_else(|| NO_RUNTIME.to_owned())?;
        let command = sign_in.command().map_err(|err| err.to_string())?;
        let shown = ShownCommand {
            name: backend.id().to_string(),
            program: command.program,
            args: command.args,
            env: command.env,
            folder: command.folder,
            size: TermSize {
                cols: request.cols,
                rows: request.rows,
            },
        };
        let (terminal, ended) = self.hosted.show_to_its_end(client, shown)?;
        let backend = Arc::clone(&backend);
        runtime.spawn(async move {
            ended.await;
            let _ = tokio::task::spawn_blocking(move || {
                if let Some(sign_in) = backend.provider_sign_in() {
                    sign_in.ended();
                }
            })
            .await;
        });
        Ok(ProviderConnect { terminal })
    }

    /// The host's backends as they are now: an agent's choices read since
    /// the connection was made (a CLI updated in place) are offered. A read
    /// that is due is started and not waited for, because a launcher lists
    /// these as it opens: `agents:changed` tells its client when there is
    /// something else to offer, and it asks again.
    fn installed(&self) -> Vec<BackendDescriptor> {
        let backends = self.hosted.backends();
        for backend in backends {
            backend.read_choices_ahead();
        }
        backends
            .iter()
            .map(|backend| backend.capabilities())
            .collect()
    }

    /// Every agent the host has now.
    fn list(&self) -> Result<AgentsListing, String> {
        self.with_folder(|folder| {
            let mut listing = AgentsListing {
                folder: folder.dir().display().to_string(),
                read_only: self.read_only.then(|| READ_ONLY.to_owned()),
                agents: Vec::new(),
                bad: Vec::new(),
                shipped: Vec::new(),
                installed: None,
                found: None,
                starts_on: None,
            };
            if folder.serves_shipped() {
                listing.agents.push(self.summary(
                    &self.hosted.built_in_default_agent(),
                    None,
                    Vec::new(),
                ));
                // They are its agents, so none is offered to add.
                for agent in shipped_agents() {
                    listing.agents.push(self.summary(&agent, None, Vec::new()));
                }
                return Ok(listing);
            }
            let names = folder.file_names().map_err(|err| {
                format!(
                    "Floti could not read the agents folder {}: {err}",
                    folder.dir().display()
                )
            })?;
            // The default first, from its file when it has one, as a start
            // without an agent reads it. A file that is not an agent leaves
            // no default to list.
            if names.iter().any(|name| is_default_name(name)) {
                let file = folder
                    .file_of(DEFAULT_AGENT_NAME)
                    .unwrap_or_else(|| format!("{DEFAULT_AGENT_NAME}.md"));
                self.push_file(folder, DEFAULT_AGENT_NAME, &file, &mut listing);
            } else {
                listing.agents.push(self.summary(
                    &self.hosted.built_in_default_agent(),
                    None,
                    Vec::new(),
                ));
            }
            for name in names.iter().filter(|name| !is_default_name(name)) {
                self.push_file(folder, name, &format!("{name}.md"), &mut listing);
            }
            listing.shipped = shipped_agents()
                .iter()
                .filter(|agent| !names.contains(&agent.name))
                .map(shipped_entry)
                .collect();
            Ok(listing)
        })
    }

    /// The agent file `file` of `name`, onto the listing as an agent or as a
    /// file that is not one.
    fn push_file(
        &self,
        folder: &FolderDefinitions,
        name: &str,
        file: &str,
        listing: &mut AgentsListing,
    ) {
        let name = canonical(name);
        let bad = |hash: Option<String>, problems: &[DefinitionProblem]| BadAgentFile {
            name: name.to_owned(),
            file: file.to_owned(),
            hash,
            problems: problems.iter().map(editing::problem).collect(),
        };
        match FileState::of(&folder.dir().join(file)) {
            // Gone since the folder was read.
            Ok(FileState::Absent) => {}
            Err(err) => listing.bad.push(bad(
                None,
                &[DefinitionProblem::whole(format!(
                    "it could not be read: {err}"
                ))],
            )),
            Ok(FileState::Present { text: None, hash }) => listing
                .bad
                .push(bad(Some(hash), &[DefinitionProblem::whole(NOT_TEXT)])),
            Ok(FileState::Present {
                text: Some(text),
                hash,
            }) => {
                let reading = read_agent_file(name, &text);
                match &reading.agent {
                    Ok(agent) => {
                        let unused = unused_lines(agent, &reading);
                        listing.agents.push(self.summary(
                            agent,
                            Some((file.to_owned(), hash)),
                            unused,
                        ));
                    }
                    Err(problems) => listing.bad.push(bad(Some(hash), problems)),
                }
            }
        }
    }

    fn summary(
        &self,
        agent: &AgentDefinition,
        file: Option<(String, String)>,
        unused_lines: Vec<AgentUnusedLine>,
    ) -> AgentSummary {
        let (file, hash) = file.unzip();
        AgentSummary {
            name: agent.name.clone(),
            description: agent.description.clone(),
            file,
            hash,
            backends: self.hosted.agent_runs_on(agent),
            worktree: agent.worktree,
            can_start: agent.can_start,
            unused_lines,
            fields: editing::fields(agent),
            cannot_run: self.hosted.agent_cannot_run(agent),
        }
    }

    /// `client` listens on `agents:changed` now, or no longer: the folder is
    /// watched while anyone does.
    fn listening(&self, client: ClientId, listens: bool) {
        self.watching().set(client, listens, || {
            let runtime = self.runtime.as_ref()?;
            let source = self.hosted.agent_source();
            let folder = source.folder()?;
            let events = Arc::clone(&self.events);
            Some(AgentsWatch::start(
                folder.dir(),
                runtime,
                Arc::new(move |names| {
                    if let Err(err) = events.emit::<AgentsChanged>(&AgentsChange { names }) {
                        log_line!("floti host: {err}");
                    }
                }),
            ))
        });
    }
}

/// The shipped agents, parsed, by name.
fn shipped_agents() -> Vec<AgentDefinition> {
    SHIPPED_AGENTS
        .iter()
        .filter_map(|(file, text)| parse_agent(file.strip_suffix(".md")?, text).ok())
        .collect()
}

fn shipped_entry(agent: &AgentDefinition) -> ShippedAgent {
    ShippedAgent {
        name: agent.name.clone(),
        description: agent.description.clone(),
    }
}

impl Feature for Agents {
    fn requests<'a>(&'a self, Caller { client, .. }: Caller, router: &mut Router<'a>) {
        let state = || Arc::clone(&self.state);
        let changes = &self.changes;
        router
            // After this client's listening routed before it.
            .handle_keyed::<ListAgents, _, _, _>(&self.listens, move |()| {
                let agents = state();
                ([client], move || {
                    agents.list().map(|mut listing| {
                        listing.installed = Some(agents.installed());
                        listing.found = Some(agents.hosted.found_backends());
                        // The host's order, as a start that names nothing
                        // takes it, read from the disk alone; a host with
                        // no backend names none.
                        listing.starts_on = agents.hosted.listed_start();
                        listing
                    })
                })
            })
            .handle_blocking::<ReadAgent, _>(move |request| {
                let agents = state();
                move || agents.edit(|editor| editor.read(&request.name))
            })
            .handle_ordered::<WriteAgent, _>(changes, move |request| {
                let agents = state();
                move || agents.change(|editor| editor.write(&request))
            })
            .handle_ordered::<DeleteAgent, _>(changes, move |request| {
                let agents = state();
                move || agents.change(|editor| editor.delete(&request))
            })
            .handle_ordered::<RestoreAgent, _>(changes, move |request| {
                let agents = state();
                move || agents.change(|editor| editor.restore(&request.name))
            })
            .handle_ordered::<AddShippedAgent, _>(changes, move |request| {
                let agents = state();
                move || agents.change(|editor| editor.add_shipped(&request.name))
            })
            .handle_blocking::<RenderAgentInstructions, _>(|request| {
                move || Ok(render_markdown(&request.text, None, None))
            })
            .handle_blocking::<ConnectProvider, _>(move |request| {
                let agents = state();
                move || agents.connect(client, &request)
            });
    }

    fn subscriptions_changed(&self, client: ClientId, channels: &ClientChannels<'_>) {
        let listens = !channels.subscriptions_to(AgentsChanged::NAME).is_empty();
        let state = Arc::clone(&self.state);
        self.listens
            .spawn([client], move || state.listening(client, listens));
    }

    fn client_left(&self, client: ClientId) {
        let state = Arc::clone(&self.state);
        self.listens
            .spawn([client], move || state.listening(client, false));
    }
}
