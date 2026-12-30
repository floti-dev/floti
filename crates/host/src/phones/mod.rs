//! The phones added by a code, which the host's own door lets in
//! ([`Door`](crate::route::Door)).
//!
//! - A key gets in there when it is on the list, or when it comes with a live
//!   code, which puts it on the list and spends the code in one step. The
//!   list is looked at first, so a phone that is on it needs no code, and
//!   nobody else gets in.
//! - A code works once, for [`CODE_MINUTES`], and only while the client that
//!   asked for it is connected ([`codes`]). It is held in memory only.
//! - The list is an owner-only file of public keys, names and times
//!   ([`list`]). It says nothing about any other way to the host.
//! - A phone taken off the list has its connections by the door ended at
//!   once, those that have not said `hello` yet too, and its notifications
//!   forgotten.
//!
//! - A phone on the list may say more in its first message
//!   ([`floti_protocol::early`]), which anybody on the way can send again. It
//!   is in only once it has proven that it is there itself, and is in no list
//!   and no count until then ([`Phones::early`]).
//!
//! No code is logged, and a log line names a phone by its key's fingerprint.

mod codes;
mod list;
mod seen;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use floti_protocol::channels::phones::AddedPhone;
#[cfg(doc)]
use floti_protocol::channels::phones::CODE_MINUTES;
use floti_protocol::noise::{KEY_LEN, PublicKey};
use jiff::Timestamp;
use tokio::runtime::Handle;
use tokio::sync::oneshot;

pub use codes::{Asked, Secret};
use codes::{Codes, Live};
use list::List;
use seen::Seen;

use crate::session::ClientId;

/// The file in the data folder that holds the list.
pub const PHONES_FILE: &str = "phones.json";

/// Tells clients the list, whole.
type Tell = Box<dyn Fn(&Vec<AddedPhone>) + Send + Sync>;
/// Called with each phone that was removed, and again once a connection it
/// still had has ended: whatever else the host keeps for it goes.
type Gone = Box<dyn Fn(PublicKey) + Send + Sync>;

/// The phones added by a code. A clone is the same ones.
#[derive(Clone)]
pub struct Phones {
    shared: Arc<Shared>,
}

struct Shared {
    /// The host's own key, which is no phone's.
    host: PublicKey,
    inside: Mutex<Inner>,
    /// On its own, so that no connection waits here for the list's disk.
    codes: Mutex<Codes>,
    seen: Mutex<Seen>,
    tell: Tell,
    gone: Gone,
}

struct Inner {
    list: List,
    /// Who is in by the door now.
    connections: HashMap<ClientId, Connection>,
    told: Vec<AddedPhone>,
}

struct Connection {
    key: PublicKey,
    /// Sent to end it.
    remove: oneshot::Sender<()>,
}

/// Why the door does not let somebody in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotLetIn {
    /// It is not on the list, and came with no code.
    Unknown,
    /// It is not on the list, and its code does not work, or not any more.
    CodeSpent,
    /// It could not be put on the list. It may try again: its code still
    /// works.
    NotKept,
    /// Its early message was answered before.
    Again,
}

/// A phone's place inside, for one connection. Dropping it says the
/// connection has ended.
pub struct Inside {
    phones: Phones,
    client: ClientId,
    key: PublicKey,
    removed: Option<oneshot::Receiver<()>>,
}

impl Phones {
    /// The phones `file` lists, for the host whose key is `host`.
    pub fn load(file: PathBuf, host: PublicKey, tell: Tell, gone: Gone) -> Self {
        let phones = Self {
            shared: Arc::new(Shared {
                host,
                inside: Mutex::new(Inner {
                    list: List::load(file),
                    connections: HashMap::new(),
                    told: Vec::new(),
                }),
                codes: Mutex::default(),
                seen: Mutex::default(),
                tell,
                gone,
            }),
        };
        phones.settle(&mut phones.inner());
        phones
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        lock(&self.shared.inside)
    }

    /// `client` asks for a code. Whatever it had is over, and the one
    /// [`show`](Self::show) makes for this works until `client` asks again,
    /// ends it or goes.
    pub fn ask(&self, client: ClientId) -> Asked {
        lock(&self.shared.codes).ask(client)
    }

    /// Makes the code `asked` was for, at `now`: its secret, and when it
    /// stops working. `None` when it has been ended by now.
    ///
    /// # Errors
    ///
    /// A sentence when the system has no random bytes to give.
    pub fn show(
        &self,
        asked: Asked,
        now: Timestamp,
    ) -> Result<Option<(Secret, Timestamp)>, String> {
        let live = Live::make(now)?;
        let shown = (live.secret.clone(), live.ends);
        Ok(lock(&self.shared.codes).show(asked, live).then_some(shown))
    }

    /// Ends the code `client` asked for, if it has one.
    pub fn end(&self, client: ClientId) {
        lock(&self.shared.codes).end(client);
    }

