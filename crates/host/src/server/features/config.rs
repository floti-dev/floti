//! What composition reads of an agent's config: `config:scopes`,
//! `config:tree` and `config:effective`.
//!
//! The reader reads through every backend whose config source says where
//! the agent keeps its config
//! ([`ConfigSource::agent_config`](crate::agent::ConfigSource::agent_config)):
//! each one's own config folder is a scope, a project is read in every
//! one's shape, and the effective view is the one a launch on the backend
//! the request names would be given. Every channel is served whether or not
//! such a backend exists; with none, each is answered with a sentence saying
//! so. None of them writes anything. Each reads the disk, so each runs off
//! the connection's task.

use std::sync::Arc;

use floti_protocol::channel::Router;
use floti_protocol::channels::workspace::{ListConfigScopes, ReadConfigTree, ReadEffectiveView};

use super::blocking::BlockingRoutes;
use super::{Caller, Feature, FeatureContext};
use crate::agent_config::{ConfigReader, NO_AGENT_CONFIG};

pub(crate) struct Config {
    reader: Option<Arc<ConfigReader>>,
}

impl Config {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        let reader = ConfigReader::of(
            context.hosted.backends(),
            context.hosted.ledger().shared_store(),
        )
        .map(Arc::new);
        Ok(Self { reader })
    }
}

/// The reader, or the sentence for a host whose backends keep no config.
fn reader(reader: Option<&Arc<ConfigReader>>) -> Result<&ConfigReader, String> {
    reader
        .map(Arc::as_ref)
        .ok_or_else(|| NO_AGENT_CONFIG.to_owned())
}

impl Feature for Config {
    fn requests<'a>(&'a self, _: Caller, router: &mut Router<'a>) {
        let shared = || self.reader.clone();
        router
            .handle_blocking::<ListConfigScopes, _>(move |()| {
                let held = shared();
                move || reader(held.as_ref())?.scopes()
            })
            .handle_blocking::<ReadConfigTree, _>(move |scope| {
                let held = shared();
                move || reader(held.as_ref())?.tree(&scope.scope_path)
            })
            .handle_blocking::<ReadEffectiveView, _>(move |request| {
                let held = shared();
                move || reader(held.as_ref())?.effective(&request)
            });
    }
}
