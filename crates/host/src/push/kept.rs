//! The phones that are to be told, in an owner-only file: where each one's
//! messages go and the key they are sealed for, by the key its device proved.
//! Beside them, the device Floti was last used on.
//!
//! A phone registers again on every connection. One that has not for
//! [`KEPT_MS`] is forgotten.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use floti_protocol::channels::push::{
    PUSH_ADDRESS_KIND_BYTES, PUSH_ADDRESS_VALUE_BYTES, PUSH_KEY_LEN, PushAddress, PushRegistration,
};
use floti_protocol::noise::PublicKey;
use serde::{Deserialize, Serialize};

use super::rules::Phones;
use crate::Result;
use crate::platform::private_files::{Native, PrivateFiles};

/// How long a phone that does not come back is still told: 60 days.
pub const KEPT_MS: u64 = 60 * 24 * 60 * 60 * 1000;

/// One phone's registration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Phone {
    pub address: PushAddress,
    /// What its messages are sealed for.
    pub key: PublicKey,
    /// When it last registered, in epoch milliseconds.
    renewed_ms: u64,
}

impl Phone {
    /// # Errors
    ///
    /// A sentence when `registration` is not one a host takes.
    pub fn new(
        registration: PushRegistration,
        renewed_ms: u64,
    ) -> std::result::Result<Self, String> {
        let PushRegistration { address, key } = registration;
        let key: [u8; PUSH_KEY_LEN] = (key.0.as_slice().try_into())
            .map_err(|_| format!("A push key is {PUSH_KEY_LEN} bytes."))?;
        let fits = |text: &str, most: usize| (1..=most).contains(&text.len());
        if !fits(&address.kind, PUSH_ADDRESS_KIND_BYTES)
            || !fits(&address.value, PUSH_ADDRESS_VALUE_BYTES)
        {
            return Err("The push address is empty or too long.".to_owned());
        }
        Ok(Self {
            address,
            key: PublicKey::from_bytes(key),
            renewed_ms,
        })
    }

    fn stands(&self, at: u64) -> bool {
        at.saturating_sub(self.renewed_ms) < KEPT_MS
    }
}

/// What the file holds.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    phones: BTreeMap<PublicKey, Phone>,
    /// The device Floti was last used on, a phone or a computer. No time is
    /// kept with it.
    last_used: Option<PublicKey>,
}

/// Every registered phone, as the file has them.
pub struct Registered {
    file: PathBuf,
    kept: Mutex<Kept>,
}

impl Registered {
    /// The phones `file` holds, those not back in time by `at` taken out of
    /// it. With a file that cannot be read there are none until they register
    /// again, which each does when it connects.
    pub fn load(file: PathBuf, at: u64) -> Self {
        let kept = Native.read(&file).map_or_else(
            |err| Err(err.to_string()),
            |bytes| {
                bytes.map_or_else(
                    || Ok(Kept::default()),
                    |bytes| {
                        // Why is not said: it could repeat what the file holds.
                        serde_json::from_slice(&bytes)
                            .map_err(|_| format!("{} holds no registrations", file.display()))
                    },
                )
            },
        );
        let kept: Kept = kept.unwrap_or_else(|why| {
            log_line!("floti host: no phone is told of its sessions until it connects: {why}");
            Kept::default()
        });
        let away = kept.phones.values().any(|phone| !phone.stands(at));
        let registered = Self {
            file,
            kept: Mutex::new(kept),
        };
        if away
            && let Err(err) =
                registered.change(|kept| kept.phones.retain(|_, phone| phone.stands(at)))
        {
            log_line!("floti host: a phone that did not come back is still in its file: {err}");
        }
        registered
    }

    /// Keeps `phone` for `device`, in the place of what it had.
    pub fn register(&self, device: PublicKey, phone: Phone) -> Result<()> {
        let at = phone.renewed_ms;
        self.change(|kept| {
            kept.phones.retain(|_, phone| phone.stands(at));
            kept.phones.insert(device, phone);
        })
    }

    /// Forgets `device`. Whether it was known.
    pub fn forget(&self, device: &PublicKey) -> Result<bool> {
        if !self.kept().phones.contains_key(device) {
            return Ok(false);
        }
        self.change(|kept| kept.phones.remove(device).is_some())
    }

    /// Forgets `device` if `address` is still its own, and not one it had
    /// before.
    pub fn forget_address(&self, device: &PublicKey, address: &PushAddress) -> Result<bool> {
        let same = |phone: &Phone| phone.address == *address;
        if !self.kept().phones.get(device).is_some_and(same) {
            return Ok(false);
        }
        self.change(|kept| {
            let gone = kept.phones.get(device).is_some_and(same);
            if gone {
                kept.phones.remove(device);
            }
            gone
        })
    }

    /// Floti is used on `device` now. The file is written only when it was
    /// used on another before.
    pub fn used(&self, device: PublicKey) -> Result<()> {
        if self.last_used() == Some(device) {
            return Ok(());
        }
        self.change(|kept| kept.last_used = Some(device))
    }

    /// The device Floti was last used on, once one has said so.
    pub fn last_used(&self) -> Option<PublicKey> {
        self.kept().last_used
    }

