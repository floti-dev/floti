package dev.floti.terminal

import android.annotation.SuppressLint
import android.graphics.Canvas
import android.graphics.Rect
import android.graphics.drawable.Drawable
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.View
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** The corner of a selection: `x`, and the row from `top` to `foot`, in the view's pixels. */
internal data class End(val x: Float, val top: Float, val foot: Float)

/**
 * What stands at a selection: the phone's own handles at its two ends, and the
 * phone's own bar over it. The selection itself is the core's, which colours it.
 */
internal class Marks(
  private val view: View,
  private val canPaste: () -> Boolean,
  private val chosen: (Int) -> Unit
) {
  private val first = handle(android.R.attr.textSelectHandleLeft)
  private val last = handle(android.R.attr.textSelectHandleRight)
  private val slop = SLOP * view.resources.displayMetrics.density
  private var bar: ActionMode? = null

  /** The ends in sight, and where the bar is over. */
  private var ends: Pair<End?, End?> = null to null
  private val over = Rect()

  @SuppressLint("ResourceType")
  private fun handle(attribute: Int): Drawable? {
    val found = view.context.obtainStyledAttributes(intArrayOf(attribute))
    return try {
      found.getDrawable(0)?.mutate()
    } finally {
      found.recycle()
    }
  }

  /** Draws the handles in `colour`, over the room from `top` to `foot`. An end that is out of sight has none. */
  fun draw(canvas: Canvas, ends: Pair<End?, End?>, colour: Int, top: Float, foot: Float) {
    this.ends = ends
    for ((end, handle, hot) in listOf(Triple(ends.first, first, HOT_FIRST), Triple(ends.second, last, 1 - HOT_FIRST))) {
      if (end == null || handle == null) continue
      place(handle, end, hot, foot)
      handle.setTint(colour)
      handle.draw(canvas)
    }
    val from = ends.first?.top ?: top
    val to = ends.second?.foot?.plus(last?.intrinsicHeight ?: 0) ?: foot
    val now = Rect(0, max(top, from).roundToInt(), view.width, min(foot, max(to, from + 1)).roundToInt())
    if (now == over) return
    over.set(now)
    bar?.invalidateContentRect()
  }

  private fun place(handle: Drawable, end: End, hot: Float, foot: Float) {
    val left = (end.x - handle.intrinsicWidth * hot).roundToInt()
    // Under the last row it would be out of sight.
    val at = min(end.foot, foot - handle.intrinsicHeight).roundToInt()
    handle.setBounds(left, at, left + handle.intrinsicWidth, at + handle.intrinsicHeight)
  }

  /** The end whose handle is at `x`, `y`: true for the first, false for the last, and null for none. */
  fun at(x: Float, y: Float): Boolean? {
    fun isAt(handle: Drawable?): Boolean {
      val bounds = handle?.bounds ?: return false
      return x >= bounds.left - slop && x <= bounds.right + slop && y >= bounds.top - slop / 2 && y <= bounds.bottom + slop
    }
    // The last is the one to go on with where both are.
    if (ends.second != null && isAt(last)) return false
    return if (ends.first != null && isAt(first)) true else null
  }

  /** Where a finger that took an end at `x`, `y` is from the middle of its row. */
  fun offset(isFirst: Boolean, x: Float, y: Float): Pair<Float, Float> {
    val end = (if (isFirst) ends.first else ends.second) ?: return 0f to 0f
    val inside = if (isFirst) 1 else -1
    return end.x + inside - x to (end.top + end.foot) / 2 - y
  }

  fun showBar() {
    if (bar != null) return
    bar = view.startActionMode(Bar(), ActionMode.TYPE_FLOATING)
  }

  fun hideBar() {
    val open = bar
    bar = null
    open?.finish()
  }

  private inner class Bar : ActionMode.Callback2() {
    override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
      menu.add(Menu.NONE, android.R.id.copy, 0, android.R.string.copy)
      menu.add(Menu.NONE, android.R.id.selectAll, 1, android.R.string.selectAll)
      if (canPaste()) menu.add(Menu.NONE, android.R.id.paste, 2, android.R.string.paste)
      return true
    }

    override fun onPrepareActionMode(mode: ActionMode, menu: Menu) = false

    override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
      chosen(item.itemId)
      return true
    }

    override fun onDestroyActionMode(mode: ActionMode) {
      if (bar === mode) bar = null
    }

    override fun onGetContentRect(mode: ActionMode, of: View, into: Rect) = into.set(over)
  }

  private companion object {
    /** How much wider than it is drawn a handle is to touch, in dp. */
    const val SLOP = 12f

    /** Where the point of the first handle is, in its width. The last one's is the other way round. */
    const val HOT_FIRST = 0.75f
  }
}
