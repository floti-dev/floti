package dev.floti.terminal

import org.junit.Assert.assertEquals
import org.junit.Test

/** What a keyboard does to the line, and the keys that come of it: `<2` is two Backspaces. */
class TypedLineTest {
  private var here = false
  private val keys = mutableListOf<String>()
  private val line = TypedLine(object : Typist {
    override fun text(text: String) {
      keys += text
    }

    override fun key(name: String, times: Int) {
      keys += when (name) {
        "backspace" -> "<$times"
        else -> "$name $times"
      }
    }

    override fun composesHere() = here
  })

  private fun came(vararg expected: String) {
    assertEquals(expected.toList(), keys)
    keys.clear()
  }

  @Test
  fun `letters go out as they are typed, composed or not`() {
    line.commit("l", 1)
    line.commit("s", 1)
    came("l", "s")
    line.clear()
    for (word in listOf("h", "he", "hel")) line.compose(word, 1)
    came("h", "e", "l")
    line.commit("hel", 1)
    line.commit(" ", 1)
    came(" ")
  }

  @Test
  fun `a word the keyboard corrects is typed again from where it differs`() {
    line.compose("teh", 1)
    line.commit("the", 1)
    came("teh", "<2", "he")
    // An accent, and dictation that thinks again.
    line.commit(" cafe", 1)
    line.composeAgain(4, 8)
    line.commit("café", 1)
    came(" cafe", "<1", "é")
    line.compose(" two", 1)
    line.compose(" to do", 1)
    came(" two", "<2", "o do")
  }

  @Test
  fun `chinese, japanese and korean are typed once they are composed`() {
    here = true
    line.commit("a", 1)
    line.compose("ni", 1)
    line.compose("ni'hao", 1)
    assertEquals("ni'hao", line.composing)
    came("a")
    line.commit("你好", 1)
    assertEquals("", line.composing)
    came("你好")
    // One the keyboard gives up leaves nothing, and one that is just ended is what it was.
    line.compose("ka", 1)
    line.compose("", 1)
    line.compose("か", 1)
    line.finishComposing()
    came("か")
    here = false
    line.compose("ㅎ", 1)
    line.compose("한", 1)
    came()
    line.commit("한", 1)
    came("한")
  }

  @Test
  fun `Backspace goes to the terminal, on an empty line too`() {
    line.delete(1, 0)
    line.backspace()
    came("<1", "<1")
    line.commit("ab👍", 1)
    line.delete(2, 0)
    line.backspace()
    line.delete(3, 0)
    came("ab👍", "<1", "<1", "<1", "<2")
    assertEquals("", line.text)
  }

  @Test
  fun `the cursor a keyboard moves is moved in the terminal, and edits land there`() {
    line.commit("one three", 1)
    line.select(4, 4)
    line.commit("two ", 1)
    line.delete(0, 5)
    came("one three", "left 5", "two ", "right 5", "<5")
    assertEquals("one two ", line.text)
    // A choice is shown nowhere, and what replaces it is typed over it.
    line.select(0, 3)
    came()
    line.commit("1", 1)
    came("left 5", "<3", "1")
  }

  @Test
  fun `edits of one batch are typed as one`() {
    line.commit("teh", 1)
    line.beginBatch()
    line.delete(3, 0)
    line.commit("the ", 1)
    line.endBatch()
    came("teh", "<2", "he ")
  }

  @Test
  fun `an Enter in the text is one, and the line begins anew`() {
    line.commit("one\ntwo", 1)
    came("one", "enter 1", "two")
    assertEquals("two", line.text)
    line.clear()
    line.delete(2, 1)
    came("<2", "delete 1")
  }
}
