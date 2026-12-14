//! Saved profiles: `profile:*` but `profile:launch`, which the sessions
//! feature serves, and `profiles:changed`.
//!
//! `profiles:changed` carries the whole list: a subscription starts with it,
//! and every write that changed something (a save, a delete that removed a
//! profile, a pin, an import that added one), from whichever client, sends
//! it again to every subscriber. A refused write changes nothing and sends
//! nothing.
//!
//! The dialogs stay in the client: `profile:export` answers the document for
//! the client to save, `profile:import` is given the document its open
//! dialog read, and the client asks before it sends `profile:delete`.

use std::path::PathBuf;
use std::sync::Arc;

use floti_protocol::channel::Router;
use floti_protocol::channels::sessions::{
    ProfileDelete, ProfileDeleted, ProfileExport, ProfileImport, ProfileList, ProfilePin,
    ProfileSave, ProfilesChanged,
};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::server::events::Events;
use crate::server::hosted::Hosted;
use crate::workspace::profiles::{self, store};

pub(crate) struct Profiles {
    state: Arc<ProfilesState>,
    /// Every save, delete, pin and import, in the order it was routed.
    changes: Ordered,
}

/// What every profiles request reads and writes, off the connection's task.
struct ProfilesState {
    hosted: Arc<Hosted>,
    events: Arc<Events>,
    home: Option<PathBuf>,
}

impl Profiles {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        let state = ProfilesState {
            hosted: Arc::clone(&context.hosted),
            events: Arc::clone(&context.events),
            home: context.workspace.run.home.clone(),
        };
        let listed = store::list(state.hosted.ledger().store().connection())?;
        state.events.serve_state::<ProfilesChanged, _>(&listed)?;
        Ok(Self {
            state: Arc::new(state),
            changes: Ordered::default(),
        })
    }
}

impl ProfilesState {
    /// Sends every subscriber the whole list as it is now.
    fn changed(&self) -> Result<(), String> {
        let listed = store::list(self.hosted.ledger().store().connection()).map_err(text)?;
        self.events
            .set_state::<ProfilesChanged, _>(&listed)
            .map_err(text)
    }
}

impl Feature for Profiles {
    fn requests<'a>(&'a self, _: Caller, router: &mut Router<'a>) {
        let state = || Arc::clone(&self.state);
        let changes = &self.changes;
        router
            .handle_blocking::<ProfileList, _>(move |()| {
                let state = state();
                move || store::list(state.hosted.ledger().store().connection()).map_err(text)
            })
            .handle_ordered::<ProfileSave, _>(changes, move |request| {
                let state = state();
                move || {
                    let saved = {
                        let held = state.hosted.ledger().store();
                        let conn = held.connection();
                        profiles::save(conn, &request).map_err(text)?
                    };
                    if saved.profile.is_some() {
                        state.changed()?;
                    }
                    Ok(saved)
                }
            })
            .handle_ordered::<ProfileDelete, _>(changes, move |profile| {
                let state = state();
                move || {
                    let deleted =
                        store::delete(state.hosted.ledger().store().connection(), profile.id)
                            .map_err(text)?;
                    if deleted {
                        state.changed()?;
                    }
                    Ok(ProfileDeleted { deleted })
                }
            })
            .handle_ordered::<ProfilePin, _>(changes, move |request| {
                let state = state();
                move || {
                    store::set_pinned(state.hosted.ledger().store().connection_mut(), &request.ids)
                        .map_err(text)?;
                    state.changed()?;
                    store::list(state.hosted.ledger().store().connection()).map_err(text)
                }
            })
            .handle_blocking::<ProfileExport, _>(move |profile| {
                let state = state();
                move || {
                    profiles::export(
                        state.hosted.ledger().store().connection(),
                        profile.id,
                        state.home.as_deref(),
                    )
                    .map_err(text)?
                }
            })
            .handle_ordered::<ProfileImport, _>(changes, move |document| {
                let state = state();
                move || {
                    let imported = profiles::import(
                        state.hosted.ledger().store().connection(),
                        &document,
                        state.home.as_deref(),
                    )
                    .map_err(text)?;
                    if imported.profile.is_some() {
                        state.changed()?;
                    }
                    Ok(imported)
                }
            });
    }
}

fn text(err: crate::Error) -> String {
    err.to_string()
}

#[cfg(test)]
mod tests;
