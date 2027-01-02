//! What the host serves, one module per feature.
//!
//! Each feature registers its own request handlers ([`Feature::requests`]),
//! its terminal streams ([`Feature::streams`]) and, when it is built, the
//! event channels it publishes on ([`Events`]). The connection knows none of
//! them by name: it asks the features, so a feature grows without touching
//! the connection.
//!
//! A handler whose work blocks (a disk, a child process, the store's lock
//! or a lock held across one of those) never runs on the connection's task:
//! it is served through [`blocking::BlockingRoutes`]. Only an answer from
//! memory is served inline, and the guard test ([`tests`]) holds every
//! channel served inline to a list that says why each one may be.
//!
//! - [`sessions`]: launch and live sessions, and plain terminals.
//! - [`history`]: history, the transcript archive and usage.
//! - [`config`]: what composition reads of an agent's config.
//! - [`resources`]: processes and ports, what each hosted session holds.
//! - [`conversations`]: what is said in a session as its agent records it,
//!   and the texts clients queue for it.
//! - [`links`]: the pages of plugins a session and those below it are about
//!   (`session:links`, `session:takeLink`).
//! - [`local_models`]: the language models on this computer (`localModels:*`).
//! - [`speech`]: voice typing (`speech:*`): sound in, text out.
//! - [`timings`]: how long a phone's connections and openings took, kept only
//!   where the user made a folder for it (`timings:*`).
//! - [`commands`]: what a session takes behind a `/` (`session:commands`).
//! - [`forwards`]: connections to the loopback ports a session's own process
//!   tree listens on (`sessions:port`).
//! - [`workspace`]: the host's identity, settings and setup, and what the
//!   workspace features below share.
//! - [`discovery`]: project discovery, scan roots and workspaces.
//! - [`profiles`]: saved profiles.
//! - [`templates`]: workspace templates.
//! - [`content`]: notes and documents, and the renderer.
//! - [`files`]: the Files view.
//! - [`worktrees`]: a project's agent worktrees, listed and removed.
//! - [`agents`]: the agents the host's sessions start children as, listed,
//!   read, edited and watched.
//! - [`notices`]: the notices standing on the host (`notices:changed`), and
//!   dismissing one or allowing a parent more starts.
//! - [`plugins`]: registered plugin folders and `plugins:changed`, and the
//!   calls, asks and deliveries of the plugin pages clients frame.
//! - [`agent_browser`]: the agent browser tools' calls, carried to a client
//!   with a browser pane, and its answers.
//! - [`agent_plugin`]: the `agentPlugin:*` channels, which no client sends
//!   on, answered with nothing.
//! - [`carry`]: a client's own data, merged into the host's store once.
//! - [`wsl`]: keeping a WSL distro on this computer running while the host
//!   inside it has sessions (`wsl:keepAwake`).
//! - [`update`]: the host's own updates (`update:state`, `update:check`,
//!   `update:install`).
//! - [`route`]: how the host is reached from anywhere (`route:state`,
//!   `route:newAddress`).
//! - [`phones`]: the phones added by a code (`phones:*`).
//! - [`pi_setup`]: Pi's own configuration (`piSetup:*`).
//! - [`push`]: the phones told of their sessions while they are not connected
//!   (`push:register`, `push:unregister`).
//! - [`shares`]: the web pages sessions serve, shared on the user's tailnet
//!   or by a public link (`shares:state`, `shares:ask`).
//! - [`artifacts`]: the pages agents made, kept with their versions
//!   (`artifacts:*`), shared by [`shares`] too.
//! - [`panels`]: what is open beside each session and in each group, and the
//!   groups (`panels:*`, `groups:*`).

