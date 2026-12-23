package dev.floti.watch

import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.ServiceCompat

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
    Alarm.set(this)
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
    if (follows) getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(networks)
    follows = false
  }

  companion object {
    /** The id of its entry among the app's notifications. */
    const val ENTRY = 1
  }
}
