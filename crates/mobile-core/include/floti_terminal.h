#ifndef FLOTI_TERMINAL_H
#define FLOTI_TERMINAL_H

#include <stdbool.h>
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
/// 104  f64 part, 112 u32 from, 116 u32 to, 120 u32 scrolls, 124 i32 steps,
/// 128  u32 first_from, first_to, last_from, last_to: 0 but in the frames of
///      floti_terminal_scrolled
/// 144  u32 selected      1 when there is a selection, whose cells have its colour
/// 148  u32 from_col, u32 to_col, 160 i64 from_line, i64 to_line
///                       its first and its last cell
/// 176  rows of 16 bytes: u64 hash, u32 flags (1 no such line, 2 wrapped), u32 0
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

/// A finger is on a full-screen program that takes the wheel, over the cell at
/// `col` and `row` of its screen, from 1.
void floti_terminal_hold(floti_terminal_view *view, uint32_t col, uint32_t row);

/// The finger, or the fling it left, moves that program's text by `by` rows,
/// down for more than 0, which brings what is older. A fling has `rest` rows to
/// go after that, and a finger 0. Answers how much of `by` there is no text for.
double floti_terminal_go(floti_terminal_view *view, double by, double rest);

/// Nothing moves it any more: it comes to rest on a whole row.
void floti_terminal_release(floti_terminal_view *view);

/// The program's own screen is to be seen from here on, as it is typed into.
void floti_terminal_leave(floti_terminal_view *view);

/// Goes on with what moves by the time that has passed, and copies the rows
/// that scroll to `into`, as floti_terminal_read does. It is called for each
/// frame that is drawn, before floti_terminal_read. Of the head only these are
/// set:
///
///   8  i64 top           the first row, by a number that is the program's text's
///  56  u32 cols
///  64  u32 rows          one more than scroll, as the first may be partly out of view
/// 104  f64 part          how much of the first is
/// 112  u32 from, u32 to  the rows of the screen they are drawn in place of
/// 120  u32 scrolls       1 they are there: without, the screen is all there is;
///                        2 another frame is to follow by itself
/// 124  i32 steps         of the wheel to send the program, more than 0 for what
///                        is older; the library sends them where that is no typing
/// 128  u32 first_from, first_to, last_from, last_to
///                        the cells of the screen's own rows `from` and `to` - 1
///                        that are drawn over these
/// 144  the selection, as floti_terminal_read has it, by the numbers of `top`
size_t floti_terminal_scrolled(floti_terminal_view *view, uint8_t *into, size_t room);

/// Selects the word at `row` and `col`, both from 0. `row` is a line's number on
/// the main screen, and a row of the screen for a full-screen program. The text
/// of such a program stands still from here on, whatever that draws, until
/// floti_terminal_unselect. False where there is nothing.
bool floti_terminal_select(floti_terminal_view *view, double row, uint32_t col);

/// A finger takes the first end of the selection, or the last one. Without it,
/// the word stays selected and a finger goes on from there.
void floti_terminal_grab(floti_terminal_view *view, bool first);

/// Has the end that is moved at `row` and `col`, as floti_terminal_select takes
/// them.
void floti_terminal_drag(floti_terminal_view *view, double row, uint32_t col);

/// Selects all the text there is here, once something is selected.
void floti_terminal_select_all(floti_terminal_view *view);

void floti_terminal_unselect(floti_terminal_view *view);

/// Copies what is selected to `into`, as UTF-8, and answers how many bytes that
/// takes, as floti_terminal_read does. 0 when it is nothing but blanks.
size_t floti_terminal_selected(floti_terminal_view *view, uint8_t *into, size_t room);

/// Copies the web address the link at `row` and `col` leads to, in the same
/// way. 0 where there is none.
size_t floti_terminal_link(floti_terminal_view *view, double row, uint32_t col, uint8_t *into, size_t room);

/// Says what nobody coloured looks like, in every terminal: the ground, the
/// text, the cursor and what lies under selected text, as ARGB. What programs colour stays as they have it. It
/// is said before the first view is opened, and again when the theme changes.
void floti_terminal_look(uint32_t ground, uint32_t text, uint32_t cursor,
                         uint32_t selection);

/// Closes a view. It is not used again.
void floti_terminal_close(floti_terminal_view *view);

#ifdef __cplusplus
}
#endif

#endif