mod agent_browser;
mod agent_desktop;
mod agent_plugin;
mod agents;
mod artifacts;
mod background;
mod behind;
mod blocking;
mod carry;
mod changed_files;
mod commands;
mod config;
mod content;
mod conversations;
mod discovery;
mod family;
mod files;
mod forwards;
mod history;
mod links;
mod local_models;
mod notices;
mod panels;
mod phones;
mod pi_setup;
mod plugins;
mod profiles;
mod push;
mod resources;
mod route;
mod sessions;
mod shares;
mod speech;
mod templates;
mod terminals;
mod timings;
mod update;
mod workspace;
mod worktrees;
mod wsl;

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use floti_protocol::channel::{Router, StreamChannel, from_payload};
use floti_protocol::channels::sessions::TerminalFollow;
use floti_protocol::{ClientChannels, PROTOCOL_VERSION, Payload, ProtocolVersion};
use tokio::net::TcpStream;

use super::HostRun;
use super::attached::Attached;
use super::events::Events;
use super::hosted::Hosted;
use super::plugin_tools::HostPluginTools;
use crate::phones::Phones;
use crate::platform::folders::Folders;
use crate::route::Route;
use crate::session::{Attachment, ClientId, Session};
pub(crate) use agent_browser::BrowserRelay;
pub(crate) use agent_desktop::{DesktopCaller, DesktopRelay};
pub use artifacts::{
    ArtifactBook, EditCopy, Found, Maker, Problems, Publish, Published, Reach, Read, ReadAsk,
    Reading, SectionLine,
};
pub(crate) use blocking::{BlockingRoutes, Earlier, InFlight};
pub(crate) use discovery::ProjectsHandle;
pub(crate) use history::HistoryHandle;
pub(crate) use links::LinkBook;
pub(crate) use pi_setup::PiSetupHandle;
pub(crate) use profiles::ProfilesHandle;
pub use resources::ResourcesHandle;
pub(crate) use sessions::{ACTIVITY_POLL, ActivityHandle, SessionChanges};
#[cfg(test)]
pub(crate) use shares::Reach as Audience;
pub(crate) use shares::{LinkWish, ShareLink, ShareOf, Shares};
pub use shares::{TailscaleAt, TailscaleProgram};
pub(crate) use templates::WorkspacesHandle;
pub(crate) use update::Updates;
pub(crate) use workspace::WorkspaceContext;

use crate::workspace::reading::Readable;
use crate::workspace::roots::KnownRoots;
use crate::workspace::settings::SettingsService;

/// What every feature is built with.
pub(crate) struct FeatureContext {
    pub hosted: Arc<Hosted>,
    pub events: Arc<Events>,
    pub workspace: Arc<WorkspaceContext>,
}

/// Who a request comes from: the client, and the protocol version its
/// connection agreed. Every client is served in full, so nothing else about
/// it changes what it may ask; the version changes only how an answer is
/// shaped, leaving out what that version cannot read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Caller {
    pub client: ClientId,
    pub protocol: ProtocolVersion,
}

impl Caller {
    /// A client speaking this build's version.
    pub fn new(client: ClientId) -> Self {
        Self::speaking(client, PROTOCOL_VERSION)
    }

    /// A client whose connection agreed `protocol`.
    pub fn speaking(client: ClientId, protocol: ProtocolVersion) -> Self {
        Self { client, protocol }
    }
}

/// One feature of the host.
pub(crate) trait Feature: Send + Sync {
    /// Registers a handler for each request channel it serves, answering
    /// `caller`.
    fn requests<'a>(&'a self, caller: Caller, router: &mut Router<'a>);

    /// Registers each terminal stream it serves.
    fn streams<'a>(&'a self, streams: &mut Streams<'a>) {
        let _ = streams;
    }

    /// `client` subscribed or unsubscribed: `channels` are its
    /// subscriptions now.
    fn subscriptions_changed(&self, client: ClientId, channels: &ClientChannels<'_>) {
        let _ = (client, channels);
    }

    /// `client`'s connection has ended: whatever the feature holds for it
    /// alone goes.
    fn client_left(&self, client: ClientId) {
        let _ = client;
    }
}

/// A terminal a client opened a stream on: what it is sent; what the client
/// types goes to `session`.
pub(crate) struct TerminalAttachment {
    pub session: Arc<Session>,
    pub attachment: Attachment,
}