    /// Lets the phone that proved `key` in, as `client`, at `now`: one on the
    /// list, or one that came with the `secret` of a live code, which is spent
    /// and puts it on the list. The list's file is written first.
    ///
    /// # Errors
    ///
    /// Why it is not let in. Nothing has changed then.
    pub fn let_in(
        &self,
        key: PublicKey,
        secret: Option<&Secret>,
        client: ClientId,
        now: Timestamp,
    ) -> Result<Inside, NotLetIn> {
        if key == self.shared.host {
            return Err(NotLetIn::Unknown);
        }
        let mut inner = self.inner();
        let taken = secret.and_then(|secret| lock(&self.shared.codes).take(secret, now));
        match taken {
            Some(taken) => {
                if let Err(err) = inner.list.add(key, now) {
                    lock(&self.shared.codes).give_back(taken);
                    log_line!("floti host: a phone could not be added: {err}");
                    return Err(NotLetIn::NotKept);
                }
                log_line!("floti host: added phone {}", key.fingerprint());
            }
            None if inner.list.has(&key) => {}
            None if secret.is_some() => return Err(NotLetIn::CodeSpent),
            None => return Err(NotLetIn::Unknown),
        }
        let (remove, removed) = oneshot::channel();
        (inner.connections).insert(client, Connection { key, remove });
        self.settle(&mut inner);
        drop(inner);
        Ok(Inside {
            phones: self.clone(),
            client,
            key,
            removed: Some(removed),
        })
    }

    /// Whether an early message of the phone with `key`, in a handshake with
    /// the key `one_time`, is answered at `now`. It is not in yet: that is for
    /// [`let_in`](Self::let_in), once it has proven that it is there.
    ///
    /// # Errors
    ///
    /// Why it is not answered.
    pub fn early(
        &self,
        key: PublicKey,
        one_time: [u8; KEY_LEN],
        now: Instant,
    ) -> Result<(), NotLetIn> {
        if key == self.shared.host || !self.inner().list.has(&key) {
            return Err(NotLetIn::Unknown);
        }
        if !lock(&self.shared.seen).first(one_time, now) {
            return Err(NotLetIn::Again);
        }
        Ok(())
    }

    /// The phone `client` is has said it is called `name`.
    pub fn named(&self, client: ClientId, name: &str) {
        let mut inner = self.inner();
        let Some(key) = inner.connections.get(&client).map(|inside| inside.key) else {
            return;
        };
        if let Err(err) = inner.list.name(&key, name) {
            log_line!("floti host: a phone's name could not be kept: {err}");
        }
        self.settle(&mut inner);
    }

    /// Takes the phone whose key has the fingerprint `id` off the list, and
    /// ends its connections by the door.
    ///
    /// # Errors
    ///
    /// A sentence when none has it, or the list could not be written. Nothing
    /// has changed then.
    pub fn remove(&self, id: &str) -> Result<(), String> {
        let mut inner = self.inner();
        let Some(key) = inner.list.find(id) else {
            return Err("This phone is not on the list any more.".to_owned());
        };
        inner.list.remove(&key).map_err(|err| err.to_string())?;
        log_line!("floti host: removed phone {}", key.fingerprint());
        let ended: Vec<ClientId> = (inner.connections.iter())
            .filter(|(_, inside)| inside.key == key)
            .map(|(client, _)| *client)
            .collect();
        for client in ended {
            if let Some(inside) = inner.connections.remove(&client) {
                let _ = inside.remove.send(());
            }
        }
        self.settle(&mut inner);
        // Under the lock: what the phone registers once it has been added
        // again comes after.
        (self.shared.gone)(key);
        Ok(())
    }

    /// `client`'s connection by the door, which `key` proved, has ended.
    fn left(&self, client: ClientId, key: PublicKey, now: Timestamp) {
        let mut inner = self.inner();
        inner.connections.remove(&client);
        if !inner.list.has(&key) {
            // It may have registered after it was removed, while it was still
            // being told.
            (self.shared.gone)(key);
            return;
        }
        if let Err(err) = inner.list.seen(&key, now) {
            log_line!("floti host: when a phone was last here could not be kept: {err}");
        }
        self.settle(&mut inner);
    }

    /// Tells the list when it is not the one told last. A phone being added
    /// is not on it until it has said its name, or gone without.
    fn settle(&self, inner: &mut Inner) {
        let connected = |key: &PublicKey| inner.connections.values().any(|c| c.key == *key);
        let now: Vec<AddedPhone> = (inner.list.phones().iter())
            .map(|phone| (phone, connected(&phone.key)))
            .filter(|(phone, connected)| phone.name.is_some() || !connected)
            .map(|(phone, connected)| phone.listed(connected))
            .collect();
        if now != inner.told {
            inner.told = now;
            // Under the lock, so clients hear the changes in order.
            (self.shared.tell)(&inner.told);
        }
    }
}

impl Inside {
    /// Resolves with `Ok` when the phone is removed. It can be taken once.
    pub fn removed(&mut self) -> oneshot::Receiver<()> {
        self.removed.take().unwrap_or_else(|| oneshot::channel().1)
    }

    /// [`Phones::named`], for this connection.
    pub fn naming(&self, name: String) -> impl FnOnce() + Send + 'static {
        let (phones, client) = (self.phones.clone(), self.client);
        move || phones.named(client, &name)
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        let (phones, client, key) = (self.phones.clone(), self.client, self.key);
        let left = move || phones.left(client, key, Timestamp::now());
        // It writes the list, which no connection's task waits for.
        match Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(left)),
            Err(_) => left(),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
