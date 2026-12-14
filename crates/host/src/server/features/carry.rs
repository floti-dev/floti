//! A client's own data, carried into the host once: `carry:status`,
//! `carry:missing`, `carry:names`, `carry:usage`, `carry:conversations` and
//! `carry:finish`.
//!
//! Each batch is merged ([`crate::carry`]) in one transaction over the shared
//! store, held only for that batch, so History, the session list and every
//! other request are answered between batches. A batch that changed what
//! History or the archive read tells their subscribers. The host's
//! log says how many rows each batch merged, never what they hold.

use std::sync::{Arc, MutexGuard};

use floti_protocol::channel::Router;
use floti_protocol::channels::carry::{
    CarryConversations, CarryFinish, CarryMerged, CarryMissing, CarryNames, CarrySessionIds,
    CarryStatusRead, CarryUsage,
};

use super::blocking::{BlockingRoutes, Ordered};
use super::history::HistoryHandle;
use super::{Caller, Feature, FeatureContext};
use crate::carry;
use crate::history::archive;
use crate::server::hosted::Hosted;
use crate::store::Store;

pub(crate) struct Carry {
    state: Arc<CarryState>,
    /// Every batch merged and the finish, in the order they were routed.
    changes: Ordered,
}

/// What every carry request reads and merges into, off the connection's
/// task.
struct CarryState {
    hosted: Arc<Hosted>,
    history: HistoryHandle,
}

impl Carry {
    pub fn new(context: &FeatureContext, history: HistoryHandle) -> Self {
        Self {
            state: Arc::new(CarryState {
                hosted: Arc::clone(&context.hosted),
                history,
            }),
            changes: Ordered::default(),
        }
    }
}

impl CarryState {
    fn store(&self) -> MutexGuard<'_, Store> {
        self.hosted.ledger().store()
    }

    /// Tells History's and the archive's subscribers what a batch changed.
    fn stored_changed(&self, names: bool) {
        if let Err(err) = self.history.stored_changed(names) {
            log_line!("floti host: {err}");
        }
    }
}

fn said(merged: CarryMerged, what: &str) {
    log_line!(
        "floti host: copied {} {what} from the desktop, kept {} already here",
        merged.added,
        merged.kept
    );
}

impl Feature for Carry {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let state = || Arc::clone(&self.state);
        let changes = &self.changes;
        router
            .handle_blocking::<CarryStatusRead, _>(move |()| {
                let carry = state();
                move || carry::status(carry.store().connection()).map_err(|err| err.to_string())
            })
            .handle_blocking::<CarryMissing, _>(move |request| {
                let carry = state();
                move || {
                    carry::missing(carry.store().connection(), &request.session_ids)
                        .map(|session_ids| CarrySessionIds { session_ids })
                        .map_err(|err| err.to_string())
                }
            })
            .handle_ordered::<CarryNames, _>(changes, move |request| {
                let carry = state();
                move || {
                    let merged = carry::merge_names(carry.store().connection(), &request.names)
                        .map_err(|err| err.to_string())?;
                    said(merged, "session names");
                    if merged.added > 0 {
                        carry.stored_changed(true);
                    }
                    Ok(merged)
                }
            })
            .handle_ordered::<CarryUsage, _>(changes, move |request| {
                let carry = state();
                move || {
                    let merged = carry::merge_usage(carry.store().connection(), &request.rows)
                        .map_err(|err| err.to_string())?;
                    said(merged, "usage rows");
                    Ok(merged)
                }
            })
            .handle_ordered::<CarryConversations, _>(changes, move |request| {
                let carry = state();
                move || {
                    // Compressed before the store is taken.
                    let parts = carry::encode(&request.parts);
                    let merged = {
                        let store = carry.store();
                        let conn = store.connection();
                        archive::ceiling(conn)
                            .and_then(|ceiling| carry::merge_conversations(conn, &parts, ceiling))
                            .map_err(|err| err.to_string())?
                    };
                    log_line!(
                        "floti host: copied {} archived conversations ({} messages) from the desktop, kept {} parts already here, dropped {} to stay under the archive's limit",
                        merged.added, merged.messages, merged.kept, merged.evicted
                    );
                    if merged.added > 0 || merged.messages > 0 || merged.evicted > 0 {
                        carry.stored_changed(false);
                    }
                    Ok(merged)
                }
            })
            .handle_ordered::<CarryFinish, _>(changes, move |()| {
                let carry = state();
                move || {
                    let status = carry::finish(carry.store().connection())
                        .map_err(|err| err.to_string())?;
                    log_line!("floti host: copying the desktop's data finished");
                    Ok(status)
                }
            });
    }
}
