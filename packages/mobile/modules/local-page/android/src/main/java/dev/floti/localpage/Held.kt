package dev.floti.localpage

import android.app.Service
import android.content.Intent
import android.os.Binder

/**
 * What the browser binds to while a page of a session's server is open in sight, also as a small window. Android then
 * keeps the app's process running as it does the browser's own, with its connection and its listener, and without a
 * notification. It does nothing for who binds to it, as any app may: that it is bound never says a page is in sight.
 */
class Held : Service() {
  override fun onBind(intent: Intent) = Binder().also { tell(true) }

  // Told again of the next one.
  override fun onUnbind(intent: Intent) = true.also { tell(false) }

  override fun onRebind(intent: Intent) = tell(true)

  /** All of it is on the main thread. */
  companion object {
    var bound = false
      private set
    var changed: () -> Unit = {}

    private fun tell(now: Boolean) {
      bound = now
      changed()
    }
  }
}