/// Who opens a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Viewer {
    pub client: ClientId,
    /// Whether it is a phone, which draws a terminal but is not where its
    /// program is looked after from.
    pub phone: bool,
    /// The protocol version its connection agreed.
    pub protocol: ProtocolVersion,
}

impl Viewer {
    /// `follow`, for a client that can read what one that follows is sent: the
    /// messages came with protocol 4.23.
    fn following(self, follow: Option<TerminalFollow>) -> Option<TerminalFollow> {
        follow.filter(|_| self.protocol >= ProtocolVersion::new(4, 23))
    }
}

/// A connection on the host's own loopback a client opened a stream on: what
/// the client sends is written to it, and what it answers is sent back.
pub(crate) struct SocketAttachment {
    pub socket: TcpStream,
    /// Settles, with the sentence the stream is closed with, when what the
    /// connection was opened for has ended (its session).
    pub ended: Pin<Box<dyn Future<Output = String> + Send>>,
}

/// What a stream carries once it is open.
pub(crate) enum StreamAttachment {
    Terminal(TerminalAttachment),
    Socket(SocketAttachment),
}

/// A stream being opened by work that takes time (a process-and-ports pass,
/// a connection), which the connection waits on while it serves on.
pub(crate) type Opening = Pin<Box<dyn Future<Output = Result<StreamAttachment, String>> + Send>>;

/// How a stream opens: now, or once its work is done. Either way an `Err` is
/// the sentence the stream is closed with.
pub(crate) enum StreamOpening {
    Now(Result<StreamAttachment, String>),
    Later(Opening),
}

type StreamHandler<'a> = Box<dyn Fn(Viewer, &Payload) -> StreamOpening + 'a>;

/// The stream channels the features serve, each with how a stream on it is
/// opened.
pub(crate) struct Streams<'a> {
    handlers: HashMap<&'static str, StreamHandler<'a>>,
}

impl<'a> Streams<'a> {
    fn new() -> Self {
        Self {
            handlers: HashMap::new(),
        }
    }

    fn insert(&mut self, name: &'static str, handler: StreamHandler<'a>) {
        let previous = self.handlers.insert(name, handler);
        assert!(previous.is_none(), "stream `{name}` is served twice");
    }

    /// Serves `C`, a terminal attached at once. The handler's `Err` is the
    /// sentence the stream is closed with.
    pub fn handle<C: StreamChannel>(
        &mut self,
        handler: impl Fn(Viewer, C::Open) -> Result<TerminalAttachment, String> + 'a,
    ) -> &mut Self {
        self.insert(
            C::NAME,
            Box::new(move |viewer, params| {
                StreamOpening::Now(
                    from_payload::<C::Open>(params)
                        .and_then(|open| handler(viewer, open))
                        .map(StreamAttachment::Terminal),
                )
            }),
        );
        self
    }

    /// Serves `C`, opened by work the handler returns, which the connection
    /// waits on while it serves on.
    pub fn handle_later<C: StreamChannel>(
        &mut self,
        handler: impl Fn(Viewer, C::Open) -> Opening + 'a,
    ) -> &mut Self {
        self.insert(
            C::NAME,
            Box::new(
                move |viewer, params| match from_payload::<C::Open>(params) {
                    Ok(open) => StreamOpening::Later(handler(viewer, open)),
                    Err(why) => StreamOpening::Now(Err(why)),
                },
            ),
        );
        self
    }

    /// Opens a stream on `channel` for `viewer`, or `None` when no feature
    /// serves it.
    pub fn open(&self, channel: &str, viewer: Viewer, params: &Payload) -> Option<StreamOpening> {
        self.handlers
            .get(channel)
            .map(|handler| handler(viewer, params))
    }

    fn served(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.handlers.keys().copied()
    }
}

