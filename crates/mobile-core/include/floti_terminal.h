#ifndef FLOTI_TERMINAL_H
#define FLOTI_TERMINAL_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// A view of a terminal the app follows. The screen is kept in the library and
/// outlives the view.
typedef struct floti_terminal_view floti_terminal_view;

/// Called on any thread, once for each time the view was read, when there is
/// something new. It may read the view, if no other thread does, but opens and
/// closes none: that would wait for this call to end.
typedef void (*floti_terminal_wake)(void *context);

/// Opens the terminal `id` of `host`, the app's own id for it. `kind` is 0 for
/// a session and 1 for a plain terminal. It may have no screen yet. `context`
/// lives until the view is closed. Null without a host or a `wake`.
floti_terminal_view *floti_terminal_open(const char *host, uint32_t kind, uint64_t id, void *context,
                                         floti_terminal_wake wake);

/// Copies `rows` rows from line `top` on to `into`, which has room for `room`
/// bytes, and answers how many bytes the frame takes. One there is no room for
/// is not copied: ask again with more. 0 when it could not be read. A view is
/// used by one thread at a time.
///
/// A line is known by a number it keeps as it scrolls. A frame is, in this
/// machine's byte order:
///
///   0  u64 change        another each time the screen changed
///   8  i64 top           the line of the first row
///  16  i64 first         the oldest line there is
///  24  i64 screen        the screen's top line
///  32  i64 cursor        the cursor's line
///  40  i64 end           the last line that is written, or the cursor's
///  48  u64 epoch         another when the lines were numbered anew
///  56  u32 cols
///  60  u32 screen_rows
///  64  u32 rows          how many rows follow
///  68  u32 cursor_col
///  72  u32 cursor_shape  0 none, 1 block, 2 underline, 3 beam
///  76  u32 modes         1 alternate screen, 2 its scrolling as arrow keys,
///                        4 mouse, 8 application arrows, 16 bracketed paste
///  80  u32 ground        colours are ARGB
///  84  u32 cursor_colour
///  88  u32 text          how many UTF-16 units follow the cells
///  92  u32 shown         0 without a screen: the frame is this head alone
///  96  i64 stood        the line last given to floti_terminal_stand, as it is
///                       numbered now, or INT64_MIN when there is no knowing
/// 104  rows of 16 bytes: u64 hash, u32 flags (1 no such line, 2 wrapped), u32 0
///      cells of 20 bytes, cols for each row:
///        u32 code        a character, or where its text starts, in units
///        u32 front, u32 back, u32 line
///        u16 flags       1 bold, 2 italic, 4 struck through, 8 wide,
///                        16 the rest of a wide one, 32 has a text, and at 64:
///                        1 underlined, 2 double, 3 curled, 4 dotted, 5 dashed
///        u16 len         of its text, in units
///      u16 units
size_t floti_terminal_read(floti_terminal_view *view, int64_t top, uint32_t rows, uint8_t *into, size_t room);

/// Says that the view is scrolled up with `line` at its top, in the numbers of
/// `epoch`, so that it can go on there once the lines are numbered anew. An
/// `epoch` of 0 is a view that goes with the end. It holds until it is said
/// again, after the view is closed too.
void floti_terminal_stand(floti_terminal_view *view, uint64_t epoch, int64_t line);

/// Closes a view. It is not used again.
void floti_terminal_close(floti_terminal_view *view);

#ifdef __cplusplus
}
#endif

#endif
