//! What a view on the phone's screen holds of a terminal, and the C interface
//! to it, whose header is `include/floti_terminal.h`. Nothing here says which
//! engine is behind it.

use std::ffi::{CStr, c_char, c_void};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::held::{HELD, TerminalKey, TerminalKind};
use super::screens::{Terminal, Wake};

/// One view of one terminal. A terminal with a view is not let go.
pub struct View {
    terminal: Arc<Terminal>,
    id: u64,
    frame: Vec<u8>,
}

impl View {
    /// Opens the terminal of `key`, which may have no screen yet. `wake` is
    /// called, on any thread, once there is something new since the last read.
    pub(super) fn open(key: TerminalKey, wake: Wake) -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let id = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let terminal = HELD.of(key);
        terminal.watch(id, wake);
        Self {
            terminal,
            id,
            frame: Vec::new(),
        }
    }

    /// `rows` rows from line `top` on, laid out as the header says.
    pub(super) fn read(&mut self, top: i64, rows: u32) -> &[u8] {
        self.terminal.read(self.id, top, rows, &mut self.frame);
        &self.frame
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
        let frame = self.read(top, rows);
        if !into.is_null() && frame.len() <= room {
            // SAFETY: there is room, and the frame is this view's own memory.
            unsafe { std::ptr::copy_nonoverlapping(frame.as_ptr(), into, frame.len()) };
        }
        frame.len()
    }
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
    // SAFETY: the caller's promise.
    let host = unsafe { CStr::from_ptr(host) };
    let key = TerminalKey {
        host: host.to_string_lossy().into_owned(),
        kind: kind_of(kind),
        id,
    };
    let waking = Waking(wake, context);
    let view = View::open(key, Box::new(move || waking.wake()));
    Box::into_raw(Box::new(view))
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
    unsafe {
        view.as_mut()
            .map_or(0, |view| view.read_to(top, rows, into, room))
    }
}

/// # Safety
/// As the header says: `view` is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn floti_terminal_close(view: *mut View) {
    if !view.is_null() {
        // SAFETY: it came from `floti_terminal_open`, and this is its end.
        drop(unsafe { Box::from_raw(view) });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::super::engine::Size;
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
            terminal.begin(1, Size::new(10, 2));
            terminal.feed(1, b"\x1bchello\x1b7", false);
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
}
