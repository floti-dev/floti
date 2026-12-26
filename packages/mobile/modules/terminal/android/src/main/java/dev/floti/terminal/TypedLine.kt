package dev.floti.terminal

import java.text.BreakIterator

/** What is typed, in order. Counts are of characters as a person sees them. */
internal interface Typist {
  fun text(text: String)

  /** Text that was put there whole, with lines or control characters in it. */
  fun paste(text: String)

  /** One of the named keys, as in `KeyCodes`, `times` times. */
  fun key(name: String, times: Int = 1)

  /** Whether text that a keyboard composes stays here until it is done, as it does where letters become others. */
  fun composesHere(): Boolean
}

/**
 * The line being typed, as the keyboard knows it. A keyboard edits text: it
 * replaces a word it corrects, and takes the suggestion for one that is there.
 * A terminal takes keys. So this keeps what was typed since the last Enter, and
 * says what the keyboard made of it as the keys that do the same.
 *
 * It knows only what went through it: anything else that is typed, such as an
 * arrow, begins a new line here.
 */
internal class TypedLine(private val typist: Typist) {
  var text = ""
    private set
  var start = 0
    private set
  var end = 0
    private set

  /** The text being composed, or -1. */
  var composedFrom = -1
    private set
  var composedTo = -1
    private set

  /** Whether that is shown here and not typed yet. */
  private var staysHere = false

  /** What the terminal was typed, and where its cursor is in it. */
  private var typed = ""
  private var at = 0
  private var batches = 0

  /** What is composed and not typed, to be drawn at the cursor. */
  val composing: String get() = if (staysHere && composedFrom >= 0) text.substring(composedFrom, composedTo) else ""

  /** Nothing before what is typed next is known. */
  fun clear() {
    text = ""
    start = 0
    end = 0
    endComposing()
    typed = ""
    at = 0
  }

  /** Several edits that are one. */
  fun beginBatch() {
    batches++
  }

  fun endBatch() {
    if (batches > 0) batches--
    type()
  }

  /** Whether edits are still to come before any is typed. */
  val isInBatch get() = batches > 0

  fun commit(new: String, cursor: Int) {
    val isKey = new in ENTERS || new == "\t"
    if (!isKey && new.none(Char::isISOControl)) {
      replace(new, cursor)
      endComposing()
      type()
      return
    }
    // The key alone is a key, after what is composed. Anything else was copied, and goes in place of what is chosen.
    if (!isKey) replace("", 1)
    finish()
    when {
      new == "\t" -> typist.key("tab")
      isKey -> typist.key("enter")
      else -> typist.paste(new)
    }
    clear()
  }

  fun compose(new: String, cursor: Int) {
    if (new.any(Char::isISOControl)) return commit(new, cursor)
    val begins = composedFrom < 0
    val from = replace(new, cursor)
    if (new.isEmpty()) {
      endComposing()
    } else {
      composedFrom = from
      composedTo = from + new.length
      if (begins) staysHere = typist.composesHere()
      staysHere = staysHere || new.any(::isComposed)
    }
    type()
  }

  /** The keyboard goes on with text that is there. */
  fun composeAgain(from: Int, to: Int) {
    endComposing()
    val (low, high) = order(from, to)
    if (low < high) {
      composedFrom = low
      composedTo = high
    }
    type()
  }

  /** Types all of the line, whatever is still to come of it. */
  fun finish() {
    endComposing()
    type(now = true)
  }

  fun finishComposing() {
    endComposing()
    type()
  }

  /** Deletes around the cursor, in UTF-16 units. What is before the line is the terminal's to delete, and so is an empty one's. */
  fun delete(before: Int, after: Int) {
    val (first, last) = minOf(start, end) to maxOf(start, end)
    val low = if (composedFrom >= 0) minOf(first, composedFrom) else first
    val high = if (composedFrom >= 0) maxOf(last, composedTo) else last
    val from = whole(maxOf(0, low - before), down = true)
    val to = whole(minOf(text.length, high + after), down = false)
    val (moreBefore, moreAfter) = maxOf(0, before - low) to maxOf(0, after - (text.length - high))
    val gone = low - from
    text = text.substring(0, from) + text.substring(low, high) + text.substring(to)
    start -= gone
    end -= gone
    if (composedFrom >= 0) {
      composedFrom -= gone
      composedTo -= gone
    }
    type(now = moreBefore > 0 || moreAfter > 0)
    if (moreBefore > 0) typist.key("backspace", moreBefore)
    if (moreAfter > 0) typist.key("delete", moreAfter)
  }

