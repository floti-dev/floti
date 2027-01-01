//! The guard on how the host serves its requests: only an answer from memory
//! is worked out on a connection's task. Every other request is served off
//! it ([`super::blocking`]), so a slow disk, process or store holds up
//! nothing else the connection carries: not the keys typed into a session,
//! not its output.
//!
//! [`FROM_MEMORY`] lists every channel served inline, each with why it may
//! be. A channel served inline that is not on it fails the test, by name: a
//! new handler either moves off the connection's task or says here why it
//! answers from memory. Both routers a connection may be served by are
//! held to it: a client's, and the host's own shell's.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use floti_protocol::CapabilitySet;
use floti_protocol::channel::Served;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::workspace::AppMode;

use super::{Caller, Features};
use crate::agent::AgentBackend;
use crate::server::HostRun;
use crate::server::connection::{ShellControl, router, shell_router};
use crate::server::hosted::Hosted;
use crate::server::stopper::Stopper;
use crate::session::ClientId;
use crate::store::Store;
use crate::testkit::{FakeAgent, TestDirs};

/// Every channel served on a connection's task, and why it answers from
/// memory.
const FROM_MEMORY: &[(&str, &str)] = &[
    (
        "session:resize",
        "sets the size kept in memory and on the terminal, in order with the keys typed on the same connection, which are written on its task too",
    ),
    (
        "session:takeSize",
        "sets the size kept in memory and on the terminal, in order with the keys typed on the same connection and before the connection's own end, which gives it back",
    ),
    (
        "session:giveSize",
        "sets the size kept in memory and on the terminal, in order with the takes asked before it on the same connection",
    ),
    ("session:size", "the running session's size, kept in memory"),
    (
        "session:lastLines",
        "what an ended command last printed, kept in memory",
    ),
    (
        "session:focus",
        "what a client has on screen, kept in memory",
    ),
    (
        "pterm:resize",
        "sets the size kept in memory and on the terminal, in order with the keys typed on the same connection, which are written on its task too",
    ),
    (
        "pterm:takeSize",
        "sets the size kept in memory and on the terminal, in order with the keys typed on the same connection and before the connection's own end, which gives it back",
    ),
    (
        "pterm:giveSize",
        "sets the size kept in memory and on the terminal, in order with the takes asked before it on the same connection",
    ),
    (
        "sessions:watch",
        "notes the client in memory; the pass it asks for reads off the connection's task",
    ),
    (
        "history:summary",
        "the last index's summary, kept in memory",
    ),
    (
        "timings:add",
        "hands the timings over to be written off the connection's task, which nobody waits for",
    ),
    ("usage:read", "answers an empty list, reading nothing"),
    ("plugins:cancel", "cancels a call held in memory"),
    ("plugins:answer", "settles a secret dialog held in memory"),
    (
        "agentBrowser:answer",
        "settles a browser tool call held in memory",
    ),
    (
        "agentDesktop:answer",
        "settles a desktop tool call held in memory",
    ),
    ("agentPlugin:offer", "answers nothing, changing nothing"),
    ("agentPlugin:answer", "answers nothing, changing nothing"),
    (
        "devices:disconnect",
        "closes the device's connections held in memory",
    ),
    (
        "host:stop",
        "records the stop asked for, which the connection carries out after it answers",
    ),
    ("host:ping", "answers nothing, reading nothing"),
    ("phones:codeEnd", "ends a code held in memory"),
];

#[tokio::test(flavor = "multi_thread")]
async fn only_answers_from_memory_are_served_on_a_connections_task() {
    let dirs = TestDirs::new();
    let backends: Vec<Arc<dyn AgentBackend>> = vec![Arc::new(
        FakeAgent::new("fake agent", &dirs).backend(Vec::<String>::new()),
    )];
    let store = Arc::new(Mutex::new(Store::open(&dirs.data).unwrap()));
    let hosted =
        Arc::new(Hosted::new(store, dirs.data.clone(), backends, Vec::new(), None).unwrap());
    let features = Features::new(
        hosted,
        dirs.folders(),
        HostRun {
            mode: AppMode::Dev,
            home: Some(dirs.home.clone()),
            node: None,
            desktop: false,
            keeper: None,
            wsl: None,
            config_read_only: false,
            updates: None,
            tailscale: Default::default(),
            speech: Default::default(),
            local_models: Default::default(),
        },
    )
    .unwrap();
    let mut stop: Option<HostStopReason> = None;
    let router = router(
        &features,
        CapabilitySet::default(),
        Caller::new(ClientId(1)),
        &mut stop,
    );

    let (stopper, _stop_asked) = Stopper::new();
    let control = ShellControl {
        sessions: Arc::new(|| Ok(Vec::new())),
        stopper: &stopper,
    };
    let mut shell_stop: Option<HostStopReason> = None;
    let shell = shell_router(CapabilitySet::default(), &control, &mut shell_stop);

    let listed: BTreeMap<&str, &str> = FROM_MEMORY.iter().copied().collect();
    let unlisted: Vec<&str> = {
        let mut inline: Vec<&str> = router
            .inline()
            .chain(shell.inline())
            .filter(|channel| !listed.contains_key(channel))
            .collect();
        inline.sort_unstable();
        inline.dedup();
        inline
    };
    assert!(
        unlisted.is_empty(),
        "served on the connection's task, but not listed as answering from memory: {unlisted:?}. \
         Serve each with handle_blocking, handle_ordered or handle_keyed, or add it to FROM_MEMORY with why it may stay."
    );
    // A channel listed that is no longer served inline leaves the list.
    let stale: Vec<&str> = listed
        .keys()
        .copied()
        .filter(|channel| router.served(channel) != Some(Served::Inline))
        .collect();
    assert!(
        stale.is_empty(),
        "listed as answering from memory, but not served inline: {stale:?}"
    );
    drop(shell);
    drop(router);
    drop(features);
}
