package dev.floti.terminal

import kotlin.math.max

/**
 * The lines and blocks programs draw boxes, bars and pictures with (U+2500 to
 * U+259F), as rectangles that meet the next cell's. A font's own leave seams
 * wherever a cell is not of whole pixels.
 */
internal object Boxes {
  fun interface Rect {
    fun fill(left: Int, top: Int, right: Int, bottom: Int)
  }

  fun has(code: Int) = code in 0x2500..0x259f

  /** Whether [draw] leaves it to a line drawn along [corner] or across the cell. */
  fun isCurve(code: Int) = code in 0x256d..0x2573

  /** Which way a rounded corner's arms go: to the right, and down. */
  fun corner(code: Int) = (code == 0x256d || code == 0x2570) to (code == 0x256d || code == 0x256e)

  /** How much of the cell a shade covers, or 1. */
  fun shade(code: Int) = if (code in 0x2591..0x2593) (code - 0x2590) / 4f else 1f

  /** Where a line of `thick` begins, so that it is in the middle of `length`. */
  fun middle(length: Int, thick: Int) = (length - thick) / 2

  /** Draws `code` in a cell of `width` by `height`, its light lines `thin` thick. */
  fun draw(code: Int, width: Int, height: Int, thin: Int, rect: Rect) {
    when {
      code >= 0x2580 -> block(code, width, height, rect)
      DASHES.containsKey(code) -> dashes(code, width, height, thin, rect)
      else -> lines(code, width, height, thin, rect)
    }
  }

  private fun lines(code: Int, width: Int, height: Int, thin: Int, rect: Rect) {
    val at = (code - 0x2500) * 4
    val (left, right, up, down) = List(4) { ARMS[at + it] - '0' }
    arm(left, right, up, down, thin, { middle(width, it) }) { to, thick, offset ->
      val side = middle(height, thick) + offset
      rect.fill(0, side, to, side + thick)
    }
    arm(right, left, up, down, thin, { width - middle(width, it) - it }) { to, thick, offset ->
      val side = middle(height, thick) + offset
      rect.fill(width - to, side, width, side + thick)
    }
    arm(up, down, left, right, thin, { middle(height, it) }) { to, thick, offset ->
      val side = middle(width, thick) + offset
      rect.fill(side, 0, side + thick, to)
    }
    arm(down, up, left, right, thin, { height - middle(height, it) - it }) { to, thick, offset ->
      val side = middle(width, thick) + offset
      rect.fill(side, height - to, side + thick, height)
    }
  }

  /**
   * One arm, from the cell's edge `to` its middle, as if it came from the left:
   * `above` and `below` are what crosses it there. `before` is how far the edge
   * is from a middle line of a thickness.
   */
  private inline fun arm(
    weight: Int,
    opposite: Int,
    above: Int,
    below: Int,
    thin: Int,
    before: (thick: Int) -> Int,
    fill: (to: Int, thick: Int, offset: Int) -> Unit
  ) {
    if (weight == NONE) return
    val centre = before(thin)
    // The two lines of a double one are as far apart as they are thick.
    val (nearer, middle, farther) = Triple(centre, centre + thin, centre + 2 * thin)
    if (weight == DOUBLE) {
      // Each ends at what it meets on its own side, or goes round the outside of a corner.
      for ((mine, other, offset) in listOf(Triple(above, below, -thin), Triple(below, above, thin))) {
        val to = if (mine == DOUBLE) nearer else if (mine == NONE && other == DOUBLE) farther else middle
        fill(to, thin, offset)
      }
      return
    }
    val to = when {
      above != DOUBLE && below != DOUBLE -> {
        val crossed = if (above == HEAVY || below == HEAVY) heavy(thin) else thin
        before(crossed) + crossed
      }
      opposite != NONE -> middle
      above == DOUBLE && below == DOUBLE -> nearer
      else -> farther
    }
    fill(to, if (weight == HEAVY) heavy(thin) else thin, 0)
  }

