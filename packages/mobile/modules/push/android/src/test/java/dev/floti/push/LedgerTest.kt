package dev.floti.push

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Kept as text, as a file has it. */
private class Memory : Store {
  var text: String? = null

  override fun read() = text?.let(::JSONObject)

  override fun write(json: JSONObject) {
    text = json.toString()
  }

  override fun delete() {
    text = null
  }
}

private val DONE = Went("done", "")
private val REFUSED = Went("refused", "That prompt is no longer open.")
private val LOST = Went("unknown", "The connection was lost.")

class LedgerTest {
  private val memory = Memory()
  private val ledger = Ledger(memory)

  private fun answer(ask: String) =
    JSONObject("""{"note":{"host":"studio","session":7},"said":"Allow","ask":$ask}""")

  private fun prompt(id: String) = answer("""{"is":"prompt","promptId":"$id","answer":"allowOnce"}""")

  private fun reply(text: String) = answer("""{"is":"text","text":"$text"}""")

  @Test
  fun aPromptTakesOneAnswerWhileItGoesAndOnceItIsDone() {
    assertTrue(ledger.begin(1, prompt("a")))
    assertFalse(ledger.begin(2, prompt("a")))
    assertTrue(ledger.begin(3, prompt("b")))
    ledger.carry(1)
    assertEquals("done", ledger.end(1, DONE)?.second?.how)
    assertFalse(ledger.begin(4, prompt("a")))
    // Another process, as the app was closed.
    assertFalse(Ledger(memory).begin(5, prompt("a")))
    assertNull(ledger.end(1, REFUSED))
  }

  @Test
  fun aPromptThatWasNotAnsweredMayBeAnsweredAgain() {
    ledger.begin(1, prompt("a"))
    ledger.carry(1)
    assertEquals("refused", ledger.end(1, REFUSED)?.second?.how)
    assertNull(memory.text)
    assertTrue(ledger.begin(2, prompt("a")))
  }

  @Test
  fun aRefusalAfterATryThatMayHaveArrivedSaysNoMoreThanThat() {
    // The process ended while it was carried, and the job runs again.
    ledger.begin(1, prompt("a"))
    ledger.carry(1)
    val after = Ledger(memory)
    after.carry(1)
    assertEquals("unknown", after.end(1, REFUSED)?.second?.how)
    // Or it was told so, and the person tried again.
    assertTrue(after.begin(2, prompt("a")))
    after.carry(2)
    assertEquals("unknown", after.end(2, REFUSED)?.second?.how)
    after.begin(3, prompt("b"))
    after.carry(3)
    after.end(3, LOST)
    after.begin(4, prompt("b"))
    after.carry(4)
    assertEquals("done", after.end(4, DONE)?.second?.how)
  }

  @Test
  fun onlyWhatAnotherProcessLeftIsLeft() {
    ledger.begin(1, prompt("a"))
    assertEquals(emptyList<Int>(), ledger.left())
    val after = Ledger(memory)
    after.begin(2, reply("go on"))
    assertEquals(listOf(1), after.left())
    after.carry(1)
    assertEquals(emptyList<Int>(), after.left())
  }

  @Test
  fun aReplyThatDidNotGetThereIsKeptBelowAnotherUntilItIsUsed() {
    ledger.begin(1, reply("one"))
    ledger.begin(2, reply("two"))
    ledger.begin(3, reply("three"))
    ledger.end(1, LOST)
    ledger.end(2, DONE)
    ledger.end(3, Went("notSent", ""))
    assertEquals("one\n\nthree", ledger.unsent("studio/7"))
    ledger.drop("studio/7", "one")
    assertEquals("one\n\nthree", ledger.unsent("studio/7"))
    ledger.drop("studio/7", "one\n\nthree")
    assertNull(memory.text)
  }

  @Test
  fun onlyTheNewestPromptsAreRemembered() {
    for (id in 1..150) {
      ledger.begin(id, prompt("p$id"))
      ledger.end(id, DONE)
    }
    assertTrue(ledger.begin(151, prompt("p50")))
    assertFalse(ledger.begin(152, prompt("p150")))
  }
}
