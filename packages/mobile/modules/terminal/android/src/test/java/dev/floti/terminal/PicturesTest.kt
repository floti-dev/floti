package dev.floti.terminal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PicturesTest {
  private fun joined(vararg cells: String) =
    Pictures.joined(0) { cells.getOrNull(it) }?.let { it.text to it.cells }

  @Test
  fun `a family, a flag and a colour of skin are one picture over all of their cells`() {
    assertEquals("👨‍👩‍👧" to 6, joined("👨\u200d", "", "👩\u200d", "", "👧", "", "x"))
    assertEquals("👍🏽" to 4, joined("👍", "", "🏽", "", " "))
    assertEquals("👩🏽‍💻" to 6, joined("👩", "", "🏽\u200d", "", "💻", ""))
    assertEquals("🇳🇴" to 2, joined("🇳", "🇴", "🇸", "🇪"))
  }

  @Test
  fun `pictures side by side stay two`() {
    assertNull(joined("👍", "", "👍", ""))
    assertNull(joined("🇳", " "))
    assertNull(joined("👨\u200d", ""))
  }
}