  private fun dashes(code: Int, width: Int, height: Int, thin: Int, rect: Rect) {
    val (count, weight, upright) = DASHES.getValue(code)
    val thick = if (weight == HEAVY) heavy(thin) else thin
    val length = if (upright) height else width
    val side = middle(if (upright) width else height, thick)
    val gap = max(1, length / count / 3)
    for (dash in 0 until count) {
      val from = length * dash / count
      val to = max(from + 1, length * (dash + 1) / count - gap)
      if (upright) rect.fill(side, from, side + thick, to) else rect.fill(from, side, to, side + thick)
    }
  }

  private fun block(code: Int, width: Int, height: Int, rect: Rect) {
    fun eighths(of: Int, count: Int) = max(1, Math.round(of * count / 8f))
    when (code) {
      0x2580 -> rect.fill(0, 0, width, eighths(height, 4))
      in 0x2581..0x2588 -> rect.fill(0, height - eighths(height, code - 0x2580), width, height)
      in 0x2589..0x258f -> rect.fill(0, 0, eighths(width, 0x2590 - code), height)
      0x2590 -> rect.fill(eighths(width, 4), 0, width, height)
      in 0x2591..0x2593 -> rect.fill(0, 0, width, height)
      0x2594 -> rect.fill(0, 0, width, eighths(height, 1))
      0x2595 -> rect.fill(width - eighths(width, 1), 0, width, height)
      else -> {
        val quarters = QUARTERS[code - 0x2596]
        val (across, down) = eighths(width, 4) to height - eighths(height, 4)
        if (quarters and 1 != 0) rect.fill(0, 0, across, down)
        if (quarters and 2 != 0) rect.fill(across, 0, width, down)
        if (quarters and 4 != 0) rect.fill(0, down, across, height)
        if (quarters and 8 != 0) rect.fill(across, down, width, height)
      }
    }
  }

  private fun heavy(thin: Int) = thin * 2 + thin % 2

  private const val NONE = 0
  private const val HEAVY = 2
  private const val DOUBLE = 3

  /** Left, right, up and down of each from U+2500 on: 1 is light, 2 heavy and 3 double. */
  private const val ARMS =
    "1100220000110022" + "0000000000000000" + "0000000000000000" + // ─━│┃, then dashes
      "0101020101020202" + "1001200110022002" + // ┌┍┎┏ ┐┑┒┓
      "0110021001200220" + "1010201010202020" + // └┕┖┗ ┘┙┚┛
      "01110211012101120122022102120222" + // ├┝┞┟┠┡┢┣
      "10112011102110121022202120122022" + // ┤┥┦┧┨┩┪┫
      "11012101120122011102210212022202" + // ┬┭┮┯┰┱┲┳
      "11102110121022101120212012202220" + // ┴┵┶┷┸┹┺┻
      "11112111121122111121111211222121" + // ┼┽┾┿╀╁╂╃
      "12212112121222212212212212222222" + // ╄╅╆╇╈╉╊╋
      "0000000000000000" + // dashes
      "33000033" + "030101030303" + "300110033003" + // ═║ ╒╓╔ ╕╖╗
      "031001300330" + "301010303030" + // ╘╙╚ ╛╜╝
      "031101330333" + "301110333033" + // ╞╟╠ ╡╢╣
      "330111033303" + "331011303330" + // ╤╥╦ ╧╨╩
      "331111333333" + // ╪╫╬
      "0000000000000000" + "000000000000" + // curves
      "1000001001000001" + "2000002002000002" + // ╴╵╶╷ ╸╹╺╻
      "1200001221000021" // ╼╽╾╿

  /** How many dashes, their weight, and whether they stand upright. */
  private val DASHES: Map<Int, Triple<Int, Int, Boolean>> = buildMap {
    for ((from, count) in listOf(0x2504 to 3, 0x2508 to 4)) {
      put(from, Triple(count, 1, false))
      put(from + 1, Triple(count, HEAVY, false))
      put(from + 2, Triple(count, 1, true))
      put(from + 3, Triple(count, HEAVY, true))
    }
    put(0x254c, Triple(2, 1, false))
    put(0x254d, Triple(2, HEAVY, false))
    put(0x254e, Triple(2, 1, true))
    put(0x254f, Triple(2, HEAVY, true))
  }

  /** ▖▗▘▙▚▛▜▝▞▟: 1 upper left, 2 upper right, 4 lower left, 8 lower right. */
  private val QUARTERS = intArrayOf(4, 8, 1, 13, 9, 7, 11, 2, 6, 14)
}