/// Every feature the host serves.
pub(crate) struct Features {
    features: Vec<Box<dyn Feature>>,
    events: Arc<Events>,
    attached: Arc<Attached>,
    resources: ResourcesHandle,
    activity: ActivityHandle,
    changes: SessionChanges,
    settings: Arc<SettingsService>,
    browser: Arc<BrowserRelay>,
    desktop: Arc<DesktopRelay>,
    roots: Arc<KnownRoots>,
    reading: Arc<Readable>,
    host_plugin_tools: Arc<HostPluginTools>,
    updates: Updates,
    route: Route,
    phones: Phones,
    shares: Shares,
    artifacts: Arc<ArtifactBook>,
    links: Arc<LinkBook>,
    /// The plugin registry the plugins feature keeps: the host waits on its
    /// shutdown before it lets go of the store.
    plugins: crate::plugins::Registry,
    past: HistoryHandle,
    projects: ProjectsHandle,
    profiles: ProfilesHandle,
    pi: PiSetupHandle,
    local_models: Arc<crate::local_models::service::LocalModels>,
    workspaces: WorkspacesHandle,
}

impl Features {
    /// Builds each feature. Call it from inside a Tokio runtime: a feature
    /// may start the tasks that feed its events.
    ///
    /// The workspace's shared state is built first: it points each backend
    /// at the executable the settings choose before any feature captures how
    /// a backend runs.
    pub fn new(hosted: Arc<Hosted>, folders: Folders, run: HostRun) -> crate::Result<Self> {
        let wsl_program = run.wsl.clone();
        let tailscale = run.tailscale.clone();
        let models_from = run.local_models.clone();
        let home = run.home.clone();
        let speech_from = run.speech.clone();
        let data = folders.data.clone();
        let events = Arc::new(Events::new());
        let updates = Updates::new(
            Arc::clone(&events),
            &folders.data,
            run.updates.clone(),
            run.config_read_only,
        )?;
        let workspace = Arc::new(WorkspaceContext::new(&hosted, folders, run)?);
        let context = FeatureContext {
            hosted,
            events,
            workspace,
        };
        let resources = resources::Resources::new(&context)?;
        let handle = resources.handle();
        let focus = Arc::new(Mutex::new(sessions::Focus::default()));
        let push = push::PushChannels::new(&context, &data, Arc::clone(&focus))?;
        let sessions = sessions::Sessions::new(&context, Arc::clone(&focus), push.push().clone())?;
        let activity = sessions.activity();
        let changes = sessions.changes();
        let browser = Arc::new(BrowserRelay::new(&context.events));
        // Weakly: the host's sessions hold the agent tools, which hold this.
        let devices = Arc::downgrade(&context.hosted);
        let desktop = Arc::new(DesktopRelay::new(&context.events, focus, move |client| {
            devices
                .upgrade()?
                .device_of(client)
                .map(|device| device.fingerprint())
        }));
        let plugin_sessions = Arc::new(plugins::PluginSessions::new(&context.hosted));
        let agent_plugin = agent_plugin::AgentPluginChannels::new(&context.events);
        let host_plugin_tools = Arc::new(HostPluginTools::new(plugins::tool_caller(
            Arc::downgrade(&plugin_sessions),
        )));
        let attached = Arc::new(Attached::serve(Arc::clone(&context.events))?);
        let history = history::History::new(&context)?;
        let past = history.handle();
        let carry = carry::Carry::new(&context, past.clone());
        let discovery = discovery::Discovery::new(&context)?;
        let projects = discovery.handle();
        let saved_profiles = profiles::Profiles::new(&context)?;
        let profiles = saved_profiles.handle();
        let templates = templates::Templates::new(&context)?;
        let workspaces = templates.handle();
        let forwards = forwards::Forwards::new(&context, handle.clone());
        let mut features: Vec<Box<dyn Feature>> = vec![
            Box::new(sessions),
            Box::new(conversations::Conversations::new(&context)),
            Box::new(commands::Commands::new(&context)),
            Box::new(forwards),
            Box::new(history),
            Box::new(carry),
            Box::new(config::Config::new(&context)?),
            Box::new(resources),
            Box::new(workspace::Workspace::new(&context)?),
            Box::new(discovery),
            Box::new(saved_profiles),
            Box::new(templates),
            Box::new(content::Content::new(&context)?),
            Box::new(files::Files::new(&context)?),
            Box::new(worktrees::Worktrees::new(&context)?),
            Box::new(agents::Agents::new(&context)?),
            Box::new(notices::Notices::new(&context)?),
        ];
        let session_links = links::Links::new(&context);
        let links = Arc::clone(session_links.book());
        features.push(Box::new(session_links));
        let plugins = plugins::Plugins::new(
            &context,
            activity.clone(),
            plugin_sessions,
            Arc::clone(&host_plugin_tools),
            &links,
        )?;
        let plugin_registry = plugins.registry().clone();
        features.push(Box::new(plugins));
        features.push(Box::new(Arc::clone(&browser)));
        features.push(Box::new(Arc::clone(&desktop)));
        features.push(Box::new(agent_plugin));
        features.push(Box::new(wsl::Wsl::new(&context, wsl_program)));
        features.push(Box::new(updates.clone()));
        let route = route::serve(&context, &data)?;
        features.push(Box::new(route.clone()));
        let added = phones::PhonesFeature::new(&context, &data, route.clone(), push.forgets())?;
        let phones = added.phones().clone();
        features.push(Box::new(added));
        features.push(Box::new(push));
        let pi_setup = pi_setup::PiSetupFeature::new(&context);
        let pi = pi_setup.handle();
        features.push(Box::new(pi_setup));
        let kept = artifacts::Artifacts::new(&context, &data)?;
        let artifacts = Arc::clone(kept.book());
        features.push(Box::new(kept));
        let shares = Shares::serve(&context, handle.clone(), tailscale, &data, &artifacts)?;
        features.push(Box::new(shares.clone()));
        features.push(Box::new(panels::Panels::new(&context)?));
        let names = speech::KnownNames {
            hosted: Arc::downgrade(&context.hosted),
            projects: projects.clone(),
            plugins: plugin_registry.clone(),
            links: Arc::clone(&links),
        };
        features.push(Box::new(speech::SpeechFeature::new(
            &context,
            &data,
            &speech_from,
            names,
        )?));
        let moved = changes.clone();
        let local_models = local_models::LocalModelsFeature::new(
            &context,
            models_from,
            home,
            &data,
            Box::new(move || moved.moved()),
        )?;
        let models = Arc::clone(local_models.models());
        features.push(Box::new(local_models));
        features.push(Box::new(timings::Timings::new(&data)));
        Ok(Self {
            features,
            events: context.events,
            attached,
            resources: handle,
            activity,
            changes,
            settings: Arc::clone(&context.workspace.settings),
            browser,
            desktop,
            roots: Arc::clone(&context.workspace.roots),
            reading: Arc::clone(&context.workspace.reading),
            host_plugin_tools,
            updates,
            route,
            phones,
            shares,
            artifacts,
            links,
            plugins: plugin_registry,
            past,
            projects,
            profiles,
            workspaces,
            pi,
            local_models: models,
        })
    }

