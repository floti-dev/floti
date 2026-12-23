//! [`push`](crate::push), as the app's Kotlin calls it (`dev.floti.push`),
//! where there may be no JavaScript.
//!
//! These few functions are JNI by hand. The bindings the app has are generated
//! for JavaScript, and Kotlin's beside them would share one table of callbacks
//! for each trait: whichever was set last would be called for both. What is
//! more than a word crosses as JSON, in UTF-8.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use jni::errors::{Result as JniResult, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass, JObject, JString};
use jni::refs::Global;
use jni::{Env, EnvUnowned, JValue, JavaVM, jni_mangle, jni_sig, jni_str};
use serde::de::DeserializeOwned;

use crate::connection::RUNTIME;
use crate::error::SignError;
use crate::push::{self, Ask, Kept, Keys};
use crate::ssh::SshSigner;

/// How long carrying an answer may take. The work has about a minute, and its
/// notification is to say how it went before that ends.
const PATIENCE: Duration = Duration::from_secs(45);

/// The phone's keystore (`Signer` in Kotlin), asked with no JavaScript between.
struct Keystore(Arc<Global<JObject<'static>>>);

#[async_trait::async_trait]
impl SshSigner for Keystore {
    async fn sign(&self, data: Vec<u8>) -> Result<Vec<u8>, SignError> {
        let signer = Arc::clone(&self.0);
        // Secure hardware can take a good part of a second.
        let signing = RUNTIME.spawn_blocking(move || {
            JavaVM::singleton()?.attach_current_thread(|env: &mut Env| {
                let signed = sign_with(env, signer.as_obj(), &data);
                // What it throws is no longer pending on this thread.
                env.exception_catch()?;
                signed
            })
        });
        match signing.await {
            Ok(Ok(signature)) => Ok(signature),
            Ok(Err(error)) => Err(refused(&error)),
            Err(error) => Err(refused(&error)),
        }
    }
}

fn sign_with(env: &mut Env, signer: &JObject<'static>, data: &[u8]) -> JniResult<Vec<u8>> {
    let data = env.byte_array_from_slice(data)?;
    let signed = env.call_method(
        signer,
        jni_str!("sign"),
        jni_sig!((data: jbyte[]) -> jbyte[]),
        &[JValue::Object(&data)],
    )?;
    let signed = env.cast_local::<JByteArray>(signed.l()?)?;
    env.convert_byte_array(&signed)
}

fn refused(error: &dyn std::error::Error) -> SignError {
    SignError::Keystore {
        reason: error.to_string(),
    }
}

/// What Kotlin wrote, or `None` for what cannot be read. The reason is not
/// said: it may repeat what was written.
fn read<T: DeserializeOwned>(env: &Env, json: &JByteArray) -> JniResult<Option<T>> {
    Ok(serde_json::from_slice(&env.convert_byte_array(json)?).ok())
}

/// A new pair for messages alone: its private half, then its public one. Null
/// when none could be made.
#[jni_mangle("dev.floti.push.Core")]
pub fn new_key<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>) -> JByteArray<'local> {
    env.with_env(|env| -> JniResult<JByteArray<'local>> {
        match push::new_key() {
            Ok(key) => env.byte_array_from_slice(&key),
            Err(_) => Ok(JByteArray::default()),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Opens a message and answers what to do, a `Told`. Null is for nothing, as
/// for one that is from no computer of the phone's. `page` is the session on the
/// screen, `host/session`, or empty, and counts only while the app is in `front`.
#[jni_mangle("dev.floti.push.Core")]
pub fn open<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    sealed: JByteArray<'local>,
    kept: JByteArray<'local>,
    marks: JString<'local>,
    front: bool,
    page: JString<'local>,
) -> JByteArray<'local> {
    env.with_env(|env| -> JniResult<JByteArray<'local>> {
        let sealed = env.convert_byte_array(&sealed)?;
        let marks = PathBuf::from(marks.try_to_string(env)?);
        let page = page.try_to_string(env)?;
        let front = front.then_some(page.as_str());
        let told = read::<Keys>(env, &kept)?
            .and_then(|keys| push::open(&sealed, &keys, &marks, front).ok()?)
            .and_then(|told| serde_json::to_vec(&told).ok());
        match told {
            Some(told) => env.byte_array_from_slice(&told),
            None => Ok(JByteArray::default()),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Carries an `Ask` to a host and answers an `Outcome`, once it is known: call
/// it on a thread that may wait. Null is for what could not be read.
#[jni_mangle("dev.floti.push.Core")]
pub fn send<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    signer: JObject<'local>,
    kept: JByteArray<'local>,
    host: JString<'local>,
    ask: JByteArray<'local>,
) -> JByteArray<'local> {
    env.with_env(|env| -> JniResult<JByteArray<'local>> {
        let host = host.try_to_string(env)?;
        let (Some(kept), Some(ask)) = (read::<Kept>(env, &kept)?, read::<Ask>(env, &ask)?) else {
            return Ok(JByteArray::default());
        };
        let keystore = Keystore(Arc::new(env.new_global_ref(&signer)?));
        let keystore: Arc<dyn SshSigner> = Arc::new(keystore);
        let outcome = RUNTIME.block_on(push::send(&kept, &host, &ask, &keystore, PATIENCE));
        let outcome = serde_json::to_vec(&outcome).unwrap_or_default();
        env.byte_array_from_slice(&outcome)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
