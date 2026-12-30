//! The secrets table in `floti.db`, with today's schema
//! (`core/store/secrets.ts`): a key, its sealed value, and the origins
//! (`hosts`) and plugins it may be used for as JSON lists.
//!
//! A value is stored sealed and only sealed: when this computer cannot seal,
//! saving one is refused rather than falling back to plain text. The list a
//! client sees has everything of a secret but its value, and every change
//! sends it to every subscriber of `secrets:changed`.
//!
//! Where the seal's key is kept in this OS's store, reading it can wait on
//! the user (a macOS keychain prompt). Nothing here reads it but a save or a
//! reveal, each of which waits for it at most the seal's bound and then
//! fails saying what the store is waiting on. The list says so too, and is
//! sent again when the read ends ([`SecretStore::watch_seal`]). That wait
//! never holds one of Tokio's workers: the rest of the host goes on beside
//! it ([`off_the_runtime`]).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use floti_protocol::channels::plugins::{PluginSecretState, SecretInfo, SecretInput, SecretsState};
use rusqlite::{Connection, OptionalExtension, params};

use super::{SecretUse, SecretValue, SecretsAccess, check_declared, refusal};
use crate::agent_config::time::now_iso;
use crate::platform::secret_seal::{SealError, SealStanding, SecretSeal};
use crate::plugins::call::PluginCallError;
use crate::plugins::manifest::OriginPattern;
use crate::store::Store;

/// Long enough for a key file; a value past this, in UTF-16 code units as
/// today, was pasted by mistake.
pub const VALUE_MAX: usize = 16 * 1024;

/// What a refused save says when this computer cannot seal.
pub const CANNOT_SEAL: &str = "This host cannot encrypt, so Floti stores no secrets there.";

/// What a refused save says when this computer's store is waiting on the
/// user or refused the key: why, then this.
const NOTHING_SAVED: &str = "Nothing was saved.";

/// How the store sends every subscriber the whole list.
pub type PublishSecrets = Box<dyn Fn(&SecretsState) + Send + Sync>;

/// The plugin secret store. Values go in sealed and come out only through
/// [`SecretsAccess::reveal`].
pub struct SecretStore {
    store: Arc<Mutex<Store>>,
    seal: Arc<dyn SecretSeal>,
    publish: PublishSecrets,
    /// Told each time a key read ends with the key.
    key_arrived: Mutex<Vec<KeyArrived>>,
}

/// Told when a key read the seal was waiting on ends with the key.
pub type KeyArrived = Box<dyn Fn() + Send + Sync>;

/// Runs `wait`, which may wait on this OS's store for up to the seal's
/// patience, without holding a Tokio worker: on a multi-threaded runtime's
/// worker, the worker's other tasks move to another thread meanwhile. Off a
/// runtime, or on a single-threaded one, it simply runs.
fn off_the_runtime<T>(wait: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) if handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(wait)
        }
        _ => wait(),
    }
}

/// One stored secret, as the table holds it.
struct Row {
    sealed: Vec<u8>,
    hosts: Vec<String>,
    plugins: Vec<String>,
}

