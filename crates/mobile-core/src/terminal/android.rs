//! A [`View`], as the Android view calls it (`dev.floti.terminal.Core`). It is
//! JNI by hand, in the library JavaScript loads: a second library would have
//! terminals of its own. A view's number is its address, which Kotlin uses on
//! one thread and never after it closed it.

use std::sync::Arc;

use jni::errors::{Result as JniResult, ThrowRuntimeExAndDefault};
use jni::objects::{JByteBuffer, JClass, JObject, JString};
use jni::refs::Global;
use jni::sys::{jboolean, jdouble, jint, jlong};
use jni::{Env, EnvUnowned, JavaVM, jni_mangle, jni_sig, jni_str};

use super::frame::Look;
use super::held::{HELD, TerminalKey};
use super::view::{View, kind_of};

/// Opens a terminal. `woken` has a `wake()`, called on any thread once there is
/// something new since the last read.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn open<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    host: JString<'local>,
    kind: jint,
    id: jlong,
    woken: JObject<'local>,
) -> jlong {
    env.with_env(|env| -> JniResult<jlong> {
        let key = TerminalKey {
            host: host.try_to_string(env)?,
            kind: kind_of(kind.cast_unsigned()),
            id: id.cast_unsigned(),
        };
        let woken = Arc::new(env.new_global_ref(&woken)?);
        let view = View::open(key, Box::new(move || wake(&woken)));
        Ok(Box::into_raw(Box::new(view)) as jlong)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Reads a frame into `into`, a direct buffer, and answers how many bytes it
/// takes: more than there is room for when it was not read.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn read<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
    top: jlong,
    rows: jint,
    into: JByteBuffer<'local>,
) -> jint {
    env.with_env(|env| -> JniResult<jint> {
        let (at, room) = (
            env.get_direct_buffer_address(&into)?,
            env.get_direct_buffer_capacity(&into)?,
        );
        let rows = u32::try_from(rows).unwrap_or(0);
        // SAFETY: Kotlin's view is open and on its one thread, and the buffer
        // has the room it says for as long as this runs.
        let took = unsafe {
            (view as *mut View)
                .as_mut()
                .map_or(0, |view| view.read_to(top, rows, at, room))
        };
        Ok(jint::try_from(took).unwrap_or(jint::MAX))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Says where a view stands, as `floti_terminal_stand` does.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn stand<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
    epoch: jlong,
    line: jlong,
) {
    env.with_env(|_env| -> JniResult<()> {
        // SAFETY: Kotlin's view is open and on its one thread.
        if let Some(view) = unsafe { (view as *const View).as_ref() } {
            view.stand(epoch.cast_unsigned(), line);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Goes on with what moves, and reads the rows that scroll as [`read`] does.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn scrolled<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
    into: JByteBuffer<'local>,
) -> jint {
    env.with_env(|env| -> JniResult<jint> {
        let (at, room) = (
            env.get_direct_buffer_address(&into)?,
            env.get_direct_buffer_capacity(&into)?,
        );
        // SAFETY: as in `read`.
        let took = unsafe {
            (view as *mut View)
                .as_mut()
                .map_or(0, |view| view.scrolled_to(at, room))
        };
        Ok(jint::try_from(took).unwrap_or(jint::MAX))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// A finger is on a full-screen program, as `floti_terminal_hold` says.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn hold<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
    col: jint,
    row: jint,
) {
    env.with_env(|_env| -> JniResult<()> {
        // SAFETY: Kotlin's view is open and on its one thread.
        if let Some(view) = unsafe { (view as *const View).as_ref() } {
            view.terminal()
                .hold(col.cast_unsigned(), row.cast_unsigned());
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Moves its text, as `floti_terminal_go` does.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn go<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
    by: jdouble,
    rest: jdouble,
) -> jdouble {
    env.with_env(|_env| -> JniResult<jdouble> {
        // SAFETY: Kotlin's view is open and on its one thread.
        let view = unsafe { (view as *const View).as_ref() };
        Ok(view.map_or(by, |view| view.terminal().go(by, rest)))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Nothing moves it any more.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn release<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, view: jlong) {
    env.with_env(|_env| -> JniResult<()> {
        // SAFETY: Kotlin's view is open and on its one thread.
        if let Some(view) = unsafe { (view as *const View).as_ref() } {
            view.terminal().release();
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// The program's own screen is to be seen.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn leave<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, view: jlong) {
    env.with_env(|_env| -> JniResult<()> {
        // SAFETY: Kotlin's view is open and on its one thread.
        if let Some(view) = unsafe { (view as *const View).as_ref() } {
            view.terminal().leave();
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Selects the word at a row, which is a line's number on the main screen and
/// one of the screen's in a full-screen program, and a column, both from 0.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn select<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
    row: jdouble,
    col: jint,
) -> jboolean {
    env.with_env(|_env| -> JniResult<jboolean> {
        // SAFETY: Kotlin's view is open and on its one thread.
        let view = unsafe { (view as *const View).as_ref() };
        let col = u32::try_from(col).unwrap_or(0);
        Ok(view.is_some_and(|view| view.terminal().select(row, col)))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Takes the first end of what is selected, or the last one.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn grab<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
    first: jboolean,
) {
    env.with_env(|_env| -> JniResult<()> {
        // SAFETY: Kotlin's view is open and on its one thread.
        if let Some(view) = unsafe { (view as *const View).as_ref() } {
            view.terminal().grab(first);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Has the end that is moved at a row and a column, as [`select`] takes them.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn drag<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
    row: jdouble,
    col: jint,
) {
    env.with_env(|_env| -> JniResult<()> {
        // SAFETY: Kotlin's view is open and on its one thread.
        if let Some(view) = unsafe { (view as *const View).as_ref() } {
            view.terminal().drag(row, u32::try_from(col).unwrap_or(0));
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Selects all the text there is, once something is selected.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn select_all<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, view: jlong) {
    env.with_env(|_env| -> JniResult<()> {
        // SAFETY: Kotlin's view is open and on its one thread.
        if let Some(view) = unsafe { (view as *const View).as_ref() } {
            view.terminal().select_all();
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Nothing is selected any more.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn unselect<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, view: jlong) {
    env.with_env(|_env| -> JniResult<()> {
        // SAFETY: Kotlin's view is open and on its one thread.
        if let Some(view) = unsafe { (view as *const View).as_ref() } {
            view.terminal().unselect();
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// What is selected, or an empty text when that says nothing.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn selected<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
) -> JString<'local> {
    env.with_env(|env| -> JniResult<JString<'local>> {
        // SAFETY: Kotlin's view is open and on its one thread.
        let view = unsafe { (view as *const View).as_ref() };
        let text = view.and_then(|view| view.terminal().selected());
        env.new_string(text.unwrap_or_default())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Where the link at a row and a column leads, as [`select`] takes them, or an
/// empty text where there is none.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn link<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    view: jlong,
    row: jdouble,
    col: jint,
) -> JString<'local> {
    env.with_env(|env| -> JniResult<JString<'local>> {
        // SAFETY: Kotlin's view is open and on its one thread.
        let view = unsafe { (view as *const View).as_ref() };
        let col = u32::try_from(col).unwrap_or(0);
        let link = view.and_then(|view| view.terminal().link(row, col));
        env.new_string(link.unwrap_or_default())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Says what nobody coloured looks like, as `floti_terminal_look` does.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn look<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    ground: jint,
    text: jint,
    cursor: jint,
    selection: jint,
) {
    env.with_env(|_env| -> JniResult<()> {
        HELD.wear(Look {
            ground: ground.cast_unsigned(),
            text: text.cast_unsigned(),
            cursor: cursor.cast_unsigned(),
            selection: selection.cast_unsigned(),
        });
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Closes a view. Its number means nothing after.
#[jni_mangle("dev.floti.terminal.Core")]
pub fn close<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, view: jlong) {
    env.with_env(|_env| -> JniResult<()> {
        let view = view as *mut View;
        if !view.is_null() {
            // SAFETY: it came from `open`, and Kotlin lets go of it here.
            drop(unsafe { Box::from_raw(view) });
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

fn wake(woken: &Global<JObject<'static>>) {
    // A view that is not told draws at its next touch, and there is nobody
    // here to say why to.
    let _ = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env: &mut Env| -> JniResult<()> {
            let told = env.call_method(woken.as_obj(), jni_str!("wake"), jni_sig!(() -> void), &[]);
            env.exception_catch()?;
            told.map(|_| ())
        })
    });
}
