package dev.floti.terminal

import android.view.KeyCharacterMap
import android.view.KeyEvent

/** The keys that are no text, by the names the app knows them by (`session/terminal/strokes.ts`). */
internal object KeyCodes {
  private val NAMES = mapOf(
    KeyEvent.KEYCODE_ENTER to "enter",
    KeyEvent.KEYCODE_NUMPAD_ENTER to "enter",
    KeyEvent.KEYCODE_DEL to "backspace",
    KeyEvent.KEYCODE_FORWARD_DEL to "delete",
    KeyEvent.KEYCODE_ESCAPE to "escape",
    KeyEvent.KEYCODE_TAB to "tab",
    KeyEvent.KEYCODE_DPAD_UP to "up",
    KeyEvent.KEYCODE_DPAD_DOWN to "down",
    KeyEvent.KEYCODE_DPAD_LEFT to "left",
    KeyEvent.KEYCODE_DPAD_RIGHT to "right",
    KeyEvent.KEYCODE_MOVE_HOME to "home",
    KeyEvent.KEYCODE_MOVE_END to "end",
    KeyEvent.KEYCODE_PAGE_UP to "pageup",
    KeyEvent.KEYCODE_PAGE_DOWN to "pagedown",
    KeyEvent.KEYCODE_INSERT to "insert"
  ) + (1..12).associate { KeyEvent.KEYCODE_F1 + it - 1 to "f$it" }

  fun nameOf(code: Int): String? = NAMES[code]

  /** Right Alt writes the third letter on a key, as `@` on a German one. The left one is Alt. */
  fun hasAlt(event: KeyEvent) = event.metaState and KeyEvent.META_ALT_LEFT_ON != 0

  /** The letter on the key, whatever Ctrl and Alt are held with it, or 0. */
  fun letter(event: KeyEvent): Int {
    val held = event.metaState and (KeyEvent.META_CTRL_MASK or KeyEvent.META_ALT_LEFT_ON or KeyEvent.META_ALT_ON).inv()
    val right = event.metaState and KeyEvent.META_ALT_RIGHT_ON
    return event.getUnicodeChar(if (right != 0) held or right or KeyEvent.META_ALT_ON else held)
  }

  fun isAccent(letter: Int) = letter and KeyCharacterMap.COMBINING_ACCENT != 0

  fun accentOf(letter: Int) = letter and KeyCharacterMap.COMBINING_ACCENT_MASK
}