    /// Every phone to be told at `at`.
    pub fn all(&self, at: u64) -> Phones {
        let kept = self.kept();
        let standing = kept.phones.iter().filter(|(_, phone)| phone.stands(at));
        standing.map(|(device, _)| *device).collect()
    }

    pub fn get(&self, device: &PublicKey, at: u64) -> Option<Phone> {
        let kept = self.kept();
        let phone = kept.phones.get(device);
        phone.filter(|phone| phone.stands(at)).cloned()
    }

    /// Changes the file, and what is known only once that is written.
    fn change<T>(&self, change: impl FnOnce(&mut Kept) -> T) -> Result<T> {
        let mut kept = self.kept();
        let mut next = kept.clone();
        let answer = change(&mut next);
        let bytes = serde_json::to_vec(&next).expect("registrations are JSON");
        Native.write(&self.file, &bytes)?;
        *kept = next;
        Ok(answer)
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::Bytes;

    use super::*;
    use crate::testkit::TestDirs;

    fn registration(value: &str) -> PushRegistration {
        PushRegistration {
            address: PushAddress {
                kind: "fcm".to_owned(),
                value: value.to_owned(),
            },
            key: Bytes(vec![7; PUSH_KEY_LEN]),
        }
    }

    fn phone(value: &str, at: u64) -> Phone {
        Phone::new(registration(value), at).unwrap()
    }

    fn device(number: u8) -> PublicKey {
        PublicKey::from_bytes([number; 32])
    }

    #[test]
    fn a_device_has_one_registration_kept_owner_only_through_a_restart() {
        let dirs = TestDirs::new();
        let file = dirs.data.join("push.phones");
        let kept = Registered::load(file.clone(), 6);
        assert!(!file.exists());
        kept.register(device(1), phone("first", 5)).unwrap();
        kept.register(device(2), phone("other", 5)).unwrap();
        kept.register(device(1), phone("second", 6)).unwrap();
        assert!(Native.owner_only(&file).unwrap());

        let kept = Registered::load(file.clone(), 6);
        assert_eq!(kept.all(6), Phones::from([device(1), device(2)]));
        assert_eq!(kept.get(&device(1), 6), Some(phone("second", 6)));
        // The address before is not the one it has now.
        let gone = |value: &str| {
            kept.forget_address(&device(1), &registration(value).address)
                .unwrap()
        };
        assert!(!gone("first"));
        assert!(gone("second") && !gone("second"));
        assert!(kept.forget(&device(2)).unwrap());
        assert!(!kept.forget(&device(2)).unwrap());
        assert!(Registered::load(file, 6).all(6).is_empty());
    }

    #[test]
    fn a_phone_that_does_not_come_back_is_forgotten_after_60_days() {
        let dirs = TestDirs::new();
        let file = dirs.data.join("push.phones");
        let kept = Registered::load(file.clone(), 6);
        kept.register(device(1), phone("away", 5)).unwrap();
        assert_eq!(kept.all(5 + KEPT_MS - 1).len(), 1);
        assert!(kept.all(5 + KEPT_MS).is_empty());
        assert_eq!(kept.get(&device(1), 5 + KEPT_MS), None);
        // The next one to register takes it out of the file.
        kept.register(device(2), phone("here", 5 + KEPT_MS))
            .unwrap();
        let text = || std::fs::read_to_string(&file).unwrap();
        assert!(text().contains("here") && !text().contains("away"));
        // So does the host's next start.
        Registered::load(file.clone(), 4 + 2 * KEPT_MS);
        assert!(text().contains("here"));
        Registered::load(file.clone(), 5 + 2 * KEPT_MS);
        assert!(!text().contains("here"));
    }

    #[test]
    fn the_device_last_used_is_kept_through_a_restart() {
        let dirs = TestDirs::new();
        let file = dirs.data.join("push.phones");
        let kept = Registered::load(file.clone(), 1);
        assert_eq!(kept.last_used(), None);
        kept.register(device(1), phone("a", 1)).unwrap();
        kept.used(device(1)).unwrap();
        kept.used(device(2)).unwrap();
        let kept = Registered::load(file.clone(), 1);
        assert_eq!(kept.last_used(), Some(device(2)));
        assert_eq!(kept.all(1).len(), 1);
        // The same one again changes nothing.
        std::fs::remove_file(&file).unwrap();
        kept.used(device(2)).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn a_registration_that_is_not_one_is_refused_and_a_broken_file_holds_none() {
        let long = "x".repeat(PUSH_ADDRESS_VALUE_BYTES + 1);
        for value in ["", &long] {
            assert!(Phone::new(registration(value), 1).is_err());
        }
        let mut short = registration("a");
        short.key.0.pop();
        assert!(Phone::new(short, 1).is_err());

        let dirs = TestDirs::new();
        let file = dirs.data.join("push.phones");
        std::fs::write(&file, "{\"broken").unwrap();
        let kept = Registered::load(file, 1);
        assert!(kept.all(1).is_empty());
        kept.register(device(1), phone("again", 1)).unwrap();
        assert_eq!(kept.all(1).len(), 1);
    }

    #[test]
    fn a_debug_says_no_address() {
        let said = format!("{:?}", phone("a-secret-address", 1));
        assert!(!said.contains("a-secret-address"), "{said}");
    }
}
