package dev.floti.terminal

import android.content.Context
import android.graphics.Rect
import android.os.Bundle
import android.view.View
import android.view.accessibility.AccessibilityManager
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.customview.widget.ExploreByTouchHelper

/** A row in sight, for whoever has the screen read to them. */
internal data class Said(val text: String, val bounds: Rect)

/** Gives the screen reader the rows in sight, one by one. */
internal class Reader(private val view: View, private val rows: () -> List<Said>) : ExploreByTouchHelper(view) {
  private val service = view.context.getSystemService(Context.ACCESSIBILITY_SERVICE) as AccessibilityManager
  private var told = emptyList<Said>()

  /** Called as the view was drawn, which costs nothing where nobody listens. */
  fun drawn() {
    if (!service.isTouchExplorationEnabled) return
    val now = rows()
    if (now == told) return
    told = now
    invalidateRoot()
  }

  override fun getVirtualViewAt(x: Float, y: Float): Int {
    val at = told.indexOfFirst { it.bounds.contains(x.toInt(), y.toInt()) }
    return if (at < 0) HOST_ID else at
  }

  override fun getVisibleVirtualViews(into: MutableList<Int>) {
    told = rows()
    into.addAll(told.indices)
  }

  override fun onPopulateNodeForVirtualView(id: Int, node: AccessibilityNodeInfoCompat) {
    val row = told.getOrNull(id)
    node.text = row?.text ?: " "
    @Suppress("DEPRECATION")
    node.setBoundsInParent(row?.bounds ?: Rect(0, 0, 1, 1))
  }

  override fun onPerformActionForVirtualView(id: Int, action: Int, arguments: Bundle?) = false
}
