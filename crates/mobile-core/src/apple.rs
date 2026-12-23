//! [`push`](crate::push), as an iPhone app's Swift calls it
//! (`modules/push/ios`), where there may be no JavaScript. The header is
//! `include/floti_push_core.h`.
//!
//! Messages are opened by `floti-push-open`'s own C function, which this
//! library has too: the app and its notification extension keep one file of
//! what was told, and only that function keeps the newest messages in it.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

use crate::connection::RUNTIME;
use crate::error::SignError;
use crate::push::{self, Ask, Kept};
use crate::ssh::SshSigner;

pub use floti_push_open::floti_push_open;

/// How long carrying an answer may take. iOS gives about 30 seconds, and there
/// is to be time left to say how it went.
const PATIENCE: Duration = Duration::from_secs(25);

type Answer = unsafe extern "C" fn(*mut c_void, *const u8, usize);
type Sign = unsafe extern "C" fn(*const u8, usize, *mut c_void, Answer);

/// What is asked, in JSON.
#[derive(Deserialize)]
struct Asked {
    kept: Kept,
    host: String,
    ask: Ask,
}

/// The phone's SSH key, asked with no JavaScript between.
struct Keychain(Sign);

#[async_trait::async_trait]
impl SshSigner for Keychain {
    async fn sign(&self, data: Vec<u8>) -> Result<Vec<u8>, SignError> {
        let sign = self.0;
        // The Secure Enclave can take a good part of a second.
        let signing = RUNTIME.spawn_blocking(move || {
            let mut signature = Vec::new();
            let into = (&raw mut signature).cast::<c_void>();
            // SAFETY: `data` and `signature` live until it returns, and `keep`
            // takes `into` for what it is.
            unsafe { sign(data.as_ptr(), data.len(), into, keep) };
            signature
        });
        match signing.await {
            Ok(signature) if !signature.is_empty() => Ok(signature),
            Ok(_) => Err(SignError::Keystore {
                reason: "the key could not be used".to_owned(),
            }),
            Err(error) => Err(SignError::Keystore {
                reason: error.to_string(),
            }),
        }
    }
}

/// Puts a signature into the vector `into` points to.
unsafe extern "C" fn keep(into: *mut c_void, bytes: *const u8, len: usize) {
    if !bytes.is_null() {
        // SAFETY: `sign` hands on the `into` it was given, and `len` bytes.
        unsafe {
            (*into.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(bytes, len))
        };
    }
}

/// A new pair for messages alone: its private half, then its public one.
///
/// # Safety
///
/// `answer` may be called with `context` on this thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_push_new_key(context: *mut c_void, answer: Option<Answer>) {
    if let (Some(answer), Ok(Ok(key))) = (answer, catch_unwind(push::new_key)) {
        // SAFETY: the caller says so, and `key` lives until it returns.
        unsafe { answer(context, key.as_ptr(), key.len()) };
    }
}

/// Carries an answer to a host and says how it went, once it is known.
///
/// # Safety
///
/// `asked` points to `len` bytes that stay as they are until this returns,
/// `sign` may be called on any thread until then, and `answer` with `context`
/// on this one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_push_send(
    asked: *const u8,
    len: usize,
    sign: Option<Sign>,
    context: *mut c_void,
    answer: Option<Answer>,
) {
    let (Some(sign), Some(answer), false) = (sign, answer, asked.is_null()) else {
        return;
    };
    // SAFETY: the caller says so.
    let asked = unsafe { std::slice::from_raw_parts(asked, len) };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let Asked { kept, host, ask } = serde_json::from_slice(asked).ok()?;
        let keychain: Arc<dyn SshSigner> = Arc::new(Keychain(sign));
        let sending = push::send(&kept, &host, &ask, &keychain, PATIENCE);
        serde_json::to_vec(&RUNTIME.block_on(sending)).ok()
    }));
    if let Ok(Some(outcome)) = outcome {
        // SAFETY: the caller says so, and `outcome` lives until it returns.
        unsafe { answer(context, outcome.as_ptr(), outcome.len()) };
    }
}
