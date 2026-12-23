//! The code that adds a phone: what the host shows as a QR code and as text,
//! and the phone reads.
//!
//! It is [`PREFIX`] and then base64url, without padding, of:
//!
//! - the public key the host's end of the route proves, 32 bytes,
//! - the key the host proves in the Noise handshake, 32 bytes,
//! - the secret that lets one phone in, 32 bytes,
//! - each relay the host may be joined to: the length of its URL in bytes, as
//!   two bytes with the high one first, and the URL. There are none when they
//!   are the public ones both ends know, so the QR code stays small.
//!
//! The secret works once (`phones:code`). What is left is what the phone
//! reaches the host by from then on.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use thiserror::Error;
use zeroize::Zeroize;

use crate::noise::{KEY_LEN, PublicKey};

/// What a code starts with: the format and its version.
pub const PREFIX: &str = "floti:1:";

/// The length of a code's secret.
pub const CODE_SECRET_LEN: usize = 32;

/// The longest text read as a code.
const TEXT_MAX: usize = 4096;

/// What a code says. The secret is wiped when it is dropped, and never
/// printed.
#[derive(Clone, PartialEq, Eq)]
pub struct PhoneCode {
    /// The public key the host's end of the route proves.
    pub endpoint: [u8; 32],
    /// The key the phone pins for the host.
    pub host: PublicKey,
    pub secret: [u8; CODE_SECRET_LEN],
    /// The URLs of the relays the host may be joined to, or none for the
    /// public ones.
    pub relays: Vec<String>,
}

/// Why a text is not a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BadPhoneCode {
    #[error("this is not a Floti code")]
    NotOne,
    /// Made by a host newer than this program.
    #[error("this code is from a newer Floti")]
    Newer,
}

impl PhoneCode {
    /// The code as text.
    pub fn text(&self) -> String {
        let mut bytes = [&self.endpoint[..], self.host.as_bytes(), &self.secret].concat();
        for relay in &self.relays {
            // No URL is that long. One that is comes out as no code at all.
            let len = u16::try_from(relay.len()).unwrap_or(0);
            bytes.extend_from_slice(&len.to_be_bytes());
            bytes.extend_from_slice(relay.as_bytes());
        }
        let text = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(&bytes));
        bytes.zeroize();
        text
    }

    /// The code `text` is. White space anywhere in it is passed over: one
    /// copied from a terminal has it where the line broke.
    pub fn parse(text: &str) -> Result<Self, BadPhoneCode> {
        if text.len() > TEXT_MAX {
            return Err(BadPhoneCode::NotOne);
        }
        let mut text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let code = Self::read(&text);
        text.zeroize();
        code
    }

    fn read(text: &str) -> Result<Self, BadPhoneCode> {
        let Some(encoded) = text.strip_prefix(PREFIX) else {
            return Err(if is_newer(text) {
                BadPhoneCode::Newer
            } else {
                BadPhoneCode::NotOne
            });
        };
        let mut bytes = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| BadPhoneCode::NotOne)?;
        let code = Self::from_bytes(&bytes).ok_or(BadPhoneCode::NotOne);
        bytes.zeroize();
        code
    }

    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (endpoint, rest) = bytes.split_first_chunk()?;
        let (host, rest) = rest.split_first_chunk::<KEY_LEN>()?;
        let (secret, mut rest) = rest.split_first_chunk()?;
        let mut relays = Vec::new();
        while !rest.is_empty() {
            let (len, after) = rest.split_first_chunk()?;
            let len = usize::from(u16::from_be_bytes(*len));
            let (relay, after) = after.split_at_checked(len)?;
            if relay.is_empty() {
                return None;
            }
            relays.push(String::from_utf8(relay.to_vec()).ok()?);
            rest = after;
        }
        Some(Self {
            endpoint: *endpoint,
            host: PublicKey::from_bytes(*host),
            secret: *secret,
            relays,
        })
    }
}

/// Whether `text` starts as a code of a later version does.
fn is_newer(text: &str) -> bool {
    text.strip_prefix("floti:")
        .and_then(|rest| rest.split_once(':'))
        .and_then(|(version, _)| version.parse::<u32>().ok())
        .is_some_and(|version| version > 1)
}

impl Drop for PhoneCode {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

impl fmt::Debug for PhoneCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PhoneCode(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(relays: &[&str]) -> PhoneCode {
        PhoneCode {
            endpoint: [1; 32],
            host: PublicKey::from_bytes([2; 32]),
            secret: [3; 32],
            relays: relays.iter().map(|relay| (*relay).to_owned()).collect(),
        }
    }

    #[test]
    fn a_code_reads_back_whole_also_with_the_line_breaks_of_a_terminal() {
        for relays in [
            &[][..],
            &["https://relay.example/"],
            &["https://a.example", "http://10.0.0.4:3340"],
        ] {
            let code = code(relays);
            let text = code.text();
            assert_eq!(PhoneCode::parse(&text).as_ref(), Ok(&code));
            let broken = format!("  {}\r\n {}\n", &text[..60], &text[60..]);
            assert_eq!(PhoneCode::parse(&broken).as_ref(), Ok(&code));
        }
    }

    #[test]
    fn one_with_the_public_relays_is_as_short_as_its_three_keys() {
        // What a QR code of 45 modules a side holds is 154 bytes.
        let text = code(&[]).text();
        assert_eq!(text.len(), PREFIX.len() + 128);
        assert!(text.starts_with("floti:1:AQEB"), "the text is fixed");
    }

    #[test]
    fn anything_else_is_not_a_code() {
        let whole = code(&["https://relay.example/"]).text();
        let short = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode([1; 95]));
        let empty_relay = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode([0; 98]));
        let long = format!("{PREFIX}{}", "A".repeat(TEXT_MAX));
        for text in [
            "",
            "https://floti.dev",
            "floti:0:AAAA",
            PREFIX,
            &whole[8..],
            &whole[..whole.len() - 4],
            &format!("{whole}="),
            &format!("{PREFIX}not base64!"),
            &short,
            &empty_relay,
            &long,
        ] {
            assert_eq!(PhoneCode::parse(text), Err(BadPhoneCode::NotOne), "{text}");
        }
        assert_eq!(PhoneCode::parse("floti:2:AAAA"), Err(BadPhoneCode::Newer));
    }

    #[test]
    fn a_code_prints_nothing_of_itself() {
        assert_eq!(format!("{:?}", code(&["https://r"])), "PhoneCode(..)");
    }
}