fn lock(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

fn sql(action: &'static str) -> impl FnOnce(rusqlite::Error) -> String {
    move |err| format!("Floti could not {action}: {err}")
}

fn list_of(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_default()
}

fn json(list: &[String]) -> String {
    serde_json::to_string(list).unwrap_or_else(|_| "[]".to_owned())
}

/// `^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$`: the SDK's `SECRET_KEY_PATTERN`.
pub fn is_secret_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && key.len() <= 64
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// `^[a-z0-9][a-z0-9-]{0,62}$`: the SDK's `ID_PATTERN`.
pub fn is_plugin_id(id: &str) -> bool {
    let lower_or_digit = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    let mut chars = id.chars();
    chars.next().is_some_and(lower_or_digit)
        && id.len() <= 63
        && chars.all(|c| lower_or_digit(c) || c == '-')
}

/// The refusal for a key that is not stored.
pub(crate) fn not_stored(key: &str) -> PluginCallError {
    refusal(format!(
        "the secret \"{key}\" is not stored - add it in Settings > Plugins > Secrets"
    ))
}

fn read_list(conn: &Connection) -> Result<Vec<SecretInfo>, String> {
    let mut statement = conn
        .prepare("SELECT key, hosts, plugins, updated_at FROM secrets ORDER BY key")
        .map_err(sql("read the secrets"))?;
    statement
        .query_map([], |row| {
            Ok(SecretInfo {
                key: row.get(0)?,
                hosts: list_of(&row.get::<_, String>(1)?),
                plugins: list_of(&row.get::<_, String>(2)?),
                updated_at: row.get(3)?,
            })
        })
        .and_then(Iterator::collect)
        .map_err(sql("read the secrets"))
}

fn read_row(conn: &Connection, key: &str) -> Result<Option<Row>, String> {
    conn.query_row(
        "SELECT value, hosts, plugins FROM secrets WHERE key = ?1",
        [key],
        |row| {
            Ok(Row {
                sealed: row.get(0)?,
                hosts: list_of(&row.get::<_, String>(1)?),
                plugins: list_of(&row.get::<_, String>(2)?),
            })
        },
    )
    .optional()
    .map_err(sql("read a secret"))
}

/// Who may use `key`, when it is stored.
fn read_plugins(conn: &Connection, key: &str) -> Option<Vec<String>> {
    conn.query_row("SELECT plugins FROM secrets WHERE key = ?1", [key], |row| {
        row.get::<_, String>(0)
    })
    .optional()
    .ok()
    .flatten()
    .map(|plugins| list_of(&plugins))
}

impl SecretStore {
    pub fn new(
        store: Arc<Mutex<Store>>,
        seal: Arc<dyn SecretSeal>,
        publish: PublishSecrets,
    ) -> Self {
        Self {
            store,
            seal,
            publish,
            key_arrived: Mutex::new(Vec::new()),
        }
    }

    /// Sends the list again each time the seal's standing moves on its own,
    /// such as a keychain prompt answered, for as long as the store is there.
    /// When the read ends with the key, whatever [`when_key_arrives`] named
    /// is told too.
    ///
    /// [`when_key_arrives`]: SecretStore::when_key_arrives
    pub fn watch_seal(self: &Arc<Self>) {
        let store: Weak<Self> = Arc::downgrade(self);
        self.seal.when_standing_moves(Arc::new(move || {
            let Some(store) = store.upgrade() else {
                return;
            };
            if let Ok(state) = store.snapshot() {
                (store.publish)(&state);
            }
            if store.seal.standing() == SealStanding::Ready {
                for arrived in store
                    .key_arrived
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .iter()
                {
                    arrived();
                }
            }
        }));
    }

    /// Has `arrived` told each time a key read the seal was waiting on ends
    /// with the key, once [`watch_seal`](SecretStore::watch_seal) watches it:
    /// what failed for want of it, such as a plugin's service, can start
    /// again.
    pub fn when_key_arrives(&self, arrived: KeyArrived) {
        self.key_arrived
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(arrived);
    }

    /// Seals or unseals with `use_`, off the runtime when the key may still
    /// have to be read.
    fn with_seal<T>(&self, use_: impl FnOnce(&dyn SecretSeal) -> T) -> T {
        if self.seal.standing() == SealStanding::Ready {
            use_(&*self.seal)
        } else {
            off_the_runtime(|| use_(&*self.seal))
        }
    }

    /// Every stored secret, without its value, by key.
    pub fn list(&self) -> Result<Vec<SecretInfo>, String> {
        read_list(lock(&self.store).connection())
    }

    /// What `secrets:list` answers and `secrets:changed` carries.
    /// Never waits on this OS's store: a key not read yet is not read for
    /// it.
    pub fn snapshot(&self) -> Result<SecretsState, String> {
        let (available, notice) = match self.seal.standing() {
            SealStanding::Ready | SealStanding::Unasked => (true, None),
            SealStanding::Waiting(why) | SealStanding::Refused(why) => (true, Some(why)),
            SealStanding::Unavailable => (false, None),
        };
        Ok(SecretsState {
            available,
            secrets: self.list()?,
            notice,
        })
    }

    /// Stores a secret, or changes who may use one. A refusal is the
    /// sentence the form shows, and saves nothing.
    pub fn save(&self, input: &SecretInput) -> Result<SecretsState, String> {
        let key = input.key.trim();
        if !is_secret_key(key) {
            return Err(
                "A key is letters, digits, dots, dashes and underscores, starting with a letter or digit."
                    .into(),
            );
        }
        let mut hosts: Vec<String> = Vec::new();
        for host in &input.hosts {
            let pattern = OriginPattern::parse(host).ok_or_else(|| {
                format!(
                    "\"{host}\" is not an origin. Write it as https://api.example.com or https://*.example.com."
                )
            })?;
            if !hosts.contains(&pattern.origin) {
                hosts.push(pattern.origin);
            }
        }
        let mut plugins: Vec<String> = Vec::new();
        for plugin in &input.plugins {
            if !plugins.contains(plugin) {
                plugins.push(plugin.clone());
            }
        }
        if let Some(plugin) = plugins.iter().find(|plugin| !is_plugin_id(plugin)) {
            return Err(format!("\"{plugin}\" is not a plugin id."));
        }
        let sealed = match &input.value {
            None => None,
            Some(value) => {
                if value.is_empty() {
                    return Err("A secret needs a value.".into());
                }
                if value.encode_utf16().count() > VALUE_MAX {
                    return Err("That value is too long.".into());
                }
                Some(self.with_seal(|seal| seal.seal(value.as_bytes())).map_err(
                    |err| match err {
                        SealError::Waiting(why) | SealError::Refused(why) => {
                            format!("{why} {NOTHING_SAVED}")
                        }
                        SealError::Unavailable | SealError::Failed(_) => CANNOT_SEAL.to_owned(),
                    },
                )?)
            }
        };
        {
            let store = lock(&self.store);
            let conn = store.connection();
            let now = now_iso();
            let exists = read_plugins(conn, key).is_some();
            match (exists, sealed) {
                (false, None) => return Err("A secret needs a value.".into()),
                (false, Some(sealed)) => conn
                    .execute(
                        "INSERT INTO secrets (key, value, hosts, plugins, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                        params![key, sealed, json(&hosts), json(&plugins), now],
                    )
                    .map(drop)
                    .map_err(sql("save the secret"))?,
                (true, Some(sealed)) => conn
                    .execute(
                        "UPDATE secrets SET value = ?2, hosts = ?3, plugins = ?4, updated_at = ?5
                         WHERE key = ?1",
                        params![key, sealed, json(&hosts), json(&plugins), now],
                    )
                    .map(drop)
                    .map_err(sql("save the secret"))?,
                (true, None) => conn
                    .execute(
                        "UPDATE secrets SET hosts = ?2, plugins = ?3, updated_at = ?4 WHERE key = ?1",
                        params![key, json(&hosts), json(&plugins), now],
                    )
                    .map(drop)
                    .map_err(sql("save the secret"))?,
            }
        }
        let state = self.snapshot()?;
        (self.publish)(&state);
        Ok(state)
    }

    /// Takes a secret away from every plugin. Answers the list and whether
    /// there was one to take; only then is the list sent again.
    pub fn remove(&self, key: &str) -> Result<(SecretsState, bool), String> {
        let removed = lock(&self.store)
            .connection()
            .execute("DELETE FROM secrets WHERE key = ?1", [key])
            .map_err(sql("remove the secret"))?
            > 0;
        let state = self.snapshot()?;
        if removed {
            (self.publish)(&state);
        }
        Ok((state, removed))
    }
}

impl SecretsAccess for SecretStore {
    fn state(&self, plugin: &str, key: &str) -> PluginSecretState {
        match read_plugins(lock(&self.store).connection(), key) {
            None => PluginSecretState::Missing,
            Some(plugins) if plugins.iter().any(|id| id == plugin) => PluginSecretState::Ready,
            Some(_) => PluginSecretState::NotAllowed,
        }
    }

    fn reveal(
        &self,
        plugin: &str,
        declared: &[String],
        key: &str,
        use_: SecretUse<'_>,
    ) -> Result<SecretValue, PluginCallError> {
        check_declared(declared, key)?;
        let row = read_row(lock(&self.store).connection(), key)
            .ok()
            .flatten()
            .ok_or_else(|| not_stored(key))?;
        if !row.plugins.iter().any(|id| id == plugin) {
            return Err(refusal(format!(
                "the secret \"{key}\" is not allowed for this plugin"
            )));
        }
        if let SecretUse::Request { origin } = use_ {
            let url = url::Url::parse(origin).ok();
            let allowed = url.as_ref().is_some_and(|url| {
                row.hosts.iter().any(|host| {
                    OriginPattern::parse(host).is_some_and(|pattern| pattern.matches(url))
                })
            });
            if !allowed {
                let to = url.map_or_else(
                    || origin.to_owned(),
                    |url| url.origin().ascii_serialization(),
                );
                return Err(refusal(format!(
                    "the secret \"{key}\" may not be sent to {to}"
                )));
            }
        }
        let cannot = || {
            refusal(format!(
                "the secret \"{key}\" could not be decrypted on this computer"
            ))
        };
        let plain = self
            .with_seal(|seal| seal.unseal(&row.sealed))
            .map_err(|err| match err {
                SealError::Waiting(why) | SealError::Refused(why) => {
                    refusal(format!("the secret \"{key}\" cannot be used now: {why}"))
                }
                SealError::Unavailable | SealError::Failed(_) => cannot(),
            })?;
        String::from_utf8(plain)
            .map(SecretValue::new)
            .map_err(|_| cannot())
    }

    fn values_of(&self, plugin: &str, declared: &[String]) -> Vec<SecretValue> {
        if self.seal.standing() != SealStanding::Ready {
            return Vec::new();
        }
        let store = lock(&self.store);
        read_list(store.connection())
            .unwrap_or_default()
            .into_iter()
            .filter(|secret| {
                secret.plugins.iter().any(|id| id == plugin) || declared.contains(&secret.key)
            })
            .filter_map(|secret| read_row(store.connection(), &secret.key).ok().flatten())
            .filter_map(|row| self.seal.unseal(&row.sealed).ok())
            .filter_map(|plain| String::from_utf8(plain).ok())
            .map(SecretValue::new)
            .collect()
    }

    fn waiting_on_store(&self) -> bool {
        matches!(self.seal.standing(), SealStanding::Waiting(_))
    }

    fn removed(&self, _keys: &[String]) {
        if let Ok(state) = self.snapshot() {
            (self.publish)(&state);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::platform::secret_seal::{KeyOpener, KeySeal};
    use crate::testkit::{PATIENCE, TestDirs};

    /// A store over `dirs`' `floti.db` whose key read waits until the test
    /// sends on the gate it answers, saying on `started` when it begins.
    fn gated(dirs: &TestDirs) -> (Arc<SecretStore>, mpsc::SyncSender<()>, mpsc::Receiver<()>) {
        let (gate, gate_rx) = mpsc::sync_channel::<()>(0);
        let gate_rx = Mutex::new(gate_rx);
        let (started_tx, started) = mpsc::channel();
        let key = KeySeal::random_key().unwrap();
        let opener = KeyOpener::new(
            move || {
                let _ = started_tx.send(());
                gate_rx
                    .lock()
                    .unwrap()
                    .recv()
                    .expect("the test opens the gate");
                Ok(KeySeal::new(&key))
            },
            "waiting for keychain permission",
            // Longer than a test waits on anything: a use blocked on the read
            // stays blocked while the test looks.
            PATIENCE * 2,
        );
        let store = Arc::new(SecretStore::new(
            Arc::new(Mutex::new(Store::open(&dirs.data).unwrap())),
            Arc::new(opener),
            Box::new(|_| ()),
        ));
        (store, gate, started)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn a_use_waiting_on_the_key_holds_no_runtime_worker() {
        let dirs = TestDirs::new();
        let (store, gate, started) = gated(&dirs);
        let input = SecretInput {
            key: "token".into(),
            value: Some("s3cret".into()),
            hosts: Vec::new(),
            plugins: vec!["sample".into()],
        };
        // On the runtime's only worker, waiting on the key read.
        let saving = tokio::spawn({
            let store = Arc::clone(&store);
            async move { store.save(&input) }
        });
        tokio::task::spawn_blocking(move || started.recv_timeout(PATIENCE))
            .await
            .unwrap()
            .expect("the key read started");
        // Another task on the same runtime still runs meanwhile.
        let other = tokio::time::timeout(PATIENCE, tokio::spawn(async { 42 }))
            .await
            .expect("another task ran while a use waited on the key")
            .unwrap();
        assert_eq!(other, 42);
        gate.send(()).unwrap();
        let saved = saving.await.unwrap().unwrap();
        assert_eq!(saved.secrets.len(), 1);
    }

    #[test]
    fn whatever_waited_on_the_key_is_told_when_it_arrives() {
        let dirs = TestDirs::new();
        let (store, gate, started) = gated(&dirs);
        store.watch_seal();
        let (arrived_tx, arrived) = mpsc::channel();
        store.when_key_arrives(Box::new(move || {
            let _ = arrived_tx.send(());
        }));
        let saving = std::thread::spawn({
            let store = Arc::clone(&store);
            move || {
                store.save(&SecretInput {
                    key: "token".into(),
                    value: Some("s3cret".into()),
                    hosts: Vec::new(),
                    plugins: Vec::new(),
                })
            }
        });
        started.recv_timeout(PATIENCE).unwrap();
        assert!(arrived.try_recv().is_err(), "not before the key");
        gate.send(()).unwrap();
        arrived.recv_timeout(PATIENCE).expect("told of the key");
        assert!(saving.join().unwrap().is_ok());
    }
}
