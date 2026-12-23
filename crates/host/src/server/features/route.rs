//! `route:state` and `route:newAddress`: how the host is reached from
//! anywhere, told to its clients.
//!
//! The work is [`Route`]'s. This follows the settings with it, and holds the
//! host running while it is on ([`Hosted::hold_reachable`]).
//!
//! [`Hosted::hold_reachable`]: crate::server::hosted::Hosted::hold_reachable

use std::path::Path;
use std::sync::Arc;

use floti_protocol::channel::Router;
use floti_protocol::channels::route::{RouteNewAddress, RouteState, RouteStateChanged};

use super::blocking::BlockingRoutes;
use super::{Caller, Feature, FeatureContext};
use crate::route::{ROUTE_KEY_FILE, Route};

/// Serves `route:state`, does as the settings say, and follows every change to
/// them. Settings that cannot be read count as off.
pub(super) fn serve(context: &FeatureContext, data: &Path) -> crate::Result<Route> {
    let events = Arc::clone(&context.events);
    events.serve_state::<RouteStateChanged, _>(&RouteState::default())?;
    let route = Route::new(
        data.join(ROUTE_KEY_FILE),
        Box::new(move |state| {
            if let Err(err) = events.set_state::<RouteStateChanged, _>(state) {
                log_line!("floti host: how it is reached from anywhere could not be told: {err}");
            }
        }),
    );
    let settings = &context.workspace.settings;
    let hosted = Arc::downgrade(&context.hosted);
    let following = route.clone();
    let follow = move |settings: &floti_protocol::channels::workspace::HostSettings| {
        following.follow(settings);
        if let Some(hosted) = hosted.upgrade() {
            hosted.hold_reachable(settings.reach_anywhere);
        }
    };
    if let Ok(now) = settings.read() {
        follow(&now);
    }
    settings.on_change(follow);
    Ok(route)
}

impl Feature for Route {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        router.handle_blocking::<RouteNewAddress, _>(|()| {
            let route = self.clone();
            move || route.new_address().map_err(|err| err.to_string())
        });
    }
}
