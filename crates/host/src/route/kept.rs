//! What the host keeps of its address: the private half of its key, and the
//! secret.

use std::fmt;
use std::path::Path;

use zeroize::Zeroize;

use crate::platform::private_files::{Native, PrivateFiles};
use crate::{Error, Result};

const LEN: usize = 32;

/// Wiped when it is dropped, and never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Kept {
    pub key: [u8; LEN],
    pub secret: [u8; LEN],
}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Kept(..)")
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.key.zeroize();
        self.secret.zeroize();
    }
}

impl Kept {
    fn make() -> Result<Self> {
        let mut made = Self {
            key: [0; LEN],
            secret: [0; LEN],
        };
        getrandom::fill(&mut made.key)
            .and_then(|()| getrandom::fill(&mut made.secret))
            .map_err(|err| Error::Refused(format!("A new address could not be made: {err}.")))?;
        Ok(made)
    }

    /// What the file at `path` holds, made there first when there is none.
    pub fn load_or_make(path: &Path) -> Result<Self> {
        let Some(mut bytes) = Native.read(path)? else {
            return Self::replace(path);
        };
        let halves = bytes
            .split_first_chunk::<LEN>()
            .and_then(|(key, secret)| Some((*key, <[u8; LEN]>::try_from(secret).ok()?)));
        bytes.zeroize();
        let (key, secret) = halves.ok_or_else(|| {
            Error::Refused(format!(
                "{} does not hold this computer's address. New address makes another.",
                path.display()
            ))
        })?;
        Ok(Self { key, secret })
    }

    /// Makes another and keeps it at `path` in place of what is there.
    pub fn replace(path: &Path) -> Result<Self> {
        Self::make()?.written(path)
    }

    /// The same key with another secret, kept at `path` in place of this.
    pub fn with_new_secret(&self, path: &Path) -> Result<Self> {
        let mut made = Self::make()?;
        made.key = self.key;
        made.written(path)
    }

    fn written(self, path: &Path) -> Result<Self> {
        let mut bytes = [self.key, self.secret].concat();
        let written = Native.write(path, &bytes);
        bytes.zeroize();
        written.map(|()| self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn an_address_is_made_once_read_back_owner_only_and_replaced() {
        let dirs = TestDirs::new();
        let path = dirs.data.join("a route.key");
        let made = Kept::load_or_make(&path).unwrap();
        assert!(Kept::load_or_make(&path).unwrap() == made);
        assert!(Native.owner_only(&path).unwrap());

        let next = made.with_new_secret(&path).unwrap();
        assert!(next.key == made.key && next.secret != made.secret);
        assert!(Kept::load_or_make(&path).unwrap() == next);
        assert_eq!(format!("{next:?}"), "Kept(..)");
    }

    #[test]
    fn a_file_that_is_not_one_is_said_and_left_until_it_is_replaced() {
        let dirs = TestDirs::new();
        let path = dirs.data.join("route.key");
        for bytes in [&b""[..], &[1; 63], &[1; 65]] {
            std::fs::write(&path, bytes).unwrap();
            let err = Kept::load_or_make(&path).unwrap_err().to_string();
            assert!(err.contains("does not hold"), "{err}");
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        Kept::replace(&path).unwrap();
        Kept::load_or_make(&path).unwrap();
    }
}
