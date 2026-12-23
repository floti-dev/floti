//! The list, in an owner-only file.

use std::path::PathBuf;

use floti_protocol::channels::phones::AddedPhone;
use floti_protocol::noise::PublicKey;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::platform::private_files::{Native, PrivateFiles};
use crate::{Error, Result};

/// What a phone that never said its name is called.
const NAMELESS: &str = "Phone";
/// The longest name kept, in characters.
const NAME_MAX: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Phone {
    /// What its device proves.
    pub key: PublicKey,
    /// What it called itself last.
    pub name: Option<String>,
    /// In epoch milliseconds, as is `seen_ms`.
    added_ms: i64,
    seen_ms: i64,
}

impl Phone {
    pub fn listed(&self, connected: bool) -> AddedPhone {
        let time = |ms| Timestamp::from_millisecond(ms).unwrap_or(Timestamp::UNIX_EPOCH);
        AddedPhone {
            id: self.key.fingerprint(),
            name: self.name.clone().unwrap_or_else(|| NAMELESS.to_owned()),
            added_at: time(self.added_ms).to_string(),
            last_seen_at: time(self.seen_ms).to_string(),
            connected,
        }
    }
}

/// The phones that were added, in that order.
pub struct List {
    file: PathBuf,
    phones: Vec<Phone>,
}

impl List {
    /// What `file` lists. With one that cannot be read nobody is on the list.
    pub fn load(file: PathBuf) -> Self {
        let phones = Native.read(&file).and_then(|bytes| {
            bytes.map_or_else(
                || Ok(Vec::new()),
                |bytes| {
                    // Why is not said: it could repeat what the file holds.
                    serde_json::from_slice(&bytes).map_err(|_| {
                        Error::Refused(format!("{} does not list any.", file.display()))
                    })
                },
            )
        });
        let phones = phones.unwrap_or_else(|err| {
            log_line!("floti host: the phones added by a code are not known: {err}");
            Vec::new()
        });
        Self { file, phones }
    }

    pub fn phones(&self) -> &[Phone] {
        &self.phones
    }

    pub fn has(&self, key: &PublicKey) -> bool {
        self.phones.iter().any(|phone| phone.key == *key)
    }

    /// The key whose fingerprint is `id`.
    pub fn find(&self, id: &str) -> Option<PublicKey> {
        let wanted = id.trim();
        let mut keys = self.phones.iter().map(|phone| phone.key);
        keys.find(|key| key.fingerprint().eq_ignore_ascii_case(wanted))
    }

    /// Adds `key` at `now`, last, or adds it again with the name it had.
    pub fn add(&mut self, key: PublicKey, now: Timestamp) -> Result<()> {
        self.change(|phones| {
            let had = phones.iter().position(|phone| phone.key == key);
            let name = had.and_then(|at| phones.remove(at).name);
            phones.push(Phone {
                key,
                name,
                added_ms: now.as_millisecond(),
                seen_ms: now.as_millisecond(),
            });
        })
    }

    pub fn remove(&mut self, key: &PublicKey) -> Result<()> {
        self.change(|phones| phones.retain(|phone| phone.key != *key))
    }

    /// `key` is called `name` from now on. A blank one is none.
    pub fn name(&mut self, key: &PublicKey, name: &str) -> Result<()> {
        let name: String = name.trim().chars().take(NAME_MAX).collect();
        let name = if name.is_empty() {
            NAMELESS.to_owned()
        } else {
            name
        };
        self.edit(key, |phone| phone.name = Some(name))
    }

    /// `key` was last here at `now`.
    pub fn seen(&mut self, key: &PublicKey, now: Timestamp) -> Result<()> {
        self.edit(key, |phone| phone.seen_ms = now.as_millisecond())
    }

    fn edit(&mut self, key: &PublicKey, edit: impl FnOnce(&mut Phone)) -> Result<()> {
        self.change(|phones| {
            if let Some(phone) = phones.iter_mut().find(|phone| phone.key == *key) {
                edit(phone);
            }
        })
    }

    /// Makes `change`, in the file first: one that cannot be written changes
    /// nothing.
    fn change(&mut self, change: impl FnOnce(&mut Vec<Phone>)) -> Result<()> {
        let mut next = self.phones.clone();
        change(&mut next);
        if next != self.phones {
            let bytes = serde_json::to_vec(&next).map_err(|err| {
                Error::Refused(format!("The list of phones could not be written: {err}."))
            })?;
            Native.write(&self.file, &bytes)?;
            self.phones = next;
        }
        Ok(())
    }
}
