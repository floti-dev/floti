//! One random 256-bit key in a Keychain item Floti owns, made the first time
//! a value is sealed, and [`KeySeal`] under it.
//!
//! The item is a generic password named by the host's [`StoreEntry`]:
//! service `Floti`, account `plugin-secrets-key` for the installed host, and
//! an account tagged with its data folder for a host whose folder was moved.
//!
//! The item is read through a [`KeyOpener`], the first time a value is
//! sealed or unsealed and never as the host starts: macOS asks the user
//! before it gives the item to a `floti` it has not been told to trust, which
//! is every update of an ad-hoc signed one, and has been seen to start that
//! prompt without ever drawing it. A prompt denied or closed refuses the key
//! with the reason, and the next use asks again.

use security_framework::base::Error;
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

use super::{
    KEY_PATIENCE, KeyOpener, KeySeal, SealError, SealStanding, SecretSeal, StandingMoved,
    StoreEntry,
};

/// `errSecItemNotFound`: the Keychain has no such item.
const ITEM_NOT_FOUND: i32 = -25300;
/// `errSecUserCanceled`: the user closed the prompt or chose Deny.
const USER_CANCELED: i32 = -128;
/// `errSecAuthFailed`: the password typed into the prompt was not taken.
const AUTH_FAILED: i32 = -25293;
/// `errSecInteractionNotAllowed`: macOS could not show the prompt.
const INTERACTION_NOT_ALLOWED: i32 = -25308;

/// What a use says while the Keychain waits on the user.
const WAITING: &str = "Floti is waiting for keychain permission. Look for the macOS prompt \
asking for your password so floti can use \"Floti\" in your keychain, and choose Always Allow.";

/// What follows every refusal.
const ASKS_AGAIN: &str = "Floti asks again the next time a secret is used.";

#[derive(Debug)]
pub struct Native(KeyOpener);

impl Native {
    pub fn new(entry: StoreEntry) -> Self {
        Self(KeyOpener::new(
            move || read_or_make_key(&entry),
            WAITING,
            KEY_PATIENCE,
        ))
    }
}

/// The key in the Keychain item `entry` names, made and stored there first
/// if there is none. Blocks for as long as the Keychain takes.
fn read_or_make_key(entry: &StoreEntry) -> Result<KeySeal, SealError> {
    let service = entry.keychain_service();
    let account = entry.keychain_account();
    match get_generic_password(service, &account) {
        Ok(stored) => KeySeal::from_stored(&stored).ok_or_else(|| {
            SealError::Refused(format!(
                "Floti's key in the keychain is not a key. {ASKS_AGAIN}"
            ))
        }),
        Err(err) if err.code() == ITEM_NOT_FOUND => {
            let made = KeySeal::random_key()?;
            set_generic_password(service, &account, &made).map_err(refused)?;
            Ok(KeySeal::new(&made))
        }
        Err(err) => Err(refused(err)),
    }
}

/// The refusal `err` is, in a sentence.
fn refused(err: Error) -> SealError {
    let why = match err.code() {
        USER_CANCELED | AUTH_FAILED => {
            "macOS did not give Floti its key in the keychain: the prompt was denied or closed."
                .to_owned()
        }
        INTERACTION_NOT_ALLOWED => "macOS could not show the keychain prompt: nobody is signed \
in at this Mac's screen, or the keychain is locked."
            .to_owned(),
        _ => format!("the macOS keychain would not give Floti its key: {err}."),
    };
    SealError::Refused(format!("{why} {ASKS_AGAIN}"))
}

/// Deletes the Keychain item `entry` names, for `floti uninstall --purge`,
/// and answers whether there was one.
pub fn remove_entry(entry: &StoreEntry) -> Result<bool, String> {
    match delete_generic_password(entry.keychain_service(), &entry.keychain_account()) {
        Ok(()) => Ok(true),
        Err(err) if err.code() == ITEM_NOT_FOUND => Ok(false),
        Err(err) => Err(format!("the Keychain would not delete Floti's key: {err}")),
    }
}

impl SecretSeal for Native {
    fn standing(&self) -> SealStanding {
        self.0.standing()
    }

    fn when_standing_moves(&self, moved: StandingMoved) {
        self.0.when_standing_moves(moved);
    }

    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, SealError> {
        self.0.seal(plain)
    }

    fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>, SealError> {
        self.0.unseal(sealed)
    }
}
