package dev.floti.watch

import android.app.AlarmManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.os.Build
import android.os.IBinder
import android.os.SystemClock
import android.util.Log
import androidx.core.app.ServiceCompat

/** How often the core is woken while the phone sleeps. */
private const val TICK = 5 * 60_000L

/**
 * Keeps the app's process, and the watch in it, running while the app is
 * behind. The system starts it again after ending it, and it needs no
 * activity and no JavaScript.
 */
internal class WatchService : Service() {
  private var follows = false

  private val networks =
    object : ConnectivityManager.NetworkCallback() {
      override fun onAvailable(network: Network) = Core.network(true)

      override fun onLost(network: Network) = Core.network(false)
    }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    // It is owed to the system whatever comes next.
    val type = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0
    val shows = runCatching { ServiceCompat.startForeground(this, ENTRY, Watching.entry(), type) }
    shows.onFailure { Log.w(TAG, "could not run in the foreground: ${it.javaClass.simpleName}") }
    if (shows.isFailure || !Watching.entered(this)) {
      leave()
      return START_NOT_STICKY
    }
    followNetwork()
    setAlarm()
    return START_STICKY
  }

  private fun followNetwork() {
    if (follows) return
    follows = true
    val connectivity = getSystemService(ConnectivityManager::class.java)
    // It is told at once of the network there is, and of nothing when there is none.
    if (connectivity.activeNetwork == null) Core.network(false)
    connectivity.registerDefaultNetworkCallback(networks)
  }

  /** The app is in front again, or the switch off. */
  fun leave() {
    ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
    stopSelf()
    end()
  }

  override fun onDestroy() = end()

  private fun end() {
    Watching.left(this)
    getSystemService(AlarmManager::class.java).cancel(alarm())
    if (follows) getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(networks)
    follows = false
  }

  /** The next tick. The alarm rings in deep sleep too, and brings the service back where the system ended it. */
  fun setAlarm() {
    val alarms = getSystemService(AlarmManager::class.java)
    val at = SystemClock.elapsedRealtime() + TICK
    // An app the user left unrestricted needs no permission for an exact one.
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()) {
      alarms.setExactAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, alarm())
    } else {
      alarms.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, alarm())
    }
  }

  private fun alarm(): PendingIntent {
    val tick = Intent(this, Commands::class.java).setAction(TICKED)
    return PendingIntent.getBroadcast(this, 0, tick, PendingIntent.FLAG_IMMUTABLE)
  }

  companion object {
    /** The id of its entry among the app's notifications. */
    const val ENTRY = 1
  }
}
