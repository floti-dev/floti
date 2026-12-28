package dev.floti.pluginpage

import dev.floti.terminal.Axis
import dev.floti.terminal.axisOf

/** Whose a finger on a web page is: the page's, or for the pages beside it to take. `slop` and `given` are as [axisOf] has them. */
internal class Finger(private val slop: Float, private val given: Float) {
  /** Whether it is the page's until it is up. */
  var isPages = false
    private set

  private var isDown = false
  private var isHeld = false
  private var ways = ""
  private var x = 0f
  private var y = 0f

  fun down(atX: Float, atY: Float) {
    x = atX
    y = atY
    isDown = true
    isPages = false
    isHeld = false
    ways = ""
  }

  /** The page says which ways there is more under it: back `<`, on `>`. */
  fun moves(said: String) {
    ways = said
  }

  /** It stayed where it is for as long as selects text. */
  fun held() {
    isHeld = true
  }

  /** It is up, or was taken by another. */
  fun lost() {
    isDown = false
    isPages = false
  }

  /** Whether it is the page's now that it, or the first of `fingers`, is there. */
  fun moved(toX: Float, toY: Float, fingers: Int): Boolean {
    if (!isDown || isPages) return isPages
    val (dx, dy) = x - toX to y - toY
    val goes = isHeld || (if (dx > 0) '>' else '<') in ways
    isPages = fingers > 1 || axisOf(dx, dy, slop, given, goes) != Axis.NONE
    return isPages
  }
}
