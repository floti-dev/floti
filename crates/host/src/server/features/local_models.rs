//! The language models on this computer (`localModels:*`), told to clients and
//! asked for by them. The work is [`LocalModels`]'s.
//!
//! The first look at the computer and its folders is made for the first
//! client that subscribes, so a host whose clients show no models reads no
//! disk for them.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use floti_protocol::channel::{EventChannel, Router};
use floti_protocol::channels::local_models::{
    LocalModelsDownload, LocalModelsLook, LocalModelsRemoveProgram, LocalModelsSetOptions,
    LocalModelsStatus, LocalModelsStopDownload, LocalModelsUnload,
};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, ClientChannels, Events, Feature, FeatureContext};
use crate::local_models::LocalModelsFrom;
use crate::local_models::service::{LocalModels, Works};
use crate::session::ClientId;

pub(crate) struct LocalModelsFeature {
    models: Arc<LocalModels>,
    /// What changes something, in the order it was asked for.
    changes: Ordered,
}

impl LocalModelsFeature {
    /// `home` is the user's, and `data` the host's data folder. `stirred` is
    /// called when what a session waits for of a model may have changed.
    pub fn new(
        context: &FeatureContext,
        from: LocalModelsFrom,
        home: Option<PathBuf>,
        data: &Path,
        stirred: Box<dyn Fn() + Send + Sync>,
    ) -> crate::Result<Self> {
        let settings = &context.workspace.settings;
        let events: Weak<Events> = Arc::downgrade(&context.events);
        let tell = Box::new(move |state: &_| {
            let Some(events) = events.upgrade() else {
                return;
            };
            if let Err(err) = events.set_state::<LocalModelsStatus, _>(state) {
                log_line!("floti host: how local models stand could not be told: {err}");
            }
        });
        let works = Works::of_the_host(stirred);
        let settings_now = settings.read()?;
        let models = LocalModels::new(from, home, data, settings_now, works, tell);
        let models = Arc::new(models);
        context
            .events
            .serve_state::<LocalModelsStatus, _>(&models.state())?;
        let follows = Arc::downgrade(&models);
        settings.on_change(move |settings| {
            if let Some(models) = follows.upgrade() {
                models.follow(settings);
            }
        });
        Ok(Self {
            models,
            changes: Ordered::default(),
        })
    }
}

impl LocalModelsFeature {
    /// The models themselves, for the sessions that run on them.
    pub fn models(&self) -> &Arc<LocalModels> {
        &self.models
    }
}

impl Feature for LocalModelsFeature {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let models = || Arc::clone(&self.models);
        router
            .handle_blocking::<LocalModelsLook, _>(move |()| {
                let models = models();
                move || {
                    models.look();
                    Ok(())
                }
            })
            .handle_ordered::<LocalModelsDownload, _>(&self.changes, move |()| {
                let models = models();
                move || models.download()
            })
            .handle_ordered::<LocalModelsStopDownload, _>(&self.changes, move |()| {
                let models = models();
                move || models.stop_download()
            })
            .handle_ordered::<LocalModelsRemoveProgram, _>(&self.changes, move |()| {
                let models = models();
                move || models.remove_program()
            })
            .handle_ordered::<LocalModelsUnload, _>(&self.changes, move |request| {
                let models = models();
                move || models.unload(&request.id)
            })
            .handle_ordered::<LocalModelsSetOptions, _>(&self.changes, move |request| {
                let models = models();
                move || models.set_options(&request.id, request.options)
            });
    }

    fn subscriptions_changed(&self, _client: ClientId, channels: &ClientChannels<'_>) {
        if !channels
            .subscriptions_to(LocalModelsStatus::NAME)
            .is_empty()
        {
            self.models.look_once();
        }
    }
}
