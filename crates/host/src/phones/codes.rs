//! The codes that are shown now, each for the client that asked for it.

use std::collections::HashMap;

use floti_protocol::channels::phones::CODE_MINUTES;
use floti_protocol::phone_code::CODE_SECRET_LEN;
use jiff::{SignedDuration, Timestamp};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::session::ClientId;

/// A code's secret, wiped when it is dropped.
pub type Secret = Zeroizing<[u8; CODE_SECRET_LEN]>;

/// How long a code works.
const WORKS: SignedDuration = SignedDuration::from_mins(CODE_MINUTES as i64);

#[derive(Default)]
pub struct Codes {
    next: u64,
    /// What each client asked for last: its number, and the code once there
    /// is one.
    asked: HashMap<ClientId, (u64, Option<Live>)>,
}

/// One client's asking for a code, which stands until it asks again, ends it
/// or goes.
#[derive(Clone, Copy)]
pub struct Asked {
    client: ClientId,
    number: u64,
}

/// A code that has not been used.
pub struct Live {
    pub secret: Secret,
    made: Timestamp,
    pub ends: Timestamp,
}

/// A code taken to be spent.
pub struct Taken {
    asked: Asked,
    live: Live,
}

impl Live {
    /// A new one, which works from `now` on.
    pub fn make(now: Timestamp) -> Result<Self, String> {
        let mut secret = Secret::default();
        getrandom::fill(&mut *secret).map_err(|err| format!("A code could not be made: {err}."))?;
        let ends = now
            .checked_add(WORKS)
            .map_err(|err| format!("A code could not be made: {err}."))?;
        Ok(Self {
            secret,
            made: now,
            ends,
        })
    }

    /// Whether it works at `now`. A clock set back past its making ends it:
    /// how long ago that was cannot be told any more.
    fn works(&self, now: Timestamp) -> bool {
        (self.made..self.ends).contains(&now)
    }
}

impl Codes {
    pub fn ask(&mut self, client: ClientId) -> Asked {
        let number = self.next;
        self.next += 1;
        self.asked.insert(client, (number, None));
        Asked { client, number }
    }

    /// Whether `asked` still stands, and so `live` is its code now.
    pub fn show(&mut self, asked: Asked, live: Live) -> bool {
        match self.asked.get_mut(&asked.client) {
            Some((number, code)) if *number == asked.number => {
                *code = Some(live);
                true
            }
            _ => false,
        }
    }

    pub fn end(&mut self, client: ClientId) {
        self.asked.remove(&client);
    }

    /// The code whose secret is `secret`, if it works at `now`. It works no
    /// more from here on, unless it is [given back](Self::give_back).
    pub fn take(&mut self, secret: &Secret, now: Timestamp) -> Option<Taken> {
        let mut taken = None;
        for (client, (number, code)) in &mut self.asked {
            let same = |live: &Live| bool::from(live.secret.ct_eq(&**secret)) && live.works(now);
            if code.as_ref().is_some_and(same) {
                let asked = Asked {
                    client: *client,
                    number: *number,
                };
                taken = code.take().map(|live| Taken { asked, live });
            }
        }
        taken
    }

    /// `taken` was not spent after all.
    pub fn give_back(&mut self, taken: Taken) {
        self.show(taken.asked, taken.live);
    }
}