  /** Backspace as a key: what is chosen, or one character. */
  fun backspace() {
    if (start != end) {
      // What is chosen, and not what is composed.
      endComposing()
      replace("", 1)
      type()
    } else if (composedFrom in 0..<start && start <= composedTo) {
      // Of what is composed, which goes on without it.
      val from = maxOf(composedFrom, whole(start - 1, down = true))
      text = text.removeRange(from, start)
      composedTo -= start - from
      start = from
      end = from
      if (composedFrom == composedTo) endComposing()
      type()
    } else {
      delete(maxOf(1, start - whole(maxOf(0, start - 1), down = true)), 0)
    }
  }

  fun select(from: Int, to: Int) {
    start = from.coerceIn(0, text.length)
    end = to.coerceIn(0, text.length)
    type()
  }

  /** Puts `new` in place of what is composed, or chosen, and answers where it begins. */
  private fun replace(new: String, cursor: Int): Int {
    val (low, high) = if (composedFrom >= 0) composedFrom to composedTo else order(start, end)
    text = text.substring(0, low) + new + text.substring(high)
    // As Android counts it: from the end of the new text on, or from its beginning back.
    val to = if (cursor > 0) low + new.length + cursor - 1 else low + cursor
    start = to.coerceIn(0, text.length)
    end = start
    return low
  }

  private fun endComposing() {
    composedFrom = -1
    composedTo = -1
    staysHere = false
  }

  /** Types the difference between what the terminal has and what there is now. */
  private fun type(now: Boolean = false) {
    if (isInBatch && !now) return
    var next = text
    var cursor = end
    if (staysHere) {
      next = text.removeRange(composedFrom, composedTo)
      if (cursor > composedFrom) cursor = maxOf(composedFrom, cursor - (composedTo - composedFrom))
    }
    if (next != typed) {
      // From the cursor on where more than the edit is the same, as in "two " put before "three".
      var same = minOf(next.commonPrefixWith(typed).length, at)
      while (!isBoundary(typed, same) || !isBoundary(next, same)) same--
      // What is after the cursor stays. With the cursor at the end the rest is typed again, which takes no arrows.
      val most = minOf(typed.length - same, next.length - maxOf(cursor, same))
      var after = minOf(next.commonSuffixWith(typed).length, most)
      while (!isBoundary(typed, typed.length - after) || !isBoundary(next, next.length - after)) after--
      move(typed, at, typed.length - after)
      val gone = count(typed.substring(same, typed.length - after))
      if (gone > 0) typist.key("backspace", gone)
      val new = next.substring(same, next.length - after)
      if (new.isNotEmpty()) typist.text(new)
      typed = next
      at = next.length - after
    }
    // A choice of several characters is the keyboard's own.
    if (start == end) {
      move(typed, at, cursor)
      at = cursor
    }
  }

  private fun move(over: String, from: Int, to: Int) {
    if (from == to) return
    val steps = count(over.substring(minOf(from, to), maxOf(from, to)))
    typist.key(if (to < from) "left" else "right", steps)
  }

  /** The nearest place that is not inside a character. */
  private fun whole(index: Int, down: Boolean): Int {
    var at = index
    while (!isBoundary(text, at)) at += if (down) -1 else 1
    return at
  }

  private fun order(one: Int, other: Int): Pair<Int, Int> {
    val (low, high) = minOf(one, other) to maxOf(one, other)
    return low.coerceIn(0, text.length) to high.coerceIn(0, text.length)
  }

  private companion object {
    val ENTERS = setOf("\n", "\r", "\r\n")

    fun isBoundary(text: String, index: Int): Boolean {
      if (index <= 0 || index >= text.length) return true
      // Two plain letters need no table.
      if (text[index - 1].code < 0x80 && text[index].code < 0x80) return true
      return BreakIterator.getCharacterInstance().run {
        setText(text)
        isBoundary(index)
      }
    }

    fun count(text: String): Int = BreakIterator.getCharacterInstance().run {
      setText(text)
      var count = 0
      while (next() != BreakIterator.DONE) count++
      count
    }

    /** Kana, Hangul, Bopomofo and Chinese characters, which are composed whatever the keyboard says it is. */
    fun isComposed(unit: Char) = unit.code in 0x1100..0x11ff || unit.code in 0x2e80..0xd7ff || unit.code in 0xf900..0xfaff
  }
}
