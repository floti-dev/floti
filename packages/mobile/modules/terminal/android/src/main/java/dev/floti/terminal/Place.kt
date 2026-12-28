package dev.floti.terminal

import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min

/** Which lines a terminal has. A line's number stays its own until `epoch` changes. */
internal data class Lines(
  /** The oldest there is. */
  val first: Long,
  /** The top of the screen, which has `rows` rows. */
  val screen: Long,
  /** The last that is written, or the cursor's. */
  val end: Long,
  val epoch: Long,
  val cols: Int,
  val rows: Int,
  /** The screen of a full-screen program, which has no history. The numbers go on under it. */
  val alternate: Boolean = false,
  /** Where the line is now that the view was at when it was last scrolled up, or null when nobody knows. */
  val stood: Long? = null
)

/** Where a view was left, in lines and columns, so that it holds at any text size. */
internal data class Kept(
  val epoch: Long,
  val line: Double,
  val back: Double,
  val col: Double,
  val follows: Boolean,
  val whole: Boolean,
  val alternate: Boolean,
  /** On a full-screen program's screen: where the one under it was left. */
  val under: Kept?
)

/**
 * What of a terminal is in view: `x` and `y` are the pixels before the view's
 * corner, `y` from line 0 on. It holds the text it shows while lines come,
 * unless it was left at the end, which it then follows.
 */
internal class Place {
  var x = 0.0
    private set
  var y = 0.0
    private set
  var follows = true
    private set

  /** It was told to stay while it followed the end. */
  private var stayed = false
  private var maxX = 0.0
  private var minY = 0.0
  private var maxY = 0.0
  private var lines: Lines? = null
  private var cellWidth = 1.0
  private var cellHeight = 1.0
  private var width = 0
  private var height = 0

  /** Where to begin once there are lines. */
  private var resumes: Kept? = null

  /** Where the history was left, while a full-screen program is there instead. */
  private var under: Kept? = null

  /** Whether it can move by `dx`, or by some of it. What is less than a pixel off a side is there. */
  fun goesSideways(dx: Double) = if (dx > 0) x < maxX - 1 else x > 1

  fun resume(kept: Kept) {
    resumes = kept
  }

  fun kept(whole: Boolean): Kept? {
    val lines = lines ?: return resumes
    return Kept(lines.epoch, y / cellHeight, (maxY - y) / cellHeight, x / cellWidth, follows, whole, lines.alternate, under)
  }

  /** `held`: a finger is on it, so it goes nowhere by itself. */
  fun show(next: Lines, held: Boolean) {
    val before = lines
    val back = maxY - y
    val from = if (before == null) resumes else kept(false).takeIf { before.alternate != next.alternate }
    lines = next
    bound()
    resumes = null
    when {
      from != null -> begin(from, next)
      // The lines were wrapped anew. Where the text went is known, or else the end is the one place they share.
      before != null && before.epoch != next.epoch -> y = found(next, y / cellHeight) ?: (maxY - back)
    }
    hold(held)
  }

  /** Where a line that `epoch` does not number any more is, with as much of it in view as there was. */
  private fun found(next: Lines, line: Double): Double? =
    next.stood?.takeIf { !next.alternate }?.let { (it + line - floor(line)) * cellHeight }

  /** Goes to where `from` was left, or, on another screen than that, to where this one was. */
  private fun begin(from: Kept, next: Lines) {
    val here = if (from.alternate == next.alternate) from else from.under
    under = if (!next.alternate) null else if (from.alternate) from.under else from
    follows = here?.follows ?: true
    x = (here?.col ?: 0.0) * cellWidth
    if (here == null) return
    y = if (here.epoch == next.epoch) here.line * cellHeight
    else found(next, here.line) ?: (maxY - here.back * cellHeight)
  }

  fun room(width: Int, height: Int) {
    this.width = width
    this.height = height
    bound()
    hold(false)
  }

  /** Another text size, with what is at `atX`, `atY` of the view left there. */
  fun cells(width: Double, height: Double, atX: Double, atY: Double) {
    x = (x + atX) / cellWidth * width - atX
    y = (y + atY) / cellHeight * height - atY
    cellWidth = width
    cellHeight = height
    bound()
    hold(false)
  }

  /** Moves it, and answers how much of `dy` there was no room for. */
  fun move(dx: Double, dy: Double): Double {
    x = (x + dx).coerceIn(0.0, maxX)
    val wanted = y + dy
    y = wanted.coerceIn(minY, maxY)
    follows = false
    if (dy != 0.0) stayed = false
    return wanted - y
  }

  /** Nothing moves it any more: one left at the end follows it. */
  fun settle() {
    follows = y >= maxY - 1
  }

  /** It goes with nothing that comes, until [goOn]. */
  fun stay() {
    stayed = follows
    follows = false
  }

  /** It follows the end again if it did as it was told to stay and was not moved since. */
  fun goOn() {
    if (stayed) toEnd()
    stayed = false
  }

  /** Goes to the end, and stays there. */
  fun toEnd() {
    follows = true
    y = maxY
  }

  /** The line at the top of a view that is scrolled up in the history, or null for one that goes with the end. */
  fun stands(): Long? = if (follows) null else floor(y / cellHeight).toLong()

  /** The first line that may be in view, or in the room around it. */
  fun from() = floor(y / cellHeight).toLong() - 1

  /** The one after the last. */
  fun to() = from() + ceil(height / cellHeight).toLong() + 3

  private fun hold(held: Boolean) {
    y = if (follows && !held) maxY else y.coerceIn(minY, maxY)
    x = x.coerceIn(0.0, maxX)
  }

  private fun bound() {
    val lines = lines ?: return
    minY = lines.first * cellHeight
    val screenTop = lines.screen * cellHeight
    val lowest = (lines.screen + lines.rows) * cellHeight - height
    // A screen taller than the view may be blank at its foot, which nobody has to see.
    val written = (lines.end + 1) * cellHeight - height
    maxY = max(minY, if (lowest <= screenTop) lowest else min(lowest, max(screenTop, written)))
    maxX = max(0.0, lines.cols * cellWidth - width)
  }
}
