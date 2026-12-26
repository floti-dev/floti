package dev.floti.terminal

import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sign

/** What a program was seen to do with a step of the wheel. */
internal class Pace {
  /** The rows a step moves, or null until one did. */
  var step: Double? = null

  /** How long it takes until a step is seen, in ms, or null until one was. */
  var trip: Double? = null
}

/**
 * Scrolls a full-screen program, which keeps its history itself and scrolls by
 * steps of the wheel only. The text goes with the finger at once, and the
 * program is sent the steps that bring it there: `offset` is how far the text
 * is drawn from where the program has it. How far a step goes is not said
 * anywhere, so it is measured on the frames that follow.
 *
 * Rows count up from 0 for what is older, which moves the text down.
 */
internal class Wheel(private val pace: Pace, private val send: (Int) -> Unit) {
  /** Rows the text is drawn below where the program has it, or above. */
  var offset = 0.0
    private set

  /** The rows that scroll, or null until some did. */
  var region: IntRange? = null
    private set

  private var rows = 0
  private var drives = false

  /** Where the finger goes: 1 for older, -1 for newer. */
  private var heading = 0

  /** Where nothing more came, and where that was so when the finger last left. */
  private var stuck = 0
  private var doubtful = 0

  /** The steps on their way, where to, the rows they moved and are still to move. */
  private var sent = 0
  private var asked = 0
  private var moved = 0.0
  private var due = 0.0

  /** When the first of them went, and when they last did something, in ms. */
  private var began = 0L
  private var since = 0L

  /** The steps before those, whose last rows may still come. */
  private var sentBefore = 0
  private var movedBefore = 0.0

  /** A step that fell short: the program's, or the end of what there is. */
  private var short: Double? = null
  private var ticked = 0L

  /** The most rows the text runs ahead of the program, which is also the most that is on its way. */
  private val most: Double get() {
    val step = pace.step ?: 1.0
    // Where nothing more came before, it is tried and not run ahead of.
    return if (doubtful != 0 && doubtful == heading) step else max(step, (region?.count() ?: rows) / AHEAD)
  }

  /** The program's screen has `rows` rows, or is another. */
  fun begin(rows: Int) {
    this.rows = rows
    offset = 0.0
    region = null
    stuck = 0
    doubtful = 0
    sent = 0
    due = 0.0
    asked = 0
    short = null
  }

  /** A finger is on it. */
  fun hold() {
    drives = true
    doubtful = stuck
    stuck = 0
  }

  /** The finger, or the fling it left, moves the text by `by` rows. Answers what of it there was no text for. */
  fun move(by: Double, now: Long): Double {
    if (by == 0.0) return 0.0
    heading = sign(by).toInt()
    if (stuck == heading) return by
    offset = (offset + by).coerceIn(-most, most)
    push(now)
    return 0.0
  }

  /** Nothing moves it any more. */
  fun release() {
    drives = false
  }

  private fun push(now: Long) {
    if (heading == 0 || offset * heading <= 0 || stuck == heading || (sent > 0 && asked != heading)) return
    val step = pace.step
    val wanted = abs(offset) - due
    val steps = when {
      // One is seen to do something before others follow.
      step == null || doubtful == heading -> if (sent == 0 && wanted >= FIRST) 1 else 0
      else -> min(floor(wanted / step + EARLY), max(floor((most - due) / step), if (sent == 0) 1.0 else 0.0)).toInt()
    }
    if (steps <= 0) return
    if (sent == 0) {
      asked = heading
      moved = 0.0
      due = 0.0
      began = now
      since = now
    }
    sent += steps
    due += steps * (step ?: 1.0)
    send(steps * heading)
  }

  /**
   * The program drew itself anew, and its rows have other hashes. `cursor`: it
   * was sent arrow keys, and its cursor is in another row.
   */
  fun drew(before: LongArray, after: LongArray, cursor: Boolean, now: Long): Moved? {
    if (asked == 0 || (sent == 0 && now - since > LATE)) return null
    val went = Moved.between(before, after, asked)
    if (went != null) {
      region = regionWith(went, before, after)
      answered(abs(went.rows).toDouble(), now)
      return went
    }
    if (sent == 0) return null
    if (cursor) {
      // An editor moves its cursor to the edge first, and its text stays.
      region = null
      answered(due, now)
    } else if (after.indices.count { before[it] != after[it] } * 2 > (region?.count() ?: rows)) {
      // It went further than the rows in view tell.
      answered(due, now)
    }
    return null
  }

  /** What scrolls, with what was seen to before unless some of that stayed now. */
  private fun regionWith(went: Moved, before: LongArray, after: LongArray): IntRange {
    val now = went.from until went.to
    val known = region ?: return now
    val both = min(known.first, now.first)..max(known.last, now.last)
    // A blank row that stayed looks as one that moved.
    val stayed = both.any { it !in now && before[it] == after[it] && after.count { hash -> hash == after[it] } == 1 }
    return if (stayed) now else both
  }

  private fun answered(by: Double, now: Long) {
    offset -= asked * by
    stuck = 0
    doubtful = 0
    if (sent == 0) {
      // More of the last ones, which went further than was thought.
      since = now
      movedBefore += by
      if (sentBefore > 0) learn(movedBefore / sentBefore)
      return
    }
    short?.let(::learn)
    short = null
    if (moved == 0.0) {
      val took = (now - began).toDouble()
      pace.trip = pace.trip?.let { it + (took - it) / 4 } ?: took
    }
    moved += by
    due = max(0.0, due - by)
    since = now
    // The first may come in several frames, and nobody knows yet how many rows that is.
    if (due < NOTHING && pace.step != null) done()
    push(now)
  }

  /** Those on their way have done what they do. */
  private fun done() {
    val step = moved / sent
    if (due > NOTHING && pace.step != null) short = step else learn(step)
    sentBefore = sent
    movedBefore = moved
    sent = 0
    due = 0.0
  }

  private fun learn(measured: Double) {
    val step = measured.coerceIn(0.25, max(1.0, rows.toDouble()))
    pace.step = pace.step?.let { (it + step) / 2 } ?: step
  }

  /** Goes on with the time. Answers whether there is more to come of it. */
  fun tick(now: Long): Boolean {
    val passed = (now - ticked).coerceIn(0, 32)
    ticked = now
    if (sent > 0 && now - since >= patience()) {
      if (moved > 0) {
        done()
      } else {
        stuck = asked
        sent = 0
        due = 0.0
        short = null
      }
    }
    push(now)
    if (offset != 0.0 && (stuck * offset > 0 || (!drives && sent == 0))) {
      offset *= exp(-passed / EASES)
      if (abs(offset) < NOTHING) offset = 0.0
    }
    return sent > 0 || (offset != 0.0 && !drives) || stuck * offset > 0
  }

  private fun patience(): Double {
    val trip = pace.trip
    return when {
      moved > 0 && pace.step == null -> QUIET
      moved > 0 -> QUIET + (trip ?: 0.0) * 1.5
      trip == null -> LONGEST
      else -> (trip * 3 + QUIET).coerceIn(SHORTEST, LONGEST)
    }
  }

  private companion object {
    /** A third of what scrolls: more ahead of the program would be bare, and leave too little to know it by. */
    const val AHEAD = 3.0

    /** How much of a row the finger goes before the first step is tried, and of a step before the next goes early. */
    const val FIRST = 0.5
    const val EARLY = 0.4

    const val NOTHING = 0.02

    /** In ms. */
    const val QUIET = 60.0
    const val LATE = 300L
    const val SHORTEST = 300.0
    const val LONGEST = 1_500.0
    const val EASES = 45.0
  }
}
