//! `phones:code`, `phones:codeEnd`, `phones:state` and `phones:remove`: the
//! phones added by a code.
//!
//! The work is [`Phones`]'. This writes the code a client is shown, which
//! says how the host is reached from anywhere, and turns that on for it.

use std::path::Path;
use std::sync::Arc;

use floti_protocol::channel::Router;
use floti_protocol::channels::phones::{
    PhonesChanged, PhonesCode, PhonesCodeEnd, PhonesRemove, ShownCode,
};
use floti_protocol::channels::workspace::HostSettingsPatch;
use floti_protocol::noise::PublicKey;
use floti_protocol::phone_code::PhoneCode;
use jiff::Timestamp;

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::keys::load_or_create_key_pair;
use crate::phones::{Asked, PHONES_FILE, Phones};
use crate::qr;
use crate::route::Route;
use crate::server::HOST_KEY_FILE;
use crate::session::ClientId;
use crate::workspace::settings::SettingsService;

pub(super) struct PhonesFeature {
    shared: Arc<Shared>,
    /// The removals, in the order they were routed.
    changes: Ordered,
}

struct Shared {
    host: PublicKey,
    phones: Phones,
    route: Route,
    settings: Arc<SettingsService>,
}

impl PhonesFeature {
    /// Serves `phones:state` from the list kept in `data`. `gone` is called
    /// with each phone that is removed.
    pub fn new(
        context: &FeatureContext,
        data: &Path,
        route: Route,
        gone: impl Fn(PublicKey) + Send + Sync + 'static,
    ) -> crate::Result<Self> {
        let events = Arc::clone(&context.events);
        events.serve_state::<PhonesChanged, _>(&Vec::new())?;
        let host = load_or_create_key_pair(&data.join(HOST_KEY_FILE))?.public();
        let phones = Phones::load(
            data.join(PHONES_FILE),
            host,
            Box::new(move |list| {
                if let Err(err) = events.set_state::<PhonesChanged, _>(list) {
                    log_line!("floti host: the phones added by a code could not be told: {err}");
                }
            }),
            Box::new(gone),
        );
        Ok(Self {
            shared: Arc::new(Shared {
                host,
                phones,
                route,
                settings: Arc::clone(&context.workspace.settings),
            }),
            changes: Ordered::default(),
        })
    }

    pub fn phones(&self) -> &Phones {
        &self.shared.phones
    }
}

impl Shared {
    /// The code `asked` was for, with the host reached from anywhere from now
    /// on.
    fn code(&self, asked: Asked) -> Result<ShownCode, String> {
        let settings = self.settings.read().map_err(|err| err.to_string())?;
        if !settings.reach_anywhere {
            let on = HostSettingsPatch {
                reach_anywhere: Some(true),
                ..HostSettingsPatch::default()
            };
            self.settings.write(&on).map_err(|err| err.to_string())?;
        }
        let (endpoint, relays) = self.route.way_to_door()?;
        let (secret, ends) = self
            .phones
            .show(asked, Timestamp::now())?
            .ok_or("This code was ended.")?;
        let code = PhoneCode {
            endpoint,
            host: self.host,
            secret: *secret,
            relays,
        };
        let text = code.text();
        Ok(ShownCode {
            rows: qr::rows(&text)?,
            text,
            expires_at: ends.to_string(),
        })
    }
}

impl Feature for PhonesFeature {
    fn requests<'a>(&'a self, Caller { client, .. }: Caller, router: &mut Router<'a>) {
        router
            .handle_blocking::<PhonesCode, _>(move |()| {
                // As it is routed: a client that has gone by the time the code
                // is made has none.
                let asked = self.shared.phones.ask(client);
                let shared = Arc::clone(&self.shared);
                move || shared.code(asked)
            })
            .handle::<PhonesCodeEnd>(move |()| {
                self.shared.phones.end(client);
                Ok(())
            })
            .handle_ordered::<PhonesRemove, _>(&self.changes, move |request| {
                let shared = Arc::clone(&self.shared);
                move || shared.phones.remove(&request.id)
            });
    }

    fn client_left(&self, client: ClientId) {
        self.shared.phones.end(client);
    }
}
