package dev.floti.terminal

import kotlin.math.abs

/** What a finger moves of a terminal. */
internal enum class Axis {
  /** Nothing, or nothing yet. Its drag may be the page's. */
  NONE,
  ACROSS,
  DOWN
}

/**
 * What a finger that went `dx`, `dy` from where it came down moves, in pixels.
 * It moves nothing before `slop`. A drag sideways moves the text only where
 * that `goes` further that way, and turns the page elsewhere, until it is
 * `given` as far up or down, where the page has let go of it. One that is
 * still far more sideways than that moves nothing.
 */
internal fun axisOf(dx: Float, dy: Float, slop: Float, given: Float, goes: Boolean): Axis {
  val (across, down) = abs(dx) to abs(dy)
  return when {
    across <= slop && down <= slop -> Axis.NONE
    across <= down -> Axis.DOWN
    goes -> Axis.ACROSS
    down > given && down * 2 >= across -> Axis.DOWN
    else -> Axis.NONE
  }
}
