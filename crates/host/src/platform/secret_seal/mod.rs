//! Sealing plugin secrets so only this user on this computer can read them.
//!
//! [`SecretSeal`] turns a value into bytes only this user can turn back, and
//! [`Native`] is this OS's way of doing it:
//!
//! - Windows: DPAPI for the current user, what Credential Manager and
//!   Electron's `safeStorage` use underneath. The sealed bytes are the whole
//!   of it, so nothing is kept outside `floti.db`.
//! - macOS: one random 256-bit key in a Keychain item Floti owns.
//! - Linux: one random 256-bit key in a Secret Service entry Floti owns.
//!
//! On macOS and Linux the key seals with XChaCha20-Poly1305 ([`KeySeal`]).
//! Its entry is named by a [`StoreEntry`]: the installed host's is the one it
//! has always used, and a host whose data folder was moved has one of its
//! own, named from that folder, so a development run never reads or makes the
//! installed host's key. Windows is given the entry and stores nothing.
//! Where no store answers (Linux with no Secret Service, as in WSL and CI),
//! [`SecretSeal::standing`] is [`SealStanding::Unavailable`] and every seal
//! is refused: a value is stored sealed or not at all.
//!
//! A key in the Keychain or the Secret Service is opened by a [`KeyOpener`]:
//! the first time a value is sealed or unsealed, never when the seal is made,
//! on a thread of its own, because reading it can wait on the user (a
//! Keychain prompt, a keyring to unlock) for as long as they take, or for
//! ever when the prompt is never drawn, and no such read can be cancelled.
//! A caller waits for it at most [`KEY_PATIENCE`], then is told the store is
//! waiting on the user; a store that refused is asked again at the next use.
//!
//! `floti uninstall --purge` removes the entry ([`remove_entry`]): the
//! Keychain item on macOS, the Secret Service item on Linux; on Windows there
//! is none.
//!
//! Floti's secrets start empty. `floti.db` sits in Floti's own data folder and
//! nothing copies the desktop app's secrets table into it, so no value Electron
//! sealed reaches this module; the user saves each secret again in Floti. A
//! value that does not unseal here, however it got into the table, fails the
//! call that needs it with "could not be decrypted on this computer".

use std::fmt;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};

mod entry;
// Windows seals with DPAPI, which never waits on the user, so only the
// testkit's seals open a key there.
#[cfg_attr(target_os = "windows", allow(dead_code))]
mod key_opener;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

pub use entry::{StoreEntry, data_folder_tag};
pub use key_opener::{KEY_PATIENCE, KeyOpener};
#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "linux")]
pub use linux::remove_entry;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "macos")]
pub use macos::remove_entry;
#[cfg(target_os = "windows")]
pub use windows::Native;
#[cfg(target_os = "windows")]
pub use windows::remove_entry;

/// Why a value could not be sealed or unsealed. Says nothing of the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SealError {
    /// This computer has no store to seal with for this user.
    Unavailable,
    /// The OS's store is waiting on the user, such as for a Keychain
    /// prompt to be answered: a sentence saying what to look for.
    Waiting(String),
    /// The OS's store refused this host the key, such as a Keychain prompt
    /// denied or closed: a sentence saying why. It is asked again at the
    /// next use.
    Refused(String),
    /// The bytes are not something this user's key sealed, or sealing
    /// failed.
    Failed(String),
}

impl fmt::Display for SealError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => f.write_str("this computer has no secret store for this user"),
            Self::Waiting(why) | Self::Refused(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for SealError {}

/// Where a seal stands, as far as it knows without asking the OS's store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SealStanding {
    /// It seals.
    Ready,
    /// Its key is opened the first time a value is sealed or unsealed, and
    /// has not been yet, or is being read and no use has waited out its
    /// patience on it.
    Unasked,
    /// Its key is being read and the OS's store is waiting on the user: a
    /// sentence saying what to look for.
    Waiting(String),
    /// The OS's store refused the key the last time it was asked: a
    /// sentence saying why. It is asked again at the next use.
    Refused(String),
    /// This computer has no store to seal with for this user.
    Unavailable,
}

