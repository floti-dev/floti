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

    /// An SSH server answered, and it and the app have no algorithm in common,
    /// as with a server whose only key is RSA. `reason` names what it offered.
    #[error("the SSH server at {at} is too old to connect to: {reason}")]
    NoCommonAlgorithm { at: String, reason: String },

    /// The SSH server answered the login, and does not accept the phone's key
    /// for that user. `host_key` is the key the server proved, as OpenSSH
    /// writes one, for the login that adds the phone's key and the connection
    /// after it to be held to, and `fingerprint` is the same key as
    /// `ssh-keygen -l` writes it.
    #[error("{at} does not accept this phone's SSH key")]
    SshKeyRefused {
        at: String,
        host_key: String,
        fingerprint: String,
    },

    /// The SSH server proved another key than the pinned one. Nothing was
    /// authenticated to it.
    #[error("the SSH server at {at} holds another key ({offered}) than the pinned one ({pinned})")]
    SshHostKeyChanged {
        at: String,
        pinned: String,
        offered: String,
    },

    /// Nothing answered at the address the user gave, and the way there from
    /// anywhere leads to another SSH server than the pinned one: the port the
    /// host passes it on to is not that server's. Nothing was authenticated
    /// to it.
    #[error(
        "{at} could not be reached, and the SSH port in Floti's settings there leads to another server"
    )]
    RouteElsewhere { at: String },

    /// That computer has no `floti` on the login's PATH, nor where the install
    /// scripts put it.
    #[error("floti was not found on {at}")]
    FlotiNotFound { at: String },

    /// `floti connect` ran and no host is running there.
    #[error("no Floti host is running on {at}")]
    NoHostRunning { at: String },

    /// The Floti host holds another key than the pinned one, or did not prove
    /// it. A host that only ended the connection, as one restarting does, is
    /// [`Failed`](Self::Failed). `offered` is the key it is known by now, where
    /// it said so. It has not proven that one either, and nothing is held to it.
    #[error("the Floti host on {at} did not prove the pinned key ({pinned})")]
    HostKeyChanged {
        at: String,
        pinned: String,
        offered: Option<String>,
    },

    /// The host and the app speak versions of the protocol that do not fit.
    #[error("{reason}")]
    VersionMismatch {
        at: String,
        reason: String,
        update: OutOfDate,
    },

    /// The host does not know the phone, or has removed it: it takes a new code
    /// to be let in.
    #[error("{at} does not let this phone in")]
    NotLetIn { at: String },

    /// The code was used by another phone, is too old or was ended.
    #[error("the code was used or is too old")]
    CodeSpent { at: String },

    /// The host has as many connections as it takes. It may let the phone in at
    /// another try.
    #[error("{at} has as many connections as it takes")]
    HostFull { at: String },

    /// The phone's keystore did not sign.
    #[error("the phone's SSH key could not sign: {reason}")]
    SigningFailed { reason: String },

    /// What the app passed is not usable, such as a key that does not parse.
    #[error("{reason}")]
    InvalidOptions { reason: String },

    /// The app closed the connection before it was made.
    #[error("the connection to {at} was closed")]
    Closed { at: String },

    /// Anything else.
    #[error("the connection to {at} failed: {reason}")]
    Failed { at: String, reason: String },
}

/// Why a text could not be read as a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum CodeError {
    #[error("this is not a Floti code")]
    NotACode,

    /// It was made by a Floti newer than the app.
    #[error("this code is from a newer Floti")]
    Newer,
}

/// Why the phone's key was not added to a computer. No variant says anything
/// of the password.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum AddKeyError {
    /// The server took the password and refused it.
    #[error("{at} did not accept that password")]
    WrongPassword { at: String },

    /// The server lets nobody in by a password alone. One with a second
    /// factor does not either.
    #[error("{at} takes no password over SSH")]
    NoPassword { at: String },

    /// The login worked and the key could not be written.
    #[error("the key could not be added on {at}: {reason}")]
    NotAdded { at: String, reason: String },

    /// It came to no login, for what would end a connection too. A server that
    /// proved another key than the one it is held to was sent no password.
    #[error("{error}")]
    NotConnected { error: ConnectError },
}

impl From<ConnectError> for AddKeyError {
    fn from(error: ConnectError) -> Self {
        Self::NotConnected { error }
    }
}

/// Which side is to be updated for the two to talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum OutOfDate {
    App,
    Host,
}

/// Why a request got no answer to use, or a subscription or stream was not
/// begun.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum RequestError {
    /// The host answered with an error, or the protocol has no such channel
    /// to ask on. `code` is the protocol's `ErrorCode`.
    #[error("{reason}")]
    Refused { code: String, reason: String },

    /// The connection is not open, or ended before the answer came.
    #[error("the connection is not open")]
    Closed,

    /// The payload is not JSON or is too large to send, or an answer has no
    /// JSON form.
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

/// What one of the app's listeners threw.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum ListenerError {
    #[error("{reason}")]
    Threw { reason: String },
}

impl From<uniffi::UnexpectedUniFFICallbackError> for ListenerError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Threw {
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
