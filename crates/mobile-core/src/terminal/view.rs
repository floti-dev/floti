//! What a view on the phone's screen holds of a terminal, and the C interface
//! to it, whose header is `include/floti_terminal.h`. Nothing here says which
//! engine is behind it.

use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::frame::Look;
use super::held::{HELD, TerminalKey, TerminalKind};
use super::screens::{Terminal, Wake};

/// One view of one terminal. A terminal with a view is not let go.
pub struct View {
    terminal: Arc<Terminal>,
    id: u64,
    /// Set to be woken for what comes after a read.
    armed: Arc<AtomicBool>,
    frame: Vec<u8>,
    /// The frame is of what scrolls, and there was no room to copy it.
    waits: bool,
}

impl View {
    /// Opens the terminal of `key`, which may have no screen yet. `wake` is
    /// called, on any thread, once there is something new since the last read.
    pub(super) fn open(key: TerminalKey, wake: Wake) -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let id = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let terminal = HELD.of(key);
        let armed = terminal.watch(id, wake);
        Self {
            terminal,
            id,
            armed,
            frame: Vec::new(),
            waits: false,
        }
    }

    /// The terminal, whose program a finger scrolls.
    pub(super) fn terminal(&self) -> &Terminal {
        &self.terminal
    }

    /// `rows` rows from line `top` on, laid out as the header says.
    pub(super) fn read(&mut self, top: i64, rows: u32) -> &[u8] {
        self.armed.store(true, Ordering::Release);
        self.waits = false;
        self.terminal.read(top, rows, &mut self.frame);
        &self.frame
    }

    /// Says which line is at the top of a view that is scrolled up, or of one
    /// that goes with the end, with an `epoch` of 0.
    pub(super) fn stand(&self, epoch: u64, line: i64) {
        self.terminal.stand(epoch, line);
    }

    /// Copies a frame to `into`, which has room for `room` bytes, and answers
    /// how many it takes. One there is no room for is not copied.
    ///
    /// # Safety
    /// `into` is null or takes writes of `room` bytes.
    pub(super) unsafe fn read_to(
        &mut self,
        top: i64,
        rows: u32,
        into: *mut u8,
        room: usize,
    ) -> usize {
        self.read(top, rows);
        // SAFETY: the caller's promise.
        unsafe { self.copy_to(into, room) }
    }

    /// Goes on with what a finger set going in a full-screen program, and
    /// copies the rows that scroll as [`read_to`](Self::read_to) does.
    ///
    /// # Safety
    /// `into` is null or takes writes of `room` bytes.
    pub(super) unsafe fn scrolled_to(&mut self, into: *mut u8, room: usize) -> usize {
        // Its steps are said once.
        if !self.waits {
            self.terminal.scrolled(&mut self.frame);
        }
        self.waits = self.frame.len() > room;
        // SAFETY: the caller's promise.
        unsafe { self.copy_to(into, room) }
    }

    /// # Safety
    /// As [`read_to`](Self::read_to).
    unsafe fn copy_to(&self, into: *mut u8, room: usize) -> usize {
        // SAFETY: the caller's promise.
        unsafe { copy(&self.frame, into, room) }
    }
}

/// Copies `bytes` where there is room for all of them, and answers how many
/// they are.
///
/// # Safety
/// `into` is null or takes writes of `room` bytes, and is no part of `bytes`.
unsafe fn copy(bytes: &[u8], into: *mut u8, room: usize) -> usize {
    if !into.is_null() && bytes.len() <= room {
        // SAFETY: there is room, by the caller's promise.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), into, bytes.len()) };
    }
    bytes.len()
}

impl Drop for View {
    fn drop(&mut self) {
        self.terminal.unwatch(self.id);
    }
}

pub(super) fn kind_of(kind: u32) -> TerminalKind {
    match kind {
        0 => TerminalKind::Session,
        _ => TerminalKind::Plain,
    }
}

type Woken = unsafe extern "C" fn(*mut c_void);

/// Whom to wake, which the header says may be called on any thread.
struct Waking(Woken, *mut c_void);

// SAFETY: the caller of `floti_terminal_open` promises both.
unsafe impl Send for Waking {}
// SAFETY: as above.
unsafe impl Sync for Waking {}

impl Waking {
    fn wake(&self) {
        // SAFETY: the context lives until the view is closed.
        unsafe { (self.0)(self.1) };
    }
}

