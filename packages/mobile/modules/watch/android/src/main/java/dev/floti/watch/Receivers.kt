package dev.floti.watch

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

internal const val TICKED = "dev.floti.watch.TICK"
internal const val TURN_OFF = "dev.floti.watch.TURN_OFF"

/** The service's alarm, and the button on its entry. */
internal class Commands : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    when (intent.action) {
      TICKED -> Watching.tick()
      TURN_OFF -> {
        val receiving = goAsync()
        Watching.off {
          Watching.changed()
          receiving.finish()
        }
      }
    }
  }
}

/** The phone started, or the app was updated: the service goes on by itself. */
internal class Starts : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) = Watching.start()
}
