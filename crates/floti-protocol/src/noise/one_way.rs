//! One sealed message to a reader who is not there to answer.
//!
//! The pattern is [`ONE_WAY_PATTERN`]: each side knows the other's key
//! beforehand. The sender's own key is mixed in, so what opens was made by
//! whoever holds it, and only the reader's private key opens it. Nothing here
//! stops the same message from being handed on twice: what is inside has to
//! say which one it is.

use snow::Builder;
use snow::params::NoiseParams;

use super::keys::{KEY_LEN, KeyPair, PublicKey};
use super::{MAX_MESSAGE_LEN, NoiseError, TAG_LEN, library};

/// The Noise protocol name: K, Curve25519, ChaCha20-Poly1305, BLAKE2s.
pub const ONE_WAY_PATTERN: &str = "Noise_K_25519_ChaChaPoly_BLAKE2s";

/// What sealing adds: a fresh public key and a tag.
pub const ONE_WAY_OVERHEAD: usize = KEY_LEN + TAG_LEN;

fn builder<'a>(
    own: &'a KeyPair,
    other: &'a PublicKey,
    prologue: &'a [u8],
) -> Result<Builder<'a>, NoiseError> {
    let params: NoiseParams = ONE_WAY_PATTERN.parse().map_err(library)?;
    Builder::new(params)
        .local_private_key(own.private().expose_secret())
        .and_then(|builder| builder.remote_public_key(other.as_bytes()))
        .and_then(|builder| builder.prologue(prologue))
        .map_err(library)
}

/// Seals `plaintext` from `sender` so that only `reader` opens it.
pub(crate) fn seal_one_way(
    sender: &KeyPair,
    reader: &PublicKey,
    prologue: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, NoiseError> {
    let mut state = builder(sender, reader, prologue)?
        .build_initiator()
        .map_err(library)?;
    let mut sealed = vec![0; plaintext.len() + ONE_WAY_OVERHEAD];
    let len = state
        .write_message(plaintext, &mut sealed)
        .map_err(library)?;
    sealed.truncate(len);
    Ok(sealed)
}

/// Opens what `sender` sealed for `reader`. Anything else is
/// [`NoiseError::Unauthenticated`].
pub(crate) fn open_one_way(
    reader: &KeyPair,
    sender: &PublicKey,
    prologue: &[u8],
    sealed: &[u8],
) -> Result<Vec<u8>, NoiseError> {
    if sealed.len() < ONE_WAY_OVERHEAD || sealed.len() > MAX_MESSAGE_LEN {
        return Err(NoiseError::Unauthenticated);
    }
    let mut state = builder(reader, sender, prologue)?
        .build_responder()
        .map_err(library)?;
    let mut plaintext = vec![0; sealed.len()];
    let len = state
        .read_message(sealed, &mut plaintext)
        .map_err(|_| NoiseError::Unauthenticated)?;
    plaintext.truncate(len);
    Ok(plaintext)
}
