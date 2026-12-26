package dev.floti.terminal

import kotlin.math.abs

/**
 * What of a full-screen program's screen went elsewhere from one frame to the
 * next: `rows` down, or up when it is less than 0, between row `from` and the
 * one before `to`. The rows outside stayed, as a header and an input box do.
 */
internal data class Moved(val rows: Int, val from: Int, val to: Int) {
  companion object {
    /** Fewer rows found elsewhere may be there by chance. */
    private const val LEAST = 2

    /** Told by the hashes of the rows, before and after. `down` is 1 for what went down, and -1 for up. */
    fun between(before: LongArray, after: LongArray, down: Int): Moved? {
      if (before.size != after.size) return null
      val was = onlyOnes(before)
      val now = onlyOnes(after)
      val votes = HashMap<Int, Int>()
      for ((hash, row) in now) {
        val by = row - (was[hash] ?: continue)
        if (by * down > 0) votes.merge(by, 1, Int::plus)
      }
      val (by, found) = votes.maxWithOrNull(compareBy({ it.value }, { -abs(it.key) })) ?: return null
      if (found < LEAST) return null
      fun moved(row: Int) = before.getOrNull(row - by) == after[row]
      fun stayed(row: Int) = before[row] == after[row] && after[row] in now && before[row] in was
      return longest(after.indices, ::moved, ::stayed) { after[it] in now }?.let { (first, last) ->
        // What came in at the one end was not on the screen before.
        var from = if (by > 0) maxOf(0, first - by) else first
        var to = if (by > 0) last + 1 else minOf(after.size, last + 1 - by)
        while (from < first && (from until first).any(::stayed)) from++
        while (to > last + 1 && (last + 1 until to).any(::stayed)) to--
        Moved(by, from, to)
      }
    }

    /** The first and the last row of the most that moved with none between them that stayed. */
    private fun longest(
      rows: IntRange,
      moved: (Int) -> Boolean,
      stayed: (Int) -> Boolean,
      tells: (Int) -> Boolean
    ): Pair<Int, Int>? {
      var best: Pair<Int, Int>? = null
      var most = 0
      var first = -1
      var last = -1
      var count = 0
      for (row in rows) {
        if (moved(row)) {
          if (first < 0) first = row
          last = row
          if (tells(row)) count++
          if (count > most) most = count
          if (count == most && count > 0) best = first to last
        } else if (stayed(row)) {
          first = -1
          count = 0
        }
      }
      return best
    }

    /** The rows that look like no other, by their hashes. Blank ones and rules say nothing of where they went. */
    private fun onlyOnes(hashes: LongArray): Map<Long, Int> {
      val rows = HashMap<Long, Int>()
      val twice = HashSet<Long>()
      hashes.forEachIndexed { row, hash -> if (rows.put(hash, row) != null) twice += hash }
      rows.keys -= twice
      return rows
    }
  }
}
