//! The two keys a phone has: its SSH key, of which only the public point is
//! ever here, and its Noise device key, which the app keeps in the OS's
//! secure storage and hands over for each connection.

use floti_protocol::noise::KeyPair;
use russh::keys::ssh_key::public::{EcdsaPublicKey, KeyData};
use russh::keys::{EcdsaCurve, PublicKey};

use crate::error::KeyError;
use crate::ssh::fingerprint;

/// The line to add to `authorized_keys` on the host's computer, for the key
/// whose uncompressed public point (`0x04 || x || y`) is `public_point`.
#[uniffi::export]
pub fn authorized_key(public_point: &[u8], comment: &str) -> Result<String, KeyError> {
    let mut key = ssh_public_key(public_point)?;
    key.set_comment(comment);
    key.to_openssh().map_err(|_| KeyError::NotAPublicPoint)
}

/// The phone's SSH key as `ssh-keygen -l` names it on the host's computer.
#[uniffi::export]
pub fn key_fingerprint(public_point: &[u8]) -> Result<String, KeyError> {
    Ok(fingerprint(&ssh_public_key(public_point)?))
}

/// A new Noise device key, for the app to keep in the OS's secure storage.
#[uniffi::export]
pub fn new_device_key() -> Result<Vec<u8>, KeyError> {
    let pair = KeyPair::generate().map_err(|err| KeyError::NotMade {
        reason: err.to_string(),
    })?;
    Ok(pair.private().expose_secret().to_vec())
}

/// The SSH public key at `point`, uncompressed, on P-256.
pub(crate) fn ssh_public_key(point: &[u8]) -> Result<PublicKey, KeyError> {
    let key = EcdsaPublicKey::from_sec1_bytes(point).map_err(|_| KeyError::NotAPublicPoint)?;
    if key.curve() != EcdsaCurve::NistP256 {
        return Err(KeyError::NotAPublicPoint);
    }
    Ok(KeyData::Ecdsa(key).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_public_point_is_an_authorized_keys_line() {
        let point = p256::ecdsa::SigningKey::from_slice(&[7; 32])
            .unwrap()
            .verifying_key()
            .to_sec1_point(false);
        let line = authorized_key(point.as_bytes(), "my phone").unwrap();
        assert!(line.starts_with("ecdsa-sha2-nistp256 "), "{line}");
        assert!(line.ends_with(" my phone"), "{line}");
        let read: PublicKey = line.parse().unwrap();
        assert_eq!(
            read.key_data(),
            ssh_public_key(point.as_bytes()).unwrap().key_data()
        );
        // `ssh-keygen -l` on that line answers the same.
        assert_eq!(
            key_fingerprint(point.as_bytes()).unwrap(),
            "SHA256:ZV2bFitY8/5t39DITy20N/r8HKhvJ0slnPrrTbvzAcQ"
        );
    }

    #[test]
    fn bytes_that_are_not_a_p256_point_are_refused() {
        for bytes in [&[][..], &[4; 64], &[4; 97]] {
            assert_eq!(authorized_key(bytes, ""), Err(KeyError::NotAPublicPoint));
        }
    }
}
