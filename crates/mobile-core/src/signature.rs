//! An ECDSA signature as an OS keystore makes it, turned into the one SSH
//! sends.
//!
//! Android Keystore and the Secure Enclave both answer with DER, X9.62's
//! `SEQUENCE { INTEGER r, INTEGER s }`. SSH (RFC 5656, 3.1.2) wants `mpint r`
//! then `mpint s`. A DER INTEGER's bytes and an mpint's are both big-endian
//! two's complement, so a positive number whose top bit is set starts with a
//! zero byte in either; only the framing around them differs.

use thiserror::Error;

/// The most bytes `r` or `s` has on P-256, without the sign byte.
const SCALAR_LEN: usize = 32;

const SEQUENCE: u8 = 0x30;
const INTEGER: u8 = 0x02;

/// Bytes that are not a DER signature on P-256.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the keystore's signature is not a DER ECDSA signature on P-256")]
pub struct MalformedSignature;

/// `der` as RFC 5656's `ecdsa_signature_blob`: `mpint r || mpint s`.
pub fn ssh_blob(der: &[u8]) -> Result<Vec<u8>, MalformedSignature> {
    let (body, []) = element(SEQUENCE, der)? else {
        return Err(MalformedSignature);
    };
    let (r, rest) = element(INTEGER, body)?;
    let (s, []) = element(INTEGER, rest)? else {
        return Err(MalformedSignature);
    };
    let mut blob = Vec::with_capacity(2 * (4 + 1 + SCALAR_LEN));
    put_mpint(&mut blob, r)?;
    put_mpint(&mut blob, s)?;
    Ok(blob)
}

/// The contents of the DER element `bytes` starts with, which must have
/// `tag`, and what follows it. A P-256 signature is at most 72 bytes, so a
/// length is always the short form's one byte.
fn element(tag: u8, bytes: &[u8]) -> Result<(&[u8], &[u8]), MalformedSignature> {
    match bytes {
        [found, len @ 0..=0x7f, rest @ ..] if *found == tag => rest
            .split_at_checked(usize::from(*len))
            .ok_or(MalformedSignature),
        _ => Err(MalformedSignature),
    }
}

/// Appends the DER INTEGER contents `integer` as an mpint in its shortest
/// form, whatever zero bytes a keystore put in front. Neither `r` nor `s` is
/// ever zero or negative.
fn put_mpint(out: &mut Vec<u8>, integer: &[u8]) -> Result<(), MalformedSignature> {
    if integer.first().is_none_or(|first| first & 0x80 != 0) {
        return Err(MalformedSignature);
    }
    let zeros = integer.iter().take_while(|byte| **byte == 0).count();
    let magnitude = &integer[zeros..];
    let Some(first) = magnitude.first().filter(|_| magnitude.len() <= SCALAR_LEN) else {
        return Err(MalformedSignature);
    };
    let sign = first & 0x80 != 0;
    let len = u32::try_from(magnitude.len() + usize::from(sign)).map_err(|_| MalformedSignature)?;
    out.extend_from_slice(&len.to_be_bytes());
    if sign {
        out.push(0);
    }
    out.extend_from_slice(magnitude);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A DER signature around the given INTEGER contents.
    fn der(r: &[u8], s: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        for integer in [r, s] {
            body.extend([INTEGER, u8::try_from(integer.len()).unwrap()]);
            body.extend(integer);
        }
        let mut out = vec![SEQUENCE, u8::try_from(body.len()).unwrap()];
        out.extend(body);
        out
    }

    fn mpints(r: &[u8], s: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for integer in [r, s] {
            out.extend(u32::try_from(integer.len()).unwrap().to_be_bytes());
            out.extend(integer);
        }
        out
    }

    #[test]
    fn full_length_scalars_keep_their_bytes() {
        let (r, s) = ([0x7f; 32], [0x01; 32]);
        assert_eq!(ssh_blob(&der(&r, &s)), Ok(mpints(&r, &s)));
    }

    #[test]
    fn a_scalar_with_its_high_bit_set_keeps_its_sign_byte() {
        let mut high = vec![0];
        high.extend([0xff; 32]);
        assert_eq!(
            ssh_blob(&der(&high, &[0x80 >> 1; 32])),
            Ok(mpints(&high, &[0x40; 32]))
        );
    }

    #[test]
    fn short_scalars_stay_short() {
        let short = [0x12; 31];
        assert_eq!(ssh_blob(&der(&short, &[1])), Ok(mpints(&short, &[1])));
    }

    #[test]
    fn leading_zeros_a_keystore_padded_with_are_dropped() {
        assert_eq!(
            ssh_blob(&der(&[0, 0, 0x12, 0x34], &[0, 0, 0x80])),
            Ok(mpints(&[0x12, 0x34], &[0, 0x80]))
        );
    }

    #[test]
    fn what_is_not_a_p256_signature_is_refused() {
        let good = der(&[1; 32], &[2; 32]);
        let mut trailing = good.clone();
        trailing.push(0);
        let mut wrong_tag = good.clone();
        wrong_tag[0] = 0x31;
        let mut third_integer = der(&[1], &[2]);
        third_integer.extend([INTEGER, 1, 3]);
        third_integer[1] += 3;
        let cases: [(&str, Vec<u8>); 11] = [
            ("nothing", vec![]),
            ("a tag alone", vec![SEQUENCE]),
            ("cut short", good[..good.len() - 1].to_vec()),
            ("bytes after it", trailing),
            ("another tag", wrong_tag),
            ("a third integer", third_integer),
            (
                "a long-form length",
                vec![SEQUENCE, 0x81, 6, 2, 1, 1, 2, 1, 1],
            ),
            ("an empty integer", der(&[], &[1])),
            ("a zero", der(&[1], &[0])),
            ("a negative number", der(&[0x80], &[1])),
            ("33 bytes", der(&[1; 33], &[1])),
        ];
        for (what, bytes) in cases {
            assert_eq!(ssh_blob(&bytes), Err(MalformedSignature), "{what}");
        }
    }
}
