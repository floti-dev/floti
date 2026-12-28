package dev.floti.pluginpage

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FingerTest {
  private fun finger(ways: String = "") = Finger(8f, 14f).apply {
    down(100f, 100f)
    moves(ways)
  }

  @Test
  fun `a drag sideways is the page's only where there is more that way`() {
    assertFalse(finger().moved(60f, 100f, 1))
    assertTrue(finger(">").moved(60f, 100f, 1))
    assertFalse(finger(">").moved(140f, 100f, 1))
    assertTrue(finger("<").moved(140f, 100f, 1))
  }

  @Test
  fun `a drag up or down is the page's, and stays it wherever it goes`() {
    val finger = finger()
    assertFalse(finger.moved(100f, 95f, 1))
    assertTrue(finger.moved(100f, 80f, 1))
    assertTrue(finger.moved(30f, 100f, 1))
  }

  @Test
  fun `two fingers, and one that was held, are the page's`() {
    assertTrue(finger().moved(100f, 100f, 2))
    assertTrue(finger().apply { held() }.moved(60f, 100f, 1))
  }

  @Test
  fun `one that another took is not the page's again, nor is what was said of it the next one's`() {
    val finger = finger("<>").apply { lost() }
    assertFalse(finger.moved(60f, 100f, 1))
    finger.down(100f, 100f)
    assertFalse(finger.moved(60f, 100f, 1))
  }
}