    /// The links plugins left in sessions, for the tools that open one.
    pub(crate) fn links(&self) -> &Arc<LinkBook> {
        &self.links
    }

    /// The models of this computer, for the sessions that run on them.
    pub(crate) fn local_models(&self) -> &Arc<crate::local_models::service::LocalModels> {
        &self.local_models
    }

    /// The plugin registry, for the host to shut down as it stops.
    pub fn plugins(&self) -> &crate::plugins::Registry {
        &self.plugins
    }

    pub fn events(&self) -> &Events {
        &self.events
    }

    /// Who is attached now, which each welcomed connection enters.
    pub fn attached(&self) -> &Arc<Attached> {
        &self.attached
    }

    /// The activity pass, for what inside the host reads the listing now.
    pub fn activity(&self) -> &ActivityHandle {
        &self.activity
    }

    /// What a user does to a session, for the tools that do it.
    pub fn changes(&self) -> &SessionChanges {
        &self.changes
    }

    /// The host's settings, for what inside the host follows them.
    pub fn settings(&self) -> &Arc<SettingsService> {
        &self.settings
    }

    /// The agent browser tools' relay, for the family that carries calls on
    /// it.
    pub fn browser(&self) -> &Arc<BrowserRelay> {
        &self.browser
    }

    /// The floti-desktop tools' relay, for the family that carries calls on
    /// it.
    pub fn desktop(&self) -> &Arc<DesktopRelay> {
        &self.desktop
    }

