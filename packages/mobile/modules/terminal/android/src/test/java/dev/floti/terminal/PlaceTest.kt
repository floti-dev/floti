package dev.floti.terminal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Cells of 10 by 20 in a view of 100 by 200, so 10 columns and 10 lines of it. */
class PlaceTest {
  private val place = Place().apply {
    cells(10.0, 20.0, 0.0, 0.0)
    room(100, 200)
  }

  private fun lines(screen: Long, end: Long = screen + 9, first: Long = 0, epoch: Long = 1, cols: Int = 30, rows: Int = 10, alternate: Boolean = false, stood: Long? = null) =
    Lines(first, screen, end, epoch, cols, rows, alternate, stood)

  private val line get() = place.y / 20

  @Test
  fun `it opens from the left at the end and goes with it`() {
    place.show(lines(100), false)
    assertEquals(100.0, line, 0.0)
    assertEquals(0.0, place.x, 0.0)
    place.show(lines(105), false)
    assertEquals(105.0, line, 0.0)
  }

  @Test
  fun `told to stay it holds its text, and goes with the end again unless it was moved meanwhile`() {
    place.show(lines(100), false)
    place.stay()
    place.show(lines(110), true)
    assertEquals(100.0, line, 0.0)
    place.goOn()
    assertEquals(110.0, line, 0.0)
    place.stay()
    place.move(0.0, -100.0)
    place.goOn()
    place.show(lines(120), false)
    assertEquals(105.0, line, 0.0)
  }

  @Test
  fun `a screen taller than the view is shown to where it is written`() {
    place.show(lines(100, end = 114, rows = 40), false)
    assertEquals(105.0, line, 0.0)
    place.show(lines(100, end = 102, rows = 40), false)
    assertEquals(100.0, line, 0.0)
  }

  @Test
  fun `a screen shorter than the view stands at its foot under the history, or at its top without one`() {
    place.show(lines(100, rows = 4), false)
    assertEquals(94.0, line, 0.0)
    place.show(lines(2, first = 2, rows = 4, epoch = 2), false)
    assertEquals(2.0, line, 0.0)
  }

  @Test
  fun `scrolled up it holds the text it shows, and at the end it follows again`() {
    place.show(lines(100), false)
    place.move(0.0, -500.0)
    place.settle()
    place.show(lines(120), false)
    assertEquals(75.0, line, 0.0)
    // The oldest lines went, and the text with them.
    place.show(lines(1000, first = 90), false)
    assertEquals(90.0, line, 0.0)
    place.move(0.0, 1e9)
    place.settle()
    assertTrue(place.follows)
    place.show(lines(1001, first = 91), false)
    assertEquals(1001.0, line, 0.0)
  }

  @Test
  fun `it goes sideways only where there is more text that way`() {
    assertFalse(place.goesSideways(10.0))
    place.show(lines(100), false)
    assertTrue(place.goesSideways(10.0))
    assertFalse(place.goesSideways(-10.0))
    place.move(50.0, 0.0)
    assertTrue(place.goesSideways(10.0) && place.goesSideways(-10.0))
    place.move(149.5, 0.0)
    assertFalse(place.goesSideways(10.0))
    assertTrue(place.goesSideways(-10.0))
    place.show(lines(101, cols = 10), false)
    assertFalse(place.goesSideways(10.0) || place.goesSideways(-10.0))
  }

  @Test
  fun `it goes nowhere under a finger, and says how far it was pulled past the end`() {
    place.show(lines(100), false)
    assertEquals(30.0, place.move(0.0, 30.0), 0.0)
    place.show(lines(110), true)
    assertEquals(100.0, line, 0.0)
    assertEquals(-20.0, place.move(0.0, -2020.0), 0.0)
  }

  @Test
  fun `lines wrapped anew leave it as far from the end`() {
    place.show(lines(100), false)
    place.move(50.0, -200.0)
    place.settle()
    place.show(lines(60, cols = 12, epoch = 2), false)
    assertEquals(50.0, line, 0.0)
    assertEquals(20.0, place.x, 0.0)
  }

  @Test
  fun `another text size leaves what is under the fingers there`() {
    place.show(lines(100), false)
    place.move(50.0, -200.0)
    place.settle()
    place.cells(20.0, 40.0, 40.0, 60.0)
    assertEquals(9.0 * 20 - 40, place.x, 0.0)
    assertEquals(93.0 * 40 - 60, place.y, 0.0)
  }

  @Test
  fun `a full-screen program comes and goes over the place in the history`() {
    val program = lines(110, first = 110, alternate = true)
    place.show(lines(100), false)
    place.move(20.0, -200.0)
    place.settle()
    place.show(program, false)
    assertEquals(110.0, line, 0.0)
    assertEquals(0.0, place.x, 0.0)
    val kept = place.kept(false)!!
    place.show(lines(112), false)
    assertEquals(90.0, line, 0.0)
    assertEquals(20.0, place.x, 0.0)
    assertFalse(place.follows)
    // The same for a view made while the program was there, whether or not it still is.
    val next = { Place().apply { cells(10.0, 20.0, 0.0, 0.0); room(100, 200); resume(kept) } }
    val after = next().apply { show(lines(112), false) }
    assertEquals(90.0, after.y / 20, 0.0)
    val during = next().apply { show(program, false); show(lines(112), false) }
    assertEquals(90.0, during.y / 20, 0.0)
  }

  @Test
  fun `one left at the end is there after a full-screen program`() {
    place.show(lines(100), false)
    place.show(lines(110, first = 110, alternate = true), false)
    place.show(lines(112), false)
    assertEquals(112.0, line, 0.0)
    assertTrue(place.follows)
  }

  @Test
  fun `one made again is where the last one was`() {
    place.show(lines(100), false)
    place.move(20.0, -200.0)
    place.settle()
    val kept = place.kept(false)!!
    val next = { Place().apply { cells(10.0, 20.0, 0.0, 0.0); room(100, 200); resume(kept) } }
    val same = next().apply { show(lines(150), false) }
    assertEquals(90.0, same.y / 20, 0.0)
    assertEquals(20.0, same.x, 0.0)
    assertFalse(same.follows)
    // Numbered anew, it is as far from the end.
    val anew = next().apply { show(lines(150, epoch = 2), false) }
    assertEquals(140.0, anew.y / 20, 0.0)
  }

  @Test
  fun `lines numbered anew leave it at its text, where that was found`() {
    place.show(lines(100), false)
    place.move(0.0, -190.0)
    place.settle()
    assertEquals(90L, place.stands())
    val kept = place.kept(false)!!
    place.show(lines(400, cols = 12, epoch = 2, stood = 250), false)
    assertEquals(250.5, line, 0.0)
    val anew = Place().apply { cells(10.0, 20.0, 0.0, 0.0); room(100, 200); resume(kept) }
    anew.show(lines(500, epoch = 3, stood = 95), false)
    assertEquals(95.5, anew.y / 20, 0.0)
  }

  @Test
  fun `the keyboard slides it, and leaves what is read where it is`() {
    place.show(lines(100), false)
    place.room(100, 120)
    assertEquals(104.0, line, 0.0)
    // The cursor of a screen that is not full is in view already.
    place.show(lines(100, end = 103), false)
    assertEquals(100.0, line, 0.0)
    place.room(100, 200)
    assertEquals(100.0, line, 0.0)
    place.move(0.0, -200.0)
    place.settle()
    place.room(100, 120)
    assertEquals(90.0, line, 0.0)
    place.toEnd()
    assertNull(place.stands())
    assertEquals(100.0, line, 0.0)
  }
}
