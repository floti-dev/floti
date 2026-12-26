package dev.floti.localpage

import android.app.Service
import android.content.Intent
import android.os.Binder

/**
 * What the browser binds to while a page of a session's server is in sight. Android then keeps the app's process
 * running as it does the browser's own, with its connection and its listener, and without a notification. It does
 * nothing for who binds to it, as any app may.
 */
class Held : Service() {
  override fun onBind(intent: Intent) = Binder().also { told(true) }

  // Told again of the next one.
  override fun onUnbind(intent: Intent) = true.also { told(false) }

  override fun onRebind(intent: Intent) = told(true)

  companion object {
    /** Told on the main thread as a page comes into sight and goes. */
    var told: (Boolean) -> Unit = {}
  }
}
