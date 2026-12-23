//! The watch, as the app's service calls it from Kotlin (`dev.floti.watch`),
//! where there may be no JavaScript.
//!
//! These few functions are JNI by hand. The bindings the app has are generated
//! for JavaScript, and Kotlin's beside them would share one table of callbacks
//! for each trait: whichever was set last would be called for both.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use jni::errors::{Result as JniResult, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass, JObject, JString};
use jni::refs::Global;
use jni::sys::jlong;
use jni::{Env, EnvUnowned, JValue, JavaVM, jni_mangle, jni_sig, jni_str};

use crate::connection::RUNTIME;
use crate::error::SignError;
use crate::ssh::SshSigner;
use crate::watch::{Kind, Note, Phone, Plan, Watch};

static WATCH: OnceLock<Watch> = OnceLock::new();

/// The `Phone` in Kotlin.
struct Kotlin(Global<JObject<'static>>);

impl Kotlin {
    /// Calls into Kotlin from any thread. What it throws is no longer pending.
    fn call<T>(
        &self,
        act: impl FnOnce(&mut Env, &JObject<'static>) -> JniResult<T>,
    ) -> JniResult<T> {
        JavaVM::singleton()?.attach_current_thread(|env: &mut Env| {
            let done = act(env, self.0.as_obj());
            env.exception_catch()?;
            done
        })
    }
}

// What Kotlin throws here it logs itself, and nothing in the watch hangs on it.
impl Phone for Kotlin {
    fn post(&self, note: Note) {
        let _ = self.call(|env, phone| {
            let host = env.new_string(&note.host)?;
            let title = env.new_string(&note.title)?;
            let body = env.new_string(&note.body)?;
            let computer = env.new_string(note.computer.as_deref().unwrap_or_default())?;
            env.call_method(
                phone,
                jni_str!("post"),
                jni_sig!((
                    host: java.lang.String,
                    session: jlong,
                    needs_you: jboolean,
                    alert: jboolean,
                    title: java.lang.String,
                    body: java.lang.String,
                    computer: java.lang.String,
                ) -> void),
                &[
                    JValue::Object(&host),
                    JValue::Long(note.session.cast_signed()),
                    JValue::Bool(note.kind == Kind::NeedsYou),
                    JValue::Bool(note.alert),
                    JValue::Object(&title),
                    JValue::Object(&body),
                    JValue::Object(&computer),
                ],
            )
            .map(drop)
        });
    }

    fn take_down(&self, host: &str, session: u64) {
        let _ = self.call(|env, phone| {
            let host = env.new_string(host)?;
            env.call_method(
                phone,
                jni_str!("takeDown"),
                jni_sig!((host: java.lang.String, session: jlong) -> void),
                &[JValue::Object(&host), JValue::Long(session.cast_signed())],
            )
            .map(drop)
        });
    }

    fn standing(&self, text: &str) {
        let _ = self.call(|env, phone| {
            let text = env.new_string(text)?;
            env.call_method(
                phone,
                jni_str!("standing"),
                jni_sig!((text: java.lang.String) -> void),
                &[JValue::Object(&text)],
            )
            .map(drop)
        });
    }

    fn awake(&self, awake: bool) {
        let _ = self.call(|env, phone| {
            env.call_method(
                phone,
                jni_str!("awake"),
                jni_sig!((awake: jboolean) -> void),
                &[JValue::Bool(awake)],
            )
            .map(drop)
        });
    }
}

/// The phone's keystore, asked with no JavaScript between.
struct Keystore(Arc<Kotlin>);

#[async_trait::async_trait]
impl SshSigner for Keystore {
    async fn sign(&self, data: Vec<u8>) -> Result<Vec<u8>, SignError> {
        let kotlin = Arc::clone(&self.0);
        // Secure hardware can take a good part of a second.
        let signing = RUNTIME.spawn_blocking(move || {
            kotlin.call(|env, phone| {
                let data = env.byte_array_from_slice(&data)?;
                let signed = env.call_method(
                    phone,
                    jni_str!("sign"),
                    jni_sig!((data: jbyte[]) -> jbyte[]),
                    &[JValue::Object(&data)],
                )?;
                let signed = env.cast_local::<JByteArray>(signed.l()?)?;
                env.convert_byte_array(&signed)
            })
        });
        match signing.await {
            Ok(Ok(signature)) => Ok(signature),
            Ok(Err(error)) => Err(refused(&error)),
            Err(error) => Err(refused(&error)),
        }
    }
}

fn refused(error: &dyn std::error::Error) -> SignError {
    SignError::Keystore {
        reason: error.to_string(),
    }
}

/// Begins the watch, once in a process, before anything else here is called.
/// `marks` is the file it keeps what it told in.
#[jni_mangle("dev.floti.watch.Core")]
pub fn start<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    phone: JObject<'local>,
    marks: JString<'local>,
) {
    env.with_env(|env| -> JniResult<()> {
        let kotlin = Arc::new(Kotlin(env.new_global_ref(&phone)?));
        let marks = PathBuf::from(marks.try_to_string(env)?);
        WATCH.get_or_init(|| {
            let keystore = Arc::new(Keystore(Arc::clone(&kotlin)));
            Watch::start(kotlin, keystore, marks)
        });
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// What to watch, as the app wrote it, or null with the switch off. False when
/// it cannot be read: nothing changes.
#[jni_mangle("dev.floti.watch.Core")]
pub fn plan<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    plan: JString<'local>,
) -> bool {
    env.with_env(|env| -> JniResult<bool> {
        let plan: Option<Plan> = if plan.is_null() {
            None
        } else {
            let Ok(plan) = serde_json::from_str(&plan.try_to_string(env)?) else {
                return Ok(false);
            };
            Some(plan)
        };
        with_watch(|watch| watch.plan(plan));
        Ok(true)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The app came to the front or went behind.
#[jni_mangle("dev.floti.watch.Core")]
pub fn front<'local>(_env: EnvUnowned<'local>, _class: JClass<'local>, front: bool) {
    with_watch(|watch| watch.front(front));
}

/// Some minutes went by.
#[jni_mangle("dev.floti.watch.Core")]
pub fn tick<'local>(_env: EnvUnowned<'local>, _class: JClass<'local>) {
    with_watch(Watch::tick);
}

/// The phone moved to another network, or has none.
#[jni_mangle("dev.floti.watch.Core")]
pub fn network<'local>(_env: EnvUnowned<'local>, _class: JClass<'local>, connected: bool) {
    with_watch(|watch| watch.network(connected));
}

/// The person has a session on the screen.
#[jni_mangle("dev.floti.watch.Core")]
pub fn opened<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    host: JString<'local>,
    session: jlong,
) {
    env.with_env(|env| -> JniResult<()> {
        let host = host.try_to_string(env)?;
        with_watch(|watch| watch.opened(host, session.cast_unsigned()));
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

fn with_watch(act: impl FnOnce(&Watch)) {
    if let Some(watch) = WATCH.get() {
        act(watch);
    }
}
