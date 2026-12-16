//! Plugin secrets: `secrets:list`, `save` and `remove`, and
//! `secrets:changed`, over the [`SecretStore`].
//!
//! `secrets:changed` carries the whole list, with no values: a subscription
//! starts with it, and every save and every removal that took something
//! sends it again to every subscriber, before the client that asked is
//! answered with the same list. A change also tells each plugin that
//! declares secrets where its keys stand, and sends the plugin list again,
//! since it shows them.

use std::sync::Arc;

use floti_protocol::channel::Router;
use floti_protocol::channels::plugins::{SecretsChanged, SecretsList, SecretsRemove, SecretsSave};

use super::super::blocking::{BlockingRoutes, Ordered};
use crate::plugins::Registry;
use crate::plugins::secrets::{SecretStore, seal};
use crate::server::features::FeatureContext;

pub(super) struct Secrets {
    store: Arc<SecretStore>,
}

impl Secrets {
    /// The store over the host's `floti.db`, sealing with this OS's store
    /// for the user, with `secrets:changed` served from it. Reads no key:
    /// the seal reads its key the first time a value is sealed or unsealed,
    /// so a keychain that never answers holds up no part of the host's
    /// start, and the list is sent again when that read ends.
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        let events = Arc::clone(&context.events);
        let store = Arc::new(SecretStore::new(
            context.hosted.ledger().shared_store(),
            seal::for_host(&context.workspace.run, &context.workspace.folders.data),
            Box::new(move |state| {
                // A list nobody could be sent is not a reason to fail the
                // change that made it: the next one carries it.
                let _ = events.set_state::<SecretsChanged, _>(state);
            }),
        ));
        store.watch_seal();
        let state = store
            .snapshot()
            .map_err(|why| crate::Error::io("read the secrets", std::io::Error::other(why)))?;
        context.events.serve_state::<SecretsChanged, _>(&state)?;
        Ok(Self { store })
    }

    pub fn store(&self) -> Arc<SecretStore> {
        Arc::clone(&self.store)
    }

    /// Registers the secrets' channels: a save or a removal in `changes`,
    /// the plugins' queue, since each tells the registry.
    pub fn requests<'a>(
        &'a self,
        registry: &'a Registry,
        changes: &'a Ordered,
        router: &mut Router<'a>,
    ) {
        let store = || Arc::clone(&self.store);
        router
            .handle_blocking::<SecretsList, _>(move |()| {
                let store = store();
                move || store.snapshot()
            })
            .handle_ordered::<SecretsSave, _>(changes, move |input| {
                let (store, registry) = (store(), registry.clone());
                move || {
                    let state = store.save(&input)?;
                    registry.secrets_changed();
                    Ok(state)
                }
            })
            .handle_ordered::<SecretsRemove, _>(changes, move |request| {
                let (store, registry) = (store(), registry.clone());
                move || {
                    let (state, removed) = store.remove(&request.key)?;
                    if removed {
                        registry.secrets_changed();
                    }
                    Ok(state)
                }
            });
    }
}