/// Told each time a seal's [`SealStanding`] moves.
pub type StandingMoved = std::sync::Arc<dyn Fn() + Send + Sync>;

pub trait SecretSeal: Send + Sync {
    /// Where it stands. Never waits on the OS's store: a seal whose key is
    /// read from one says so until a seal or an unseal has read it.
    fn standing(&self) -> SealStanding;

    /// Has `moved` told each time [`standing`] moves on its own, such as a
    /// key read that the user answered, one telling at a time, the last
    /// always where the standing ended. A seal whose standing never moves
    /// keeps nothing.
    ///
    /// [`standing`]: SecretSeal::standing
    fn when_standing_moves(&self, moved: StandingMoved) {
        let _ = moved;
    }

    /// `plain`, sealed. Waits for the OS's store at most [`KEY_PATIENCE`],
    /// then fails with [`SealError::Waiting`].
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, SealError>;

    /// What `sealed` holds, waiting as [`seal`] does.
    ///
    /// [`seal`]: SecretSeal::seal
    fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>, SealError>;
}

/// No store: nothing can be sealed or unsealed.
#[derive(Debug, Clone, Copy, Default)]
pub struct Unavailable;

impl SecretSeal for Unavailable {
    fn standing(&self) -> SealStanding {
        SealStanding::Unavailable
    }

    fn seal(&self, _plain: &[u8]) -> Result<Vec<u8>, SealError> {
        Err(SealError::Unavailable)
    }

    fn unseal(&self, _sealed: &[u8]) -> Result<Vec<u8>, SealError> {
        Err(SealError::Unavailable)
    }
}

/// The length of a [`KeySeal`] key.
pub const KEY_LEN: usize = 32;

/// The first byte of what a [`KeySeal`] seals, so a later format can be told
/// apart.
const KEY_SEAL_VERSION: u8 = 1;
const NONCE_LEN: usize = 24;

/// XChaCha20-Poly1305 under one 256-bit key: `[version][nonce][sealed]`,
/// with a random nonce for every value. Its `Debug` never prints the key.
pub struct KeySeal {
    cipher: XChaCha20Poly1305,
}

impl KeySeal {
    pub fn new(key: &[u8; KEY_LEN]) -> Self {
        Self {
            cipher: XChaCha20Poly1305::new(Key::from_slice(key)),
        }
    }

    /// A new random key.
    pub fn random_key() -> Result<[u8; KEY_LEN], SealError> {
        let mut key = [0u8; KEY_LEN];
        getrandom::fill(&mut key)
            .map_err(|err| SealError::Failed(format!("the OS gave no random bytes: {err}")))?;
        Ok(key)
    }

    /// The key in `stored`, when it is one.
    pub fn from_stored(stored: &[u8]) -> Option<Self> {
        let key: &[u8; KEY_LEN] = stored.try_into().ok()?;
        Some(Self::new(key))
    }
}

impl fmt::Debug for KeySeal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeySeal(..)")
    }
}

impl SecretSeal for KeySeal {
    fn standing(&self) -> SealStanding {
        SealStanding::Ready
    }

    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, SealError> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce)
            .map_err(|err| SealError::Failed(format!("the OS gave no random bytes: {err}")))?;
        let sealed = self
            .cipher
            .encrypt(XNonce::from_slice(&nonce), plain)
            .map_err(|_| SealError::Failed("the value could not be sealed".into()))?;
        let mut out = Vec::with_capacity(1 + NONCE_LEN + sealed.len());
        out.push(KEY_SEAL_VERSION);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>, SealError> {
        let not_ours = || SealError::Failed("the value was not sealed with this key".into());
        let (&version, rest) = sealed.split_first().ok_or_else(not_ours)?;
        if version != KEY_SEAL_VERSION || rest.len() < NONCE_LEN {
            return Err(not_ours());
        }
        let (nonce, body) = rest.split_at(NONCE_LEN);
        self.cipher
            .decrypt(XNonce::from_slice(nonce), body)
            .map_err(|_| not_ours())
    }
}

#[cfg(test)]
mod tests;
