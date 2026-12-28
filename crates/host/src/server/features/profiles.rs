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
use std::sync::{Arc, Mutex, PoisonError, Weak};

use floti_protocol::channel::Router;
use floti_protocol::channels::sessions::{
    Profile, ProfileDelete, ProfileDeleted, ProfileDraft, ProfileExport, ProfileImport,
    ProfileList, ProfilePin, ProfileRestore, ProfileSave, ProfilesChanged, SaveProfileRequest,
    SaveProfileResult,
};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::server::events::Events;
use crate::server::hosted::Hosted;
use crate::workspace::profiles::{self, profile_draft, store};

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
    /// Held over an agent's change and the telling of it.
    agents: Mutex<()>,
}

/// The profiles, for the tool that lists and saves them. Holds the feature
/// weakly. Every call is blocking.
#[derive(Clone)]
pub(crate) struct ProfilesHandle(Weak<ProfilesState>);

impl ProfilesHandle {
    fn state(&self) -> Result<Arc<ProfilesState>, String> {
        self.0
            .upgrade()
            .ok_or_else(|| "The host is stopping.".to_owned())
    }

    pub fn list(&self) -> Result<Vec<Profile>, String> {
        self.state()?.list()
    }

    /// Saves the draft `judge` makes of the profile called `name`, or of none,
    /// as the user's own Save does, and answers what is there now and what was.
    /// `seen` is told of it, and where that fails it is as it was.
    pub fn save(
        &self,
        name: &str,
        judge: impl FnOnce(Option<&Profile>) -> Result<ProfileDraft, String>,
        seen: impl FnOnce(&Profile, Option<&Profile>) -> Result<(), String>,
    ) -> Result<(Profile, Option<Profile>), String> {
        let state = self.state()?;
        let _turn = state.agents.lock().unwrap_or_else(PoisonError::into_inner);
        let before = state.named(name)?;
        let draft = judge(before.as_ref())?;
        let id = before.as_ref().map(|before| before.id);
        let saved = state.save(&SaveProfileRequest { id, draft })?;
        let profile = saved.profile.ok_or_else(|| saved.problems.join(" "))?;
        if let Err(why) = seen(&profile, before.as_ref()) {
            match &before {
                Some(before) => state.take_back(&profile, before)?,
                None => {
                    state.delete(profile.id)?;
                }
            }
            return Err(why);
        }
        Ok((profile, before))
    }

    /// Deletes the profile called `name`, once `may` lets it, as the user's own
    /// Delete does. `seen` is told of it, and where that fails it is back.
    pub fn delete(
        &self,
        name: &str,
        may: impl FnOnce(&Profile) -> Result<(), String>,
        seen: impl FnOnce(&Profile) -> Result<(), String>,
    ) -> Result<String, String> {
        let state = self.state()?;
        let _turn = state.agents.lock().unwrap_or_else(PoisonError::into_inner);
        let profile = state
            .named(name)?
            .ok_or_else(|| format!("There is no profile named {}.", name.trim()))?;
        may(&profile)?;
        state.delete(profile.id)?;
        if let Err(why) = seen(&profile) {
            let back = state.restore(&profile)?;
            return Err(match back.profile {
                Some(_) => why,
                None => back.problems.join(" "),
            });
        }
        Ok(profile.name)
    }
}

impl Profiles {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        let state = ProfilesState {
            hosted: Arc::clone(&context.hosted),
            events: Arc::clone(&context.events),
            home: context.workspace.run.home.clone(),
            agents: Mutex::new(()),
        };
        let listed = store::list(state.hosted.ledger().store().connection())?;
        state.events.serve_state::<ProfilesChanged, _>(&listed)?;
        Ok(Self {
            state: Arc::new(state),
            changes: Ordered::default(),
        })
    }

    /// The profiles, for what inside the host saves one.
    pub fn handle(&self) -> ProfilesHandle {
        ProfilesHandle(Arc::downgrade(&self.state))
    }
}

impl ProfilesState {
    fn list(&self) -> Result<Vec<Profile>, String> {
        store::list(self.hosted.ledger().store().connection()).map_err(text)
    }

    fn named(&self, name: &str) -> Result<Option<Profile>, String> {
        store::find_by_name(self.hosted.ledger().store().connection(), name).map_err(text)
    }

    fn save(&self, request: &SaveProfileRequest) -> Result<SaveProfileResult, String> {
        let saved =
            profiles::save(self.hosted.ledger().store().connection(), request).map_err(text)?;
        if saved.profile.is_some() {
            self.changed()?;
        }
        Ok(saved)
    }

    fn delete(&self, id: u64) -> Result<bool, String> {
        let deleted = store::delete(self.hosted.ledger().store().connection(), id).map_err(text)?;
        if deleted {
            self.changed()?;
        }
        Ok(deleted)
    }

    /// Puts back a deleted profile under its own id.
    fn restore(&self, profile: &Profile) -> Result<SaveProfileResult, String> {
        let back =
            profiles::restore(self.hosted.ledger().store().connection(), profile).map_err(text)?;
        if back.profile.is_some() {
            self.changed()?;
        }
        Ok(back)
    }

    /// Puts `saved` back to what it was `before`, but for its pin, which is
    /// only the user's. One the user saved since stays as they saved it.
    fn take_back(&self, saved: &Profile, before: &Profile) -> Result<(), String> {
        let now = store::read(self.hosted.ledger().store().connection(), saved.id).map_err(text)?;
        if let Some(now) = now.filter(|now| now.updated_at == saved.updated_at) {
            self.save(&SaveProfileRequest {
                id: Some(saved.id),
                draft: ProfileDraft {
                    pinned_order: now.pinned_order,
                    ..profile_draft(before)
                },
            })?;
        }
        Ok(())
    }

    /// Sends every subscriber the whole list as it is now.
    fn changed(&self) -> Result<(), String> {
        self.events
            .set_state::<ProfilesChanged, _>(&self.list()?)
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
                move || state.list()
            })
            .handle_ordered::<ProfileSave, _>(changes, move |request| {
                let state = state();
                move || state.save(&request)
            })
            .handle_ordered::<ProfileDelete, _>(changes, move |profile| {
                let state = state();
                move || {
                    let deleted = state.delete(profile.id)?;
                    Ok(ProfileDeleted { deleted })
                }
            })
            .handle_ordered::<ProfilePin, _>(changes, move |request| {
                let state = state();
                move || {
                    store::set_pinned(state.hosted.ledger().store().connection_mut(), &request.ids)
                        .map_err(text)?;
                    state.changed()?;
                    state.list()
                }
            })
            .handle_ordered::<ProfileRestore, _>(changes, move |profile| {
                let state = state();
                move || state.restore(&profile)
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
