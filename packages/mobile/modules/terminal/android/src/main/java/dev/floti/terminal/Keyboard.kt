package dev.floti.terminal

import android.content.res.Configuration
import android.os.Build
import android.text.InputType
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.core.content.getSystemService
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/** A named key, or `text` that Ctrl or Alt was held with. */
internal class Stroke(
  val key: String? = null,
  val text: String? = null,
  val times: Int = 1,
  val ctrl: Boolean = false,
  val alt: Boolean = false,
  val shift: Boolean = false,
  /** Whether `text` was put there whole, and is no typing. */
  val pasted: Boolean = false
)

/**
 * The phone's keyboard, and one that is plugged in, on `view`. Keyboards edit a
 * [TypedLine], and what comes of it is given to `press` in order.
 */
internal class Keyboard(private val view: View, private val press: (Stroke) -> Unit, private val paste: () -> Unit) :
  Typist {
  val line = TypedLine(this)
  private val methods = view.context.getSystemService<InputMethodManager>()

  /** An accent that waits for its letter, or 0. */
  private var accent = 0

  /** Whether the keyboard may correct words and offer others. */
  var corrects = false
    set(value) {
      if (field == value) return
      field = value
      forget()
    }

  fun open() {
    view.requestFocus()
    // One that is hidden though the view has the focus comes back too.
    methods?.showSoftInput(view, 0)
  }

  fun close() {
    if (!view.isFocused) return
    methods?.hideSoftInputFromWindow(view.windowToken, 0)
    view.clearFocus()
    line.clear()
  }

  /**
   * The view lost the focus. What takes it, such as an artifact on the next
   * page, would have the open keyboard too, and only what is typed in may.
   */
  fun left() {
    val root = view.rootView
    val window = view.windowToken ?: return
    line.clear()
    // The next has the focus only after this.
    root.post {
      val next = root.findFocus()
      if (next !== view && next?.onCheckIsTextEditor() != true) methods?.hideSoftInputFromWindow(window, 0)
    }
  }

  /** Whether what is typed goes to the view: the phone's keyboard is up for it, or another is plugged in. */
  fun isOn(): Boolean {
    if (!view.isFocused) return false
    return isPlugged() || ViewCompat.getRootWindowInsets(view)?.isVisible(WindowInsetsCompat.Type.ime()) == true
  }

  /** One that is plugged in types without a tap first. */
  fun ready() {
    if (isPlugged() && !view.isFocused) view.requestFocus()
  }

  private fun isPlugged(): Boolean {
    val keys = view.resources.configuration
    return keys.keyboard == Configuration.KEYBOARD_QWERTY && keys.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO
  }

  /** Something else was typed, so the keyboard begins anew. */
  fun forget() {
    accent = 0
    line.clear()
    if (view.isFocused) methods?.restartInput(view)
  }

  /** A key ends the line. What is composed on it is typed before the key. */
  private fun finish() {
    line.finish()
    forget()
  }

  // ---- what the line types

  override fun text(text: String) = press(Stroke(text = text))

  override fun paste(text: String) = press(Stroke(text = text, pasted = true))

  override fun key(name: String, times: Int) = press(Stroke(key = name, times = times))

  @Suppress("DEPRECATION")
  override fun composesHere(): Boolean {
    val language = methods?.currentInputMethodSubtype?.run { languageTag.ifEmpty { locale } } ?: return false
    return language.take(2) in COMPOSED
  }

  // ---- the phone's keyboard

  fun connect(info: EditorInfo): InputConnection {
    info.inputType = InputType.TYPE_CLASS_TEXT or
      if (corrects) InputType.TYPE_TEXT_FLAG_AUTO_CORRECT else InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
    // Not asked to learn nothing: Gboard has no dictation then.
    info.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_EXTRACT_UI
    info.initialSelStart = line.start
    info.initialSelEnd = line.end
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) info.setInitialSurroundingText(line.text)
    return Connection()
  }

  private inner class Connection : BaseInputConnection(view, true) {
    private fun edit(change: TypedLine.() -> Unit): Boolean {
      accent = 0
      line.change()
      if (!line.isInBatch) tell()
      return true
    }

    override fun commitText(text: CharSequence, cursor: Int) = edit { commit(text.toString(), cursor) }

    override fun setComposingText(text: CharSequence, cursor: Int) = edit { compose(text.toString(), cursor) }

    override fun setComposingRegion(from: Int, to: Int) = edit { composeAgain(from, to) }

    override fun finishComposingText() = edit { finishComposing() }

    override fun deleteSurroundingText(before: Int, after: Int) = edit { delete(before, after) }

    override fun deleteSurroundingTextInCodePoints(before: Int, after: Int) = edit {
      val (low, high) = minOf(start, end) to maxOf(start, end)
      val from = text.offsetBy(low, -before)
      val to = text.offsetBy(high, after)
      // What there is none of here is one unit each.
      delete(
        low - from + before - text.codePointCount(from, low),
        to - high + after - text.codePointCount(high, to)
      )
    }

    override fun setSelection(from: Int, to: Int) = edit { select(from, to) }

    override fun beginBatchEdit(): Boolean {
      line.beginBatch()
      return true
    }

    override fun endBatchEdit(): Boolean {
      edit { endBatch() }
      return line.isInBatch
    }

    override fun getTextBeforeCursor(length: Int, flags: Int): CharSequence =
      line.text.substring(0, minOf(line.start, line.end)).takeLast(length)

    override fun getTextAfterCursor(length: Int, flags: Int): CharSequence =
      line.text.substring(maxOf(line.start, line.end)).take(length)

    override fun getSelectedText(flags: Int): CharSequence? = line.run {
      if (start == end) null else text.substring(minOf(start, end), maxOf(start, end))
    }

    override fun getExtractedText(request: ExtractedTextRequest?, flags: Int) = ExtractedText().apply {
      text = line.text
      partialStartOffset = -1
      partialEndOffset = -1
      selectionStart = line.start
      selectionEnd = line.end
    }

    override fun getCursorCapsMode(modes: Int) = 0

    override fun performEditorAction(action: Int): Boolean {
      enter()
      return true
    }

    override fun performContextMenuAction(id: Int): Boolean {
      if (id != android.R.id.paste && id != android.R.id.pasteAsPlainText) return false
      paste()
      return true
    }

    /** At once, as the edits are: by way of the window it would come after those that follow it. */
    override fun sendKeyEvent(event: KeyEvent): Boolean {
      if (event.action == KeyEvent.ACTION_DOWN) down(event)
      return true
    }

    override fun closeConnection() {
      while (line.isInBatch) line.endBatch()
      line.finishComposing()
      super.closeConnection()
    }
  }

  private fun tell() {
    view.invalidate()
    methods?.updateSelection(view, line.start, line.end, line.composedFrom, line.composedTo)
    if (line.text.length > LONGEST) forget()
  }

  // ---- keys, of either keyboard

  /** Answers whether the key was the terminal's. */
  fun down(event: KeyEvent): Boolean {
    val (ctrl, alt, shift) = Triple(event.isCtrlPressed, KeyCodes.hasAlt(event), event.isShiftPressed)
    val name = KeyCodes.nameOf(event.keyCode)
    if (isPaste(event)) {
      paste()
      return true
    }
    if (name != null) {
      if (name == "backspace" && !ctrl && !alt) {
        line.backspace()
        tell()
        return true
      }
      finish()
      press(Stroke(key = name, ctrl = ctrl, alt = alt, shift = shift))
      return true
    }
    val letter = KeyCodes.letter(event)
    if (letter == 0) return false
    if (KeyCodes.isAccent(letter)) {
      accent = KeyCodes.accentOf(letter)
      return true
    }
    if (ctrl || alt) {
      finish()
      press(Stroke(text = String(Character.toChars(letter)), ctrl = ctrl, alt = alt, shift = shift))
      return true
    }
    val joined = if (accent == 0) 0 else KeyCharacterMap.getDeadChar(accent, letter)
    // One that takes no accent comes after it.
    val text = when {
      accent == 0 -> String(Character.toChars(letter))
      joined != 0 -> String(Character.toChars(joined))
      else -> String(Character.toChars(accent)) + String(Character.toChars(letter))
    }
    accent = 0
    line.commit(text, 1)
    tell()
    return true
  }

  /** Enter, which begins a line. */
  private fun enter() {
    finish()
    press(Stroke(key = "enter"))
  }

  fun isOurs(event: KeyEvent) = KeyCodes.nameOf(event.keyCode) != null || KeyCodes.letter(event) != 0 || isPaste(event)

  private fun isPaste(event: KeyEvent) = event.keyCode == KeyEvent.KEYCODE_PASTE ||
    (event.keyCode == KeyEvent.KEYCODE_V && event.isCtrlPressed && event.isShiftPressed) ||
    (event.keyCode == KeyEvent.KEYCODE_INSERT && event.isShiftPressed)

  private companion object {
    /** The languages whose letters a keyboard makes others of. */
    val COMPOSED = setOf("zh", "ja", "ko")

    /** As long as a line gets before the keyboard begins anew, in UTF-16 units. */
    const val LONGEST = 4_000

    fun String.offsetBy(from: Int, points: Int): Int =
      if (points < 0) offsetByCodePoints(from, -minOf(-points, codePointCount(0, from)))
      else offsetByCodePoints(from, minOf(points, codePointCount(from, length)))
  }
}
