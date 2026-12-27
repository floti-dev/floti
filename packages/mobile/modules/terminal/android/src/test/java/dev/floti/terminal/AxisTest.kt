package dev.floti.terminal

import org.junit.Assert.assertEquals
import org.junit.Test

class AxisTest {
  private fun axis(dx: Float, dy: Float, goes: Boolean = false) = axisOf(dx, dy, 8f, 14f, goes)

  @Test
  fun `a finger that hardly moved moves nothing`() {
    assertEquals(Axis.NONE, axis(8f, -8f, goes = true))
  }

  @Test
  fun `a drag up or down scrolls, though it slants`() {
    assertEquals(Axis.DOWN, axis(0f, 9f))
    assertEquals(Axis.DOWN, axis(-8f, -9f))
    assertEquals(Axis.DOWN, axis(40f, -60f, goes = true))
  }

  @Test
  fun `a drag sideways moves text that goes further that way, and is the page's elsewhere`() {
    for (dx in listOf(-9f, 9f, 200f)) {
      assertEquals(Axis.ACROSS, axis(dx, 7f, goes = true))
      assertEquals(Axis.NONE, axis(dx, 7f))
    }
    assertEquals(Axis.NONE, axis(14f, 13f))
  }

  @Test
  fun `a slanted drag scrolls once the page has let go of it, and one flung sideways does not`() {
    assertEquals(Axis.DOWN, axis(20f, 15f))
    assertEquals(Axis.NONE, axis(-60f, 20f))
  }
}
