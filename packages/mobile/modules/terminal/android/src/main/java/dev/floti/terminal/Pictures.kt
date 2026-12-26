package dev.floti.terminal

/**
 * Pictures of several characters. The engine gives each a cell of its own, as
 * programs count them, so a family is three pictures side by side there.
 */
internal object Pictures {
  /** What a row's cells say. */
  fun interface Cells {
    /** The text of the cell at `col`, empty for the rest of a wide one, or null past the end. */
    fun at(col: Int): String?
  }

  class Joined(val text: String, val cells: Int)

  /** Whether a picture of several may begin with `code`. */
  fun mayBegin(code: Int) = code >= 0x231a

  /** The picture of several that begins at `col`, or null for one that is by itself. */
  fun joined(col: Int, cells: Cells): Joined? {
    val first = cells.at(col)?.takeIf { it.isNotEmpty() } ?: return null
    val text = StringBuilder(first)
    var (last, next) = first to after(col, cells)
    while (true) {
      val more = cells.at(next) ?: break
      if (more.isEmpty() || !goesOn(first, last, text.length, more)) break
      text.append(more)
      last = more
      next = after(next, cells)
    }
    return if (text.length == first.length) null else Joined(text.toString(), next - col)
  }

  private fun after(col: Int, cells: Cells): Int {
    var next = col + 1
    while (cells.at(next)?.isEmpty() == true) next++
    return next
  }

  private fun goesOn(first: String, last: String, length: Int, more: String): Boolean {
    val code = more.codePointAt(0)
    // Two letters of a flag, and no third.
    if (isFlag(first.codePointAt(0))) return length == first.length && isFlag(code)
    return last.endsWith(JOINER) || code in 0x1f3fb..0x1f3ff
  }

  private fun isFlag(code: Int) = code in 0x1f1e6..0x1f1ff

  private const val JOINER = '\u200d'
}
