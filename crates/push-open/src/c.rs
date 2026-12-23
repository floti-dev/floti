//! The one function an iPhone's notification extension calls, as
//! `include/floti_push_open.h` has it.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;

use crate::{Keys, open_or_newest};

/// What is asked, in JSON.
#[derive(Deserialize)]
struct Asked {
    /// The message as the relay put it in the notification: base64url.
    sealed: String,
    keys: Keys,
    /// The file that remembers what was told, which the app opens too.
    marks: PathBuf,
}

/// Opens a message and answers a [`Told`](crate::Told) in JSON, by calling
/// `answer` once with `context` before it returns. It is not called where
/// there is nothing to do: the message is from no computer of the phone's or
/// ends late what is over, or what was asked cannot be read. What it is called with is gone after it.
///
/// # Safety
///
/// `asked` points to `len` bytes that stay as they are until this returns, and
/// `answer` may be called with `context` on this thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_push_open(
    asked: *const u8,
    len: usize,
    context: *mut c_void,
    answer: Option<unsafe extern "C" fn(*mut c_void, *const u8, usize)>,
) {
    let Some(answer) = answer.filter(|_| !asked.is_null()) else {
        return;
    };
    // SAFETY: the caller says so.
    let asked = unsafe { std::slice::from_raw_parts(asked, len) };
    // A panic must not end the extension, which still has its own words to show.
    let told = catch_unwind(AssertUnwindSafe(|| told(asked)));
    if let Ok(Some(told)) = told {
        // SAFETY: the caller says so, and `told` lives until it returns.
        unsafe { answer(context, told.as_ptr(), told.len()) };
    }
}

fn told(asked: &[u8]) -> Option<Vec<u8>> {
    let Asked {
        sealed,
        keys,
        marks,
    } = serde_json::from_slice(asked).ok()?;
    let sealed = URL_SAFE_NO_PAD.decode(sealed).ok()?;
    let told = open_or_newest(&sealed, &keys, &marks).ok()??;
    serde_json::to_vec(&told).ok()
}
