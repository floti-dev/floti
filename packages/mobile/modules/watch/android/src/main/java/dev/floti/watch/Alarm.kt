package dev.floti.watch

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.SystemClock

/** How often the core is woken while the phone sleeps. */
private const val TICK = 5 * 60_000L

/** The next tick. It rings in deep sleep too, and brings the service back where the system ended it or would not start it. */
internal object Alarm {
  fun set(context: Context) {
    val alarms = context.getSystemService(AlarmManager::class.java)
    val at = SystemClock.elapsedRealtime() + TICK
    // An app the user left unrestricted needs no permission for an exact one.
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()) {
      alarms.setExactAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, tick(context))
    } else {
      alarms.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, tick(context))
    }
  }

  fun cancel(context: Context) = context.getSystemService(AlarmManager::class.java).cancel(tick(context))

  private fun tick(context: Context): PendingIntent {
    val tick = Intent(context, Commands::class.java).setAction(TICKED)
    return PendingIntent.getBroadcast(context, 0, tick, PendingIntent.FLAG_IMMUTABLE)
  }
}
