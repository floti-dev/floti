package dev.floti.push

/** What gives the phone an address. Each step tells whether it came to an end that worked. */
internal interface Service {
  fun register(done: (Boolean) -> Unit)

  fun unregister(done: (Boolean) -> Unit)

  /** Deletes what the address is made of, so the next is another. */
  fun delete(done: (Boolean) -> Unit)
}

/**
 * Has the push service know the phone while the switch is `on`, and forget it
 * once that is `owed`. It takes one step after another: a register beside a
 * forget would be given the very address that is about to be deleted.
 */
internal class Address(
  private val service: Service,
  private val on: () -> Boolean,
  private val owed: () -> Boolean,
  private val registered: (Boolean) -> Unit,
  private val forgotten: () -> Unit,
) {
  private var busy = false
  private var again = false

  /** Brings the service to how the switch is, now or after the step it is at. */
  fun settle() {
    synchronized(this) {
      if (busy) {
        again = true
        return
      }
      busy = true
    }
    begin()
  }

  private fun begin() {
    when {
      on() ->
        service.register {
          registered(it)
          end()
        }
      owed() ->
        service.unregister { gone ->
          // On again meanwhile, the address stays, and is registered next.
          if (gone && !on()) delete() else end()
        }
      else -> end()
    }
  }

  private fun delete() =
    service.delete { gone ->
      if (gone && !on()) forgotten()
      end()
    }

  private fun end() {
    synchronized(this) {
      busy = again
      again = false
      if (!busy) return
    }
    begin()
  }
}
