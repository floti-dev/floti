//! The host name macOS and Linux keep.

use super::named;

/// What `gethostname` answers.
pub fn host_name() -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: the call writes at most the length it is given into `buffer`,
    // which is alive for it.
    if unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } != 0 {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0)?;
    named(std::str::from_utf8(&buffer[..end]).ok()?)
}
