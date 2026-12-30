//! The panels of each session and group (`panels:*`) and the groups
//! (`groups:*`), kept so that every device shows the same ones and a session has
//! its own again after a crash or a resume.
//!
//! `panels:list` and `groups:list` each carry their whole state: a
//! subscription starts with it, and whatever changes it, a request from any
//! client, a session starting or ending or a terminal ending, sends it again.
//! What changes nothing, a refused request among it, sends nothing.
//!
//! What a session has of itself (the sessions and commands it started, its
//! artifacts) is in the lists of those and not kept here. Nor is where a
//! panel stands, which is each device's own.

mod book;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use floti_protocol::channel::Router;
use floti_protocol::channels::panels::{
    GroupsAdd, GroupsList, GroupsOrder, GroupsRemove, GroupsRename, KeptGroups, KeptPanels,
    PanelsAdd, PanelsKeep, PanelsList, PanelsOrder, PanelsRemove,
};
use rusqlite::Connection;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::watch;

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::Result;
use crate::server::events::Events;
use crate::server::hosted::Hosted;
use crate::session::TerminalExit;
use book::TerminalName;

pub(crate) struct Panels {
    kept: Arc<Kept>,
    /// Every change to the panels and groups, in the order it was routed.
    changes: Ordered,
}

struct Kept {
    hosted: Arc<Hosted>,
    events: Arc<Events>,
    /// What clients were last told, held while they are told of a change so
    /// that no older state follows a newer one.
    told: Mutex<(KeptPanels, KeptGroups)>,
}

impl Panels {
    pub fn new(context: &FeatureContext) -> Result<Self> {
        let hosted = Arc::clone(&context.hosted);
        let events = Arc::clone(&context.events);
        // Heard of from here on, so nothing that changes meanwhile is missed.
        let sessions = hosted.ledger().changes();
        let terminals = hosted.terminals().exits();
        let told = {
            let mut store = hosted.ledger().store();
            let conn = store.connection_mut();
            book::end_terminals(conn, &running_terminals(&hosted))?;
            (book::panels(conn)?, book::groups(conn)?)
        };
        events.serve_state::<PanelsList, _>(&told.0)?;
        events.serve_state::<GroupsList, _>(&told.1)?;
        let kept = Arc::new(Kept {
            hosted,
            events,
            told: Mutex::new(told),
        });
        tokio::spawn(follow(Arc::downgrade(&kept), sessions, terminals));
        Ok(Self {
            kept,
            changes: Ordered::default(),
        })
    }
}

/// The panels as they are kept now.
pub(super) fn kept(hosted: &Hosted) -> Result<KeptPanels> {
    book::panels(hosted.ledger().store().connection())
}

/// Tells clients as sessions start and end, and takes the panels of a terminal
/// away when it ends, until the host goes.
async fn follow(
    kept: Weak<Kept>,
    mut sessions: watch::Receiver<()>,
    mut terminals: broadcast::Receiver<TerminalExit>,
) {
    loop {
        let (heard, terminal) = tokio::select! {
            heard = sessions.changed() => (heard.is_ok(), false),
            // What was missed is in what runs now.
            exit = terminals.recv() => (!matches!(exit, Err(RecvError::Closed)), true),
        };
        let Some(kept) = kept.upgrade().filter(|_| heard) else {
            return;
        };
        let settled = tokio::task::spawn_blocking(move || kept.settle(terminal)).await;
        if let Ok(Err(why)) = settled {
            log_line!("floti host: its panels could not be told: {why}");
        }
    }
}

impl Kept {
    /// Brings the lists up to date with what runs, once a session has started
    /// or ended or a terminal has ended (`terminal`).
    fn settle(&self, terminal: bool) -> Result<()> {
        // A host that is stopping lets go of terminals that its keeper runs on
        // for the next host.
        if self.hosted.ledger().is_frozen() {
            return Ok(());
        }
        if terminal {
            // Asked with the store held, as for a panel that is added: one
            // added for a terminal that has just opened is not taken away.
            let mut store = self.hosted.ledger().store();
            let running = running_terminals(&self.hosted);
            book::end_terminals(store.connection_mut(), &running)?;
        }
        self.tell()
    }

    /// Makes a change and tells every client of it.
    fn change<T>(
        &self,
        change: impl FnOnce(&mut Connection) -> Result<T>,
    ) -> std::result::Result<T, String> {
        let changed =
            change(self.hosted.ledger().store().connection_mut()).map_err(|err| err.to_string())?;
        self.tell().map_err(|err| err.to_string())?;
        Ok(changed)
    }

    /// Sends the lists that are not as clients were last told.
    fn tell(&self) -> Result<()> {
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        let (panels, groups) = {
            let store = self.hosted.ledger().store();
            let conn = store.connection();
            (book::panels(conn)?, book::groups(conn)?)
        };
        // A group comes before the panels in it.
        if groups != told.1 {
            self.events.set_state::<GroupsList, _>(&groups)?;
            told.1 = groups;
        }
        if panels != told.0 {
            self.events.set_state::<PanelsList, _>(&panels)?;
            told.0 = panels;
        }
        Ok(())
    }
}

/// The plain terminals that run, but for one whose start is not known: its
/// number alone does not name it.
fn running_terminals(hosted: &Hosted) -> BTreeSet<TerminalName> {
    hosted
        .terminals()
        .describe()
        .into_iter()
        .filter_map(|about| Some((about.terminal.id, about.terminal.started_at_ms?)))
        .collect()
}

impl Feature for Panels {
    fn requests<'a>(&'a self, _: Caller, router: &mut Router<'a>) {
        let kept = || Arc::clone(&self.kept);
        let changes = &self.changes;
        router
            .handle_ordered::<PanelsAdd, _>(changes, move |request| {
                let kept = kept();
                move || {
                    // Asked with the store held: one that ends after this
                    // finds the panel there, and takes it away.
                    kept.change(|conn| book::add(conn, &request, &running_terminals(&kept.hosted)))
                }
            })
            .handle_ordered::<PanelsKeep, _>(changes, move |request| {
                let kept = kept();
                move || kept.change(|conn| book::keep(conn, request.panel))
            })
            .handle_ordered::<PanelsRemove, _>(changes, move |request| {
                let kept = kept();
                move || kept.change(|conn| book::remove(conn, request.panel))
            })
            .handle_ordered::<PanelsOrder, _>(changes, move |request| {
                let kept = kept();
                move || kept.change(|conn| book::order(conn, &request.owner, &request.panels))
            })
            .handle_ordered::<GroupsAdd, _>(changes, move |request| {
                let kept = kept();
                move || kept.change(|conn| book::add_group(conn, &request))
            })
            .handle_ordered::<GroupsRename, _>(changes, move |request| {
                let kept = kept();
                move || kept.change(|conn| book::rename_group(conn, &request.group, &request.name))
            })
            .handle_ordered::<GroupsRemove, _>(changes, move |request| {
                let kept = kept();
                move || kept.change(|conn| book::remove_group(conn, &request.group))
            })
            .handle_ordered::<GroupsOrder, _>(changes, move |request| {
                let kept = kept();
                move || kept.change(|conn| book::order_groups(conn, &request.groups))
            });
    }
}
