//! The Files view: `files:dir`, `files:status`, `files:read`, `files:list`,
//! `files:watch` and `files:changed`.
//!
//! Every request names a root the host knows, and a root it does not is
//! refused with a sentence naming it before anything under it is listed or
//! read. `files:watch` replaces the calling client's whole set of watched
//! roots each time, skipping any the host does not know. `files:changed` is
//! served one client at a time: a change under a watched root goes only to
//! the client watching it, and a client whose connection ends leaves no
//! watch behind.
//!
//! git runs as a program for status, changed lines and listings, off the
//! connection's task, so nothing else the connection carries waits on it.
//! Setting a client's watches reads the store and the disk, so it runs there
//! too, in the order the client asked, and its leaving comes after them.

use std::sync::Arc;

use floti_protocol::channel::Router;
use floti_protocol::channels::workspace::{
    FilesChanged, ListFiles, ReadFile, ReadFilesDir, ReadFilesStatus, WatchFiles,
};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::session::ClientId;
use crate::workspace::files::FilesService;

pub(crate) struct Files {
    service: Arc<FilesService>,
    /// Each client's watches, set and forgotten in the order it asked.
    watches: Ordered,
}

impl Files {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        context.events.serve_per_client::<FilesChanged>();
        let events = Arc::clone(&context.events);
        let service = FilesService::new(
            Arc::clone(&context.workspace.roots),
            Arc::clone(&context.workspace.agent_config),
            move |client, change| {
                if let Err(err) = events.emit_to::<FilesChanged>(client, change) {
                    log_line!("floti host: {err}");
                }
            },
        );
        Ok(Self {
            service: Arc::new(service),
            watches: Ordered::default(),
        })
    }
}

impl Feature for Files {
    fn requests<'a>(&'a self, Caller { client, .. }: Caller, router: &mut Router<'a>) {
        let service = &self.service;
        let files = || Arc::clone(service);
        router
            .handle_blocking::<ReadFilesDir, _>(move |request| {
                let service = files();
                move || service.dir(&request.root, &request.rel_path)
            })
            .handle_blocking::<ReadFilesStatus, _>(move |request| {
                let service = files();
                move || service.status(&request.root)
            })
            .handle_blocking::<ReadFile, _>(move |request| {
                let service = files();
                move || service.read(&request.root, &request.path)
            })
            .handle_blocking::<ListFiles, _>(move |request| {
                let service = files();
                move || service.list(&request.root)
            })
            .handle_ordered::<WatchFiles, _>(&self.watches, move |request| {
                let service = files();
                move || {
                    service.watch(client, &request.roots);
                    Ok(())
                }
            });
    }

    /// Forgotten after any watch it asked for, so none outlives it.
    fn client_left(&self, client: ClientId) {
        let service = Arc::clone(&self.service);
        self.watches.spawn(move || service.forget(client));
    }
}
