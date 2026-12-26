//! SHA-256: the hash every config write is checked against, and the one
//! `floti update` checks each download against.
//!
//! The hash is over the bytes on disk and goes to clients as lowercase hex,
//! the same digest today's app sends, so a hash a client read from either
//! matches. The hashing is ring's, which the host's TLS already links: it
//! hashes a whole floti as fast in a test build as in a release.
//! [`Sha256`] takes the bytes in pieces, for a file hashed while it
//! downloads; [`digest`] is the same over bytes held whole.

use ring::digest::{Context, SHA256};

/// The SHA-256 of `bytes`, as lowercase hex.
pub fn hex_digest(bytes: &[u8]) -> String {
    crate::agent::hex(&digest(bytes))
}

/// The SHA-256 of `bytes`.
pub fn digest(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finish()
}

/// A SHA-256 taken over bytes that arrive in pieces.
#[derive(Clone)]
pub struct Sha256(Context);

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Self(Context::new(&SHA256))
    }

    /// Takes the next piece.
    pub fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    /// The SHA-256 of every piece taken.
    pub fn finish(self) -> [u8; 32] {
        let mut out = [0u8; 32];
        out.copy_from_slice(self.0.finish().as_ref());
        out
    }

    /// [`Sha256::finish`] as lowercase hex.
    pub fn finish_hex(self) -> String {
        crate::agent::hex(&self.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digests_match_the_published_test_vectors() {
        assert_eq!(
            hex_digest(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_digest(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex_digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Either side of the length that pushes the padding into a second
        // block, and a whole block.
        for (length, expected) in [
            (
                55,
                "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318",
            ),
            (
                56,
                "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a",
            ),
            (
                64,
                "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb",
            ),
        ] {
            assert_eq!(hex_digest(&vec![b'a'; length]), expected, "{length} bytes");
        }
        assert_eq!(
            hex_digest(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn bytes_taken_in_pieces_hash_as_they_do_whole() {
        let bytes: Vec<u8> = (0..1000u32).map(|i| (i * 7 % 251) as u8).collect();
        let whole = hex_digest(&bytes);
        for piece in [1, 3, 55, 63, 64, 65, 128, 999] {
            let mut hasher = Sha256::new();
            for chunk in bytes.chunks(piece) {
                hasher.update(chunk);
            }
            assert_eq!(hasher.finish_hex(), whole, "pieces of {piece}");
        }
        assert_eq!(Sha256::new().finish_hex(), hex_digest(b""));
    }
}
