package dev.floti.push

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A push service whose every step the test ends. */
private class FakeService : Service {
  val steps = mutableListOf<String>()
  private var ending: ((Boolean) -> Unit)? = null

  override fun register(done: (Boolean) -> Unit) = step("register", done)

  override fun unregister(done: (Boolean) -> Unit) = step("unregister", done)

  override fun delete(done: (Boolean) -> Unit) = step("delete", done)

  private fun step(name: String, done: (Boolean) -> Unit) {
    check(ending == null) { "$name began beside another step" }
    steps += name
    ending = done
  }

  fun end(works: Boolean = true) {
    val end = checkNotNull(ending) { "no step is under way" }
    ending = null
    end(works)
  }
}

class AddressTest {
  private val service = FakeService()
  private var on = false
  private var owed = false
  private val address = Address(service, { on }, { owed }, {}, { owed = false })

  private fun turn(on: Boolean) {
    this.on = on
    owed = !on
    address.settle()
  }

  @Test
  fun offItIsForgottenAndOnlyThenOwedNoMore() {
    turn(true)
    service.end()
    turn(false)
    service.end()
    assertTrue(owed)
    service.end()
    assertFalse(owed)
    address.settle()
    assertEquals(listOf("register", "unregister", "delete"), service.steps)
  }

  @Test
  fun onAgainBeforeTheAddressIsDeletedKeepsItAndRegisters() {
    turn(false)
    turn(true)
    service.end()
    assertEquals(listOf("unregister", "register"), service.steps)
  }

  @Test
  fun onAgainWhileTheAddressIsDeletedRegistersOnceItIsGone() {
    turn(false)
    service.end()
    turn(true)
    assertEquals(listOf("unregister", "delete"), service.steps)
    service.end()
    assertEquals(listOf("unregister", "delete", "register"), service.steps)
  }

  @Test
  fun offWhileItRegistersForgetsAfterwards() {
    turn(true)
    turn(false)
    service.end()
    assertEquals(listOf("register", "unregister"), service.steps)
    // Without a connection it stays owed, for the next time the app opens.
    service.end(works = false)
    assertTrue(owed)
    address.settle()
    assertEquals(listOf("register", "unregister", "unregister"), service.steps)
  }
}
