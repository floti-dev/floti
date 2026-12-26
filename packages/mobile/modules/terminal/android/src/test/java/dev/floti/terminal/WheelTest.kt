package dev.floti.terminal

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

private const val HEADER = 2
private const val FOOT = 4
private const val ROWS = 40

/**
 * A program with a header, an input box that stays, and `lines` of history of
 * its own, which it scrolls by `step` rows, seen over a way of `trip` ms.
 */
private class Program(val step: Int, val lines: Int = 1_000, val trip: Long = 40, val pace: Pace = Pace()) {
  val wheel = Wheel(pace, ::sent).also { it.begin(ROWS) }
  var now = 0L
  var steps = 0
  var underWay = 0
  var mostUnderWay = 0

  /** Rows up from the end. */
  var scrolled = 0
  private val coming = ArrayDeque<Pair<Long, Int>>()
  private var screen = drawn()
  val open = ROWS - HEADER - FOOT

  private fun sent(count: Int) {
    steps += count
    underWay += abs(count)
    mostUnderWay = maxOf(mostUnderWay, underWay)
    coming.addLast(now + trip to count)
  }

  private fun drawn() = LongArray(ROWS) { row ->
    when {
      row < HEADER -> -1L - row
      row >= ROWS - FOOT -> -100L - row
      // Every fifth is blank.
      else -> (lines - scrolled - (ROWS - FOOT) + row).toLong().let { if (it % 5 == 0L) 0L else it + 1 }
    }
  }

  /** One frame of the phone's. */
  fun frame() {
    now += 16
    while (coming.isNotEmpty() && coming.first().first <= now) {
      val (_, count) = coming.removeFirst()
      underWay -= abs(count)
      scrolled = (scrolled + count * step).coerceIn(0, lines - open)
      val next = drawn()
      if (!next.contentEquals(screen)) wheel.drew(screen, next, false, now)
      screen = next
    }
    wheel.tick(now)
  }

  /** Where the text is, for the one who looks at it. */
  val seen get() = scrolled + wheel.offset

  fun drag(by: Double, frames: Int): Double {
    var over = 0.0
    repeat(frames) {
      over += wheel.move(by, now)
      frame()
    }
    return over
  }

  fun rest() {
    wheel.release()
    repeat(200) { frame() }
  }
}

class WheelTest {
  @Test
  fun `the text stays under the finger, whatever a step moves`() {
    for (step in listOf(1, 3, 5)) {
      val program = Program(step)
      program.wheel.hold()
      // The first step shows how far one goes.
      program.drag(0.25, 20)
      val before = program.seen
      repeat(60) {
        val last = program.seen
        program.drag(0.25, 1)
        assertEquals("$step", 0.25, program.seen - last, 0.001)
      }
      assertEquals(before + 15, program.seen, 0.001)
      program.rest()
      assertEquals(0.0, program.wheel.offset, 0.0)
      assertEquals(20.0, program.seen, step.toDouble())
      assertEquals(step.toDouble(), program.pace.step!!, 0.001)
    }
  }

  @Test
  fun `only what scrolls moves, not the header or the input box`() {
    val program = Program(3)
    program.wheel.hold()
    program.drag(0.5, 40)
    val region = program.wheel.region!!
    assertTrue("$region", region.first >= HEADER && region.last < ROWS - FOOT)
    assertTrue("$region", region.count() >= program.open - 2)
  }

  @Test
  fun `on a slow way little is under way, and a fling that is stopped stops`() {
    val program = Program(3, trip = 320)
    program.wheel.hold()
    program.drag(4.0, 180)
    assertTrue(program.scrolled > 60)
    assertTrue("${program.mostUnderWay}", program.mostUnderWay * 3 <= ROWS / 3 + 3)
    val (stopped, steps) = program.seen to program.steps
    program.rest()
    assertTrue("${program.steps - steps}", program.steps - steps <= 1)
    assertEquals(stopped, program.seen, 3.0)
  }

  @Test
  fun `nothing more is sent at the end, until another finger tries one step`() {
    val program = Program(3, lines = 60)
    program.wheel.hold()
    program.drag(1.0, 200)
    assertEquals(60 - program.open, program.scrolled)
    val steps = program.steps
    assertEquals(50.0, program.drag(1.0, 50), 0.001)
    assertEquals(steps, program.steps)
    assertEquals(0.0, program.wheel.offset, 0.05)
    program.wheel.hold()
    program.drag(1.0, 5)
    assertEquals(3.0, program.wheel.offset, 0.001)
    program.drag(1.0, 100)
    assertEquals(steps + 1, program.steps)
    // The other way it goes at once.
    program.drag(-1.0, 40)
    assertTrue(program.scrolled < 60 - program.open)
  }

  @Test
  fun `what the program writes by itself is no answer`() {
    val program = Program(3)
    program.wheel.hold()
    program.wheel.move(0.2, 0)
    val (before, after) = LongArray(ROWS) { it.toLong() } to LongArray(ROWS) { it + 1L }
    assertNull(program.wheel.drew(before, after, false, 0))
    assertEquals(0.2, program.wheel.offset, 0.0)
  }

  @Test
  fun `an editor's cursor goes first, and its text stays meanwhile`() {
    var sent = 0
    val wheel = Wheel(Pace()) { sent += it }
    wheel.begin(ROWS)
    wheel.hold()
    val screen = LongArray(ROWS) { it.toLong() }
    val with = screen.copyOf().also { it[3] = 99 }
    wheel.move(1.0, 0)
    wheel.drew(screen, with, true, 20)
    assertNull(wheel.region)
    assertEquals(0.0, wheel.offset, 0.001)
    wheel.tick(100)
    wheel.move(1.0, 110)
    assertEquals(2, sent)
  }

  @Test
  fun `rows that moved are told from those that stayed`() {
    val before = longArrayOf(1, 2, 0, 10, 11, 0, 12, 13, 0, 7, 8, 7)
    val down = longArrayOf(1, 2, 0, 20, 10, 11, 0, 12, 0, 7, 8, 7)
    assertEquals(1, Moved.between(before, down, 1)!!.rows)
    assertNull(Moved.between(before, down, -1))
    val up = Moved.between(down, before, -1)
    assertNotNull(up)
    assertEquals(-1, up!!.rows)
    assertTrue(up.from >= 2 && up.to <= 9)
    assertNull(Moved.between(before, before, 1))
    assertFalse(Moved.between(before, down, 1)!!.let { it.from < 2 || it.to > 9 })
  }
}