    /// History, for the tools that look in it and name a session of it.
    pub fn past(&self) -> &HistoryHandle {
        &self.past
    }

    /// Pi's own configuration, for the tool that changes it.
    pub fn pi(&self) -> &PiSetupHandle {
        &self.pi
    }

    /// The projects and workspaces, for the tool that lists them.
    pub fn projects(&self) -> &ProjectsHandle {
        &self.projects
    }

    /// The saved profiles, for the tool that lists and saves them.
    pub fn profiles(&self) -> &ProfilesHandle {
        &self.profiles
    }

    /// Making a workspace, for the tool that does.
    pub fn workspaces(&self) -> &WorkspacesHandle {
        &self.workspaces
    }

    /// The folders the host knows, for what checks a path is under one.
    pub fn roots(&self) -> &Arc<KnownRoots> {
        &self.roots
    }

    /// Which files are opened to show.
    pub fn reading(&self) -> &Arc<Readable> {
        &self.reading
    }

    /// The plugins' tool servers, for the families the host answers
    /// itself.
    pub fn host_plugin_tools(&self) -> &Arc<HostPluginTools> {
        &self.host_plugin_tools
    }

    /// The host's updates, for the background check to tell and answer,
    /// and for a desktop refused as older to have its app updated.
    pub fn updates(&self) -> &Updates {
        &self.updates
    }

    /// How the host is reached from anywhere, for it to be closed as the host
    /// stops.
    pub fn route(&self) -> &Route {
        &self.route
    }

    /// The phones added by a code, for the host's own door.
    pub fn phones(&self) -> &Phones {
        &self.phones
    }

    /// What the host shares of its sessions' servers, for the tool that says
    /// an address and for it to be ended as the host stops.
    pub fn shares(&self) -> &Shares {
        &self.shares
    }

    /// The artifacts the host keeps, for the tools agents reach them with.
    pub fn artifacts(&self) -> &Arc<ArtifactBook> {
        &self.artifacts
    }

    /// The processes-and-ports pass, for what inside the host asks for it.
    pub fn resources(&self) -> &ResourcesHandle {
        &self.resources
    }

    /// Registers every feature's request handlers for `caller`.
    pub fn requests<'a>(&'a self, caller: Caller, router: &mut Router<'a>) {
        for feature in &self.features {
            feature.requests(caller, router);
        }
    }

    /// Tells every feature `client`'s subscriptions are now `channels`.
    pub fn subscriptions_changed(&self, client: ClientId, channels: &ClientChannels<'_>) {
        for feature in &self.features {
            feature.subscriptions_changed(client, channels);
        }
    }

    /// Tells every feature `client`'s connection has ended.
    pub fn client_left(&self, client: ClientId) {
        for feature in &self.features {
            feature.client_left(client);
        }
    }

    /// Every feature's terminal streams.
    pub fn streams(&self) -> Streams<'_> {
        let mut streams = Streams::new();
        for feature in &self.features {
            feature.streams(&mut streams);
        }
        streams
    }

    /// The event and stream channels the features serve. Request channels
    /// are the router's to say.
    pub fn served_events_and_streams(&self) -> BTreeSet<&'static str> {
        let mut served = self.events.served();
        served.extend(self.streams().served());
        served
    }
}

#[cfg(test)]
mod viewer_tests {
    use super::*;

    #[test]
    fn only_a_client_that_agreed_a_version_with_following_follows_a_terminal() {
        let follow = Some(TerminalFollow::default());
        let at = |minor| Viewer {
            client: ClientId(1),
            phone: true,
            protocol: ProtocolVersion::new(4, minor),
        };
        assert_eq!(at(22).following(follow.clone()), None);
        assert_eq!(at(23).following(follow.clone()), follow);
        assert_eq!(at(23).following(None), None);
    }
}