/// What `run` answers, or `failed` when it panics: that would end the app at
/// the C boundary. It leaves nothing half done that is read again: a frame is
/// written from its beginning each time.
fn guarded<T>(failed: T, run: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or(failed)
}

/// # Safety
/// As the header says: `host` is a C string, and `wake` may be called with
/// `context` on any thread until the view is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_open(
    host: *const c_char,
    kind: u32,
    id: u64,
    context: *mut c_void,
    wake: Option<Woken>,
) -> *mut View {
    let Some(wake) = wake.filter(|_| !host.is_null()) else {
        return std::ptr::null_mut();
    };
    let waking = Waking(wake, context);
    guarded(std::ptr::null_mut(), || {
        // SAFETY: the caller's promise.
        let host = unsafe { CStr::from_ptr(host) };
        let key = TerminalKey {
            host: host.to_string_lossy().into_owned(),
            kind: kind_of(kind),
            id,
        };
        let view = View::open(key, Box::new(move || waking.wake()));
        Box::into_raw(Box::new(view))
    })
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time, and
/// `into` takes `room` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_read(
    view: *mut View,
    top: i64,
    rows: u32,
    into: *mut u8,
    room: usize,
) -> usize {
    // SAFETY: the caller's promise.
    guarded(0, || unsafe {
        view.as_mut()
            .map_or(0, |view| view.read_to(top, rows, into, room))
    })
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_stand(view: *const View, epoch: u64, line: i64) {
    // SAFETY: the caller's promise.
    guarded((), || unsafe {
        if let Some(view) = view.as_ref() {
            view.stand(epoch, line);
        }
    });
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_hold(view: *const View, col: u32, row: u32) {
    // SAFETY: the caller's promise.
    guarded((), || unsafe {
        if let Some(view) = view.as_ref() {
            view.terminal().hold(col, row);
        }
    });
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_go(view: *const View, by: f64, rest: f64) -> f64 {
    // SAFETY: the caller's promise.
    guarded(by, || unsafe {
        view.as_ref()
            .map_or(by, |view| view.terminal().go(by, rest))
    })
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_release(view: *const View) {
    // SAFETY: the caller's promise.
    guarded((), || unsafe {
        if let Some(view) = view.as_ref() {
            view.terminal().release();
        }
    });
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_leave(view: *const View) {
    // SAFETY: the caller's promise.
    guarded((), || unsafe {
        if let Some(view) = view.as_ref() {
            view.terminal().leave();
        }
    });
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time, and
/// `into` takes `room` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_scrolled(
    view: *mut View,
    into: *mut u8,
    room: usize,
) -> usize {
    // SAFETY: the caller's promise.
    guarded(0, || unsafe {
        view.as_mut().map_or(0, |view| view.scrolled_to(into, room))
    })
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_select(view: *const View, row: f64, col: u32) -> bool {
    // SAFETY: the caller's promise.
    guarded(false, || unsafe {
        view.as_ref()
            .is_some_and(|view| view.terminal().select(row, col))
    })
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_grab(view: *const View, first: bool) {
    // SAFETY: the caller's promise.
    guarded((), || unsafe {
        if let Some(view) = view.as_ref() {
            view.terminal().grab(first);
        }
    });
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_drag(view: *const View, row: f64, col: u32) {
    // SAFETY: the caller's promise.
    guarded((), || unsafe {
        if let Some(view) = view.as_ref() {
            view.terminal().drag(row, col);
        }
    });
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_select_all(view: *const View) {
    // SAFETY: the caller's promise.
    guarded((), || unsafe {
        if let Some(view) = view.as_ref() {
            view.terminal().select_all();
        }
    });
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_unselect(view: *const View) {
    // SAFETY: the caller's promise.
    guarded((), || unsafe {
        if let Some(view) = view.as_ref() {
            view.terminal().unselect();
        }
    });
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time, and
/// `into` takes `room` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_selected(
    view: *const View,
    into: *mut u8,
    room: usize,
) -> usize {
    // SAFETY: the caller's promise.
    guarded(0, || unsafe {
        let text = view.as_ref().and_then(|view| view.terminal().selected());
        copy(text.unwrap_or_default().as_bytes(), into, room)
    })
}

/// # Safety
/// As the header says: `view` is open and used by one thread at a time, and
/// `into` takes `room` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_link(
    view: *const View,
    row: f64,
    col: u32,
    into: *mut u8,
    room: usize,
) -> usize {
    // SAFETY: the caller's promise.
    guarded(0, || unsafe {
        let link = view
            .as_ref()
            .and_then(|view| view.terminal().link(row, col));
        copy(link.unwrap_or_default().as_bytes(), into, room)
    })
}

/// Colours are ARGB.
#[unsafe(no_mangle)]
pub extern "C" fn floti_terminal_look(ground: u32, text: u32, cursor: u32, selection: u32) {
    let look = Look {
        ground,
        text,
        cursor,
        selection,
    };
    guarded((), || HELD.wear(look));
}

/// # Safety
/// As the header says: `view` is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_close(view: *mut View) {
    if !view.is_null() {
        // SAFETY: it came from `floti_terminal_open`, and this is its end.
        guarded((), || drop(unsafe { Box::from_raw(view) }));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicPtr, AtomicUsize};

    use super::super::frame::HEAD;
    use super::super::frame::tests::Frame;
    use super::*;

    unsafe extern "C" fn count(context: *mut c_void) {
        // SAFETY: the test gives it a counter that outlives the view.
        unsafe { &*context.cast::<AtomicUsize>() }.fetch_add(1, Ordering::Relaxed);
    }

    #[test]
    fn a_view_is_read_through_c_and_woken_for_more() {
        let key = TerminalKey {
            host: "a view through c".to_owned(),
            kind: TerminalKind::Session,
            id: 3,
        };
        let woken = AtomicUsize::new(0);
        let context = (&raw const woken).cast_mut().cast::<c_void>();
        // SAFETY: what the header asks for holds throughout.
        unsafe {
            let view =
                floti_terminal_open(c"a view through c".as_ptr(), 0, 3, context, Some(count));
            let mut frame = [0; 4096];
            let read = |top, into: &mut [u8]| {
                floti_terminal_read(view, top, 2, into.as_mut_ptr(), into.len())
            };
            assert_eq!(read(0, &mut frame), HEAD);
            assert!(!Frame::of(&frame).is_shown());

            let terminal = HELD.of(key);
            terminal.drawn_by(1, "hello");
            assert_eq!(woken.load(Ordering::Relaxed), 1);
            // One that is too large is asked for again with more room.
            let needs = read(0, &mut []);
            assert!(needs > HEAD && needs <= frame.len());
            assert_eq!(read(0, &mut frame), needs);
            assert_eq!(Frame::of(&frame).text(0), "hello");

            floti_terminal_close(view);
            assert!(!terminal.is_watched());
        }
    }

    /// What a wake needs to read: the view, and how often it did.
    #[derive(Default)]
    struct Reader {
        view: AtomicPtr<View>,
        reads: AtomicUsize,
    }

    unsafe extern "C" fn read_at_once(context: *mut c_void) {
        // SAFETY: the test gives it a reader that outlives the view.
        let reader = unsafe { &*context.cast::<Reader>() };
        let view = reader.view.load(Ordering::Relaxed);
        let mut frame = [0; 4096];
        // SAFETY: the view is open, and nothing else reads it.
        let took =
            unsafe { floti_terminal_read(view, i64::MAX, 2, frame.as_mut_ptr(), frame.len()) };
        assert!(took > HEAD);
        reader.reads.fetch_add(1, Ordering::Relaxed);
    }

    #[test]
    fn a_wake_may_read_at_once() {
        let reader = Reader::default();
        let context = (&raw const reader).cast_mut().cast::<c_void>();
        let host = c"a wake that reads";
        // SAFETY: what the header asks for holds throughout.
        let view = unsafe { floti_terminal_open(host.as_ptr(), 0, 1, context, Some(read_at_once)) };
        reader.view.store(view, Ordering::Relaxed);
        let terminal = HELD.of(TerminalKey {
            host: host.to_string_lossy().into_owned(),
            kind: TerminalKind::Session,
            id: 1,
        });
        terminal.drawn_by(1, "hello");
        terminal.feed(1, b"more");
        assert_eq!(reader.reads.load(Ordering::Relaxed), 2);
        // SAFETY: it is open, and not used again.
        unsafe { floti_terminal_close(view) };
    }

    #[test]
    fn a_panic_stays_on_this_side() {
        assert_eq!(guarded(7, || panic!("caught")), 7);
    }
}
