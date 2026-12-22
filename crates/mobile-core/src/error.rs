//! What can go wrong, each its own variant so the app can say what to do. No
//! variant carries key material: a host key is named by its fingerprint.
//!
//! A field is never called `message`: these become JavaScript errors, which
//! have one already.

/// Why a connection could not be made. `at` is the host as the user added it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum ConnectError {
    /// Nothing answered as an SSH server there.
    #[error("{at} could not be reached: {reason}")]
    Unreachable { at: String, reason: String },

    /// The SSH server does not accept the phone's key for that user.
    #[error("{at} does not accept this phone's SSH key")]
    SshKeyRefused { at: String },

    /// The SSH server proved another key than the pinned one. Nothing was
    /// authenticated to it.
    #[error("the SSH server at {at} holds another key ({offered}) than the pinned one ({pinned})")]
    SshHostKeyChanged {
        at: String,
        pinned: String,
        offered: String,
    },

    /// The login on that computer finds no `floti`.
    #[error("floti was not found on {at}")]
    FlotiNotFound { at: String },

    /// `floti connect` ran and no host is running there.
    #[error("no Floti host is running on {at}")]
    NoHostRunning { at: String },

    /// The Floti host did not prove the pinned key.
    #[error("the Floti host on {at} did not prove the pinned key ({pinned})")]
    HostKeyChanged { at: String, pinned: String },

    /// The host and the app speak versions of the protocol that do not fit.
    #[error("{reason}")]
    VersionMismatch { at: String, reason: String },

    /// The phone's keystore did not sign.
    #[error("the phone's SSH key could not sign: {reason}")]
    SigningFailed { reason: String },

    /// What the app passed is not usable, such as a key that does not parse.
    #[error("{reason}")]
    InvalidOptions { reason: String },

    /// Anything else.
    #[error("the connection to {at} failed: {reason}")]
    Failed { at: String, reason: String },
}

/// Why a request got no answer to use.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum RequestError {
    /// The host answered with an error. `code` is the protocol's `ErrorCode`.
    #[error("{reason}")]
    Refused { code: String, reason: String },

    /// The connection ended before the answer came.
    #[error("the connection is closed")]
    Closed,

    /// The payload is not JSON, or an answer has no JSON form.
    #[error("{reason}")]
    BadPayload { reason: String },
}

/// Why the keystore did not sign, as the app's [`SshSigner`](crate::SshSigner)
/// says it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum SignError {
    #[error("{reason}")]
    Keystore { reason: String },
}

impl From<uniffi::UnexpectedUniFFICallbackError> for SignError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Keystore {
            reason: error.reason,
        }
    }
}

/// Why a key could not be made or read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum KeyError {
    #[error("not a P-256 public key: expected 65 bytes, 0x04 then x and y")]
    NotAPublicPoint,

    #[error("a new key could not be made: {reason}")]
    NotMade { reason: String },
}
